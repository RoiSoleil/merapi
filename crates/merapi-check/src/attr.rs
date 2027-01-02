use std::sync::Arc;

use merapi_diag::{Diagnostic, MessageKey};
use merapi_model::{ClassId, ClassInfo, Flags, Model, PrimitiveType, Type};

use crate::generics::TypeOps;
use merapi_span::{FileId, Span, Symbol, TextRange, TextSize};
use merapi_syntax::SyntaxKind::{self, *};
use merapi_syntax::ast::{self, AstNode};
use merapi_syntax::stack::{RED_ZONE, STACK_SEGMENT};
use merapi_syntax::{SyntaxNode, SyntaxToken};

use crate::enter::{
    FieldSource, Header, MethodSource, Sources, TypeScope, node_span, not_implemented, token_span,
};
use crate::ir::*;

thread_local! {
    static FOREACH_VARS: std::cell::RefCell<rustc_hash::FxHashSet<merapi_model::TypeVarId>> =
        std::cell::RefCell::new(rustc_hash::FxHashSet::default());
}

pub(crate) fn without_foreach_marks<R>(f: impl FnOnce() -> R) -> R {
    let saved = FOREACH_VARS.with(|v| v.borrow().clone());
    let r = f();
    FOREACH_VARS.with(|v| *v.borrow_mut() = saved);
    r
}
use crate::messages;
use crate::types::{Symtab, Types, fits, prim_widens};

type ExplicitParams = (std::sync::Arc<[Type]>, std::sync::Arc<[Type]>);

pub struct ClassCx<'a> {
    pub model: &'a Model,
    pub sources: &'a Sources,
    pub syms: &'a Symtab,
    pub types: Types<'a>,
    pub index: usize,
    pub class: ClassId,
    pub info: &'a ClassInfo,
    pub header: &'a Header,
    pub file: FileId,
    pub scope: TypeScope<'a>,
    pub ids: std::cell::Cell<u32>,
    pub uses_assert: std::cell::Cell<bool>,
    pub(crate) label_refs: std::cell::RefCell<Vec<Expr>>,
    pub(crate) label_classes: std::cell::RefCell<Vec<ClassId>>,
    pub this_type: Type,
    pub class_suppress: crate::lint::LintSet,
    pub outers: Vec<OuterLevel<'a>>,
    pub nested: std::cell::RefCell<Vec<ClassUnit>>,
    pub preview: bool,
    pub uses_preview: std::cell::Cell<bool>,
    pub early_reads: std::cell::RefCell<Vec<(Option<TextSize>, MemberRef, Type)>>,
    pub(crate) candidates: std::cell::RefCell<crate::resolve::CandidateCache>,
    pub(crate) explicit_params: std::cell::RefCell<Vec<ExplicitParams>>,
    pub(crate) mref_captures:
        std::cell::RefCell<rustc_hash::FxHashMap<(TextSize, u32, Type), Type>>,
    pub(crate) unresolved_mrefs: std::cell::RefCell<Vec<crate::mref::UnresolvedMref>>,
    pub(crate) mref_unchecked:
        std::cell::RefCell<std::collections::BTreeMap<u32, (merapi_model::MethodId, Vec<Type>)>>,
    pub(crate) ecj_inference_missing:
        std::cell::RefCell<std::collections::BTreeMap<u32, (Type, String)>>,
    members: std::cell::OnceCell<Vec<ast::Member>>,
    pattern_flips: std::cell::OnceCell<rustc_hash::FxHashSet<TextSize>>,
    field_positions: std::cell::OnceCell<Vec<Option<TextSize>>>,
    pub(crate) clash_members:
        std::cell::OnceCell<Vec<(Symbol, merapi_model::MethodId, &'a merapi_model::MethodInfo)>>,
    pub(crate) clashed: std::cell::RefCell<Vec<usize>>,
    pub(crate) ecj_plan: std::cell::OnceCell<crate::ecj_verify::CurrentPlans>,
    pub(crate) reifiable_reported: std::cell::Cell<bool>,
    pub final_assigns: std::cell::RefCell<Vec<(crate::ir::LocalId, TextSize, TextSize)>>,
    pub(crate) implementation_cache: std::cell::RefCell<
        rustc_hash::FxHashMap<(merapi_model::MethodId, ClassId), Option<merapi_model::MethodId>>,
    >,
    pub(crate) override_sites: std::cell::OnceCell<Vec<ClassId>>,
    pub(crate) override_methods: std::cell::OnceCell<
        rustc_hash::FxHashMap<
            merapi_span::Symbol,
            Vec<(merapi_model::MethodId, &'a merapi_model::MethodInfo)>,
        >,
    >,
}

impl ClassCx<'_> {
    pub fn members(&self) -> &[ast::Member] {
        self.members
            .get_or_init(|| self.sources.members(self.index))
    }

    pub fn pattern_flips(&self) -> &rustc_hash::FxHashSet<TextSize> {
        self.pattern_flips.get_or_init(|| {
            if self.sources.options.javac != 27 || self.sources.options.ecj.active {
                return rustc_hash::FxHashSet::default();
            }
            match self.sources.class_node(self.index) {
                Some(node) => crate::patterns::pattern_flips(&node),
                None => rustc_hash::FxHashSet::default(),
            }
        })
    }

    pub fn field_pos(&self, field: usize) -> Option<TextSize> {
        self.field_positions
            .get_or_init(|| {
                (0..self.header.fields.len())
                    .map(|i| self.compute_field_pos(i))
                    .collect()
            })
            .get(field)
            .copied()
            .flatten()
    }

    fn compute_field_pos(&self, field: usize) -> Option<TextSize> {
        let source = self.header.fields.get(field)?;
        let name = if source.member == usize::MAX {
            self.sources.enum_constants(self.index).get(field)?.name()
        } else {
            match self.members().get(source.member)? {
                ast::Member::FieldDecl(f) => f.declarators().nth(source.declarator)?.name(),
                _ => None,
            }
        };
        name.map(|t| t.text_range().start())
    }

    pub fn next_id(&self) -> u32 {
        let id = self.ids.get();
        self.ids.set(id + 1);
        id
    }

    pub fn field_has_init(&self, field: usize) -> bool {
        if self.info.is_interface() {
            return true;
        }
        let Some(source) = self.header.fields.get(field) else {
            return false;
        };
        if source.member == usize::MAX {
            return true;
        }
        self.members()
            .get(source.member)
            .and_then(|m| match m {
                ast::Member::FieldDecl(f) => f.declarators().nth(source.declarator),
                _ => None,
            })
            .and_then(|d| d.initializer())
            .is_some()
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Target {
    pub id: TargetId,
    pub label: Option<Symbol>,
    pub is_loop: bool,
    pub is_switch: bool,
    pub loop_target: Option<TargetId>,
    pub is_switch_expr: bool,
}

#[derive(Clone)]
pub(crate) enum OwnerDesc<'a> {
    Class,
    Method {
        name: Symbol,
        type_params: &'a [merapi_model::TypeVarId],
        params: &'a [Type],
    },
    Constructor {
        type_params: &'a [merapi_model::TypeVarId],
        params: &'a [Type],
    },
    Initializer(&'static str),
}

#[derive(Clone)]
pub(crate) struct LocalInfo {
    pub is_final: bool,
    pub constant: Option<Const>,
    pub has_init: bool,
    pub kind: VarKind,
}

pub(crate) enum MissingLookup {
    New(Box<Diagnostic>),
    Chain(usize),
}

#[derive(Clone, Copy)]
pub(crate) enum TypeEnterPhase {
    Hierarchy,
    Header,
}

pub struct Attr<'a, 'c> {
    pub cx: &'c ClassCx<'a>,
    pub diags: Vec<Diagnostic>,
    pub locals: Vec<LocalVar>,
    pub(crate) info: Vec<LocalInfo>,
    pub(crate) scopes: Vec<Vec<LocalId>>,
    pub is_static: bool,
    pub ret: Option<Type>,
    pub unsafe_varargs: Option<crate::ir::LocalId>,
    pub(crate) owner: OwnerDesc<'a>,
    pub(crate) targets: Vec<Target>,
    pub in_ctor: bool,
    pub method_params: bool,
    pub lambda_params: bool,
    pub lambda_start: Option<usize>,
    pub lambda_in_ctor: bool,
    pub constant_only: bool,
    pub ecj_named_type: Option<Type>,
    pub class_header: bool,
    pub no_var_location: bool,
    pub outside_class: bool,
    pub(crate) deferred_args: (usize, usize),
    pub(crate) probing_target: bool,
    pub select_super: bool,
    pub in_prologue: bool,
    pub early_owner: Option<TextSize>,
    pub early_restricted: bool,
    pub case_label_uses: Vec<(crate::ir::LocalId, TextSize)>,
    pub(crate) case_label_refs: Vec<Expr>,
    pub(crate) case_label_exprs: Vec<Expr>,
    pub expected: Option<Type>,
    pub poly_mode: bool,
    pub last_partial: Option<std::rc::Rc<merapi_types::PartialCall<'c>>>,
    pub(crate) poly_args: crate::infer::PolyArgCache<'c>,
    pub(crate) ecj_poly_failed: bool,
    pub(crate) erroneous_call: Option<merapi_span::TextRange>,
    pub(crate) classifying: bool,
    pub(crate) first_passes: Vec<merapi_span::TextRange>,
    pub(crate) classified: Vec<merapi_span::TextRange>,
    pub(crate) settling: Option<merapi_span::TextRange>,
    pub(crate) earlier_passes: rustc_hash::FxHashMap<(merapi_span::TextRange, u64), bool>,
    pub(crate) exact_references:
        std::rc::Rc<std::cell::RefCell<rustc_hash::FxHashMap<merapi_span::TextRange, bool>>>,
    pub(crate) boolean_or_numeric_cache: rustc_hash::FxHashMap<
        (merapi_span::TextRange, merapi_syntax::SyntaxKind, u64),
        Option<crate::lambda::Scalar>,
    >,
    pub(crate) bound: Vec<(Symbol, TextSize)>,
    pub forced: Option<Box<merapi_types::Instantiated>>,
    pub(crate) nested_insts: rustc_hash::FxHashMap<u32, merapi_types::Instantiated>,
    pub(crate) resolved: Option<Vec<(u32, merapi_types::Instantiated)>>,
    pub(crate) lambda: Option<crate::lambda::LambdaCx<'c>>,
    pub(crate) ecj_super_invocation: bool,
    pub(crate) speculative: bool,
    pub(crate) no_static_fallback: bool,
    labeled_loop: Option<TargetId>,
    pub suppress: crate::lint::LintSet,
    pub(crate) ecj_casting: Option<Box<crate::ecjcast::Casting>>,
    pub(crate) bad_arg_types: rustc_hash::FxHashMap<TextSize, Type>,
    pub signature_types: bool,
    pub(crate) type_enter: Option<TypeEnterPhase>,
    pub(crate) identity_new: Option<SyntaxNode>,
    pub(crate) ecj_decl_ctor: Option<(bool, Option<Span>, bool)>,
    pub(crate) ecj_canonical: bool,
    pub(crate) ecj_site: Option<Type>,
    pub(crate) ecj_decl_name: Option<Span>,
    pub(crate) access_error_first: Option<merapi_model::MethodId>,
    pub(crate) hidden_candidates: Option<std::rc::Rc<crate::resolve::HiddenCands>>,
    pub(crate) ecj_plain_call: bool,
    pub(crate) ecj_missing_formal: bool,
    pub(crate) ecj_provisional: Option<merapi_span::TextRange>,
    pub(crate) ecj_decl_expected: Option<Type>,
    pub(crate) ecj_mref_lhs: bool,
    pub(crate) ecj_undefined_name: Option<(FileId, TextSize)>,
    pub(crate) ecj_missing_ctor: Option<(Span, crate::expr::MissingKind, Vec<Option<String>>)>,
    pub(crate) anon_created: Option<Type>,
    pub(crate) lambda_is_argument: bool,
    pub(crate) ecj_lambda_argument: bool,
    pub(crate) untyped_vars: Vec<(Symbol, Span)>,
    pub(crate) inferred_locals: Vec<LocalId>,
    pub(crate) loose_selector: bool,
    pub(crate) varargs_call: bool,
    pub(crate) explicit_mismatch: Option<(ast::LambdaExpr, Type, Type, usize)>,
    pub(crate) missing_lookup: Option<(usize, MissingLookup)>,
    pub(crate) erroneous_calls: Vec<TextRange>,
    pub(crate) ecj_wildcard_owners: std::cell::RefCell<Option<Vec<Type>>>,
    pub(crate) recover_formals: Option<Vec<Type>>,
    pub(crate) recover_params: Option<Vec<Type>>,
    pub(crate) last_missing: Option<(TextSize, usize, Option<Span>)>,
    pub(crate) arg_missing: usize,
    pub(crate) upcast_pos: rustc_hash::FxHashMap<TextSize, TextSize>,
    pub(crate) diamond_at: Option<Span>,
    pub serializable_ctx: bool,
    pub serializable_lambda: bool,
    pub scope: TypeScope<'a>,
    pub frame: u32,
    pub enum_params: Option<(LocalId, LocalId)>,
    pub in_compact: bool,
    pub compact_at: Option<Span>,
    pub(crate) bindings: crate::patterns::Bindings,
    pub(crate) pattern_bindings: Vec<LocalId>,
    pub(crate) clashes: Vec<LocalId>,
    pub(crate) record_scope: Option<usize>,
    pub(crate) preserved: Vec<(LocalId, usize)>,
    pub(crate) yields: Vec<crate::switch::YieldCx<'c>>,
    pub(crate) early_lhs: bool,
    pub init_field: Option<Option<u32>>,
    pub(crate) find_local: Option<TextSize>,
    pub(crate) find_probe: Option<Type>,
    pub(crate) suppress_ctor_errors: bool,
    pub(crate) folded_chain: std::cell::Cell<Option<(TextRange, bool)>>,
}

fn labels_loop(l: &ast::LabeledStmt) -> bool {
    matches!(
        l.body(),
        Some(
            ast::Stmt::WhileStmt(_)
                | ast::Stmt::DoStmt(_)
                | ast::Stmt::ForStmt(_)
                | ast::Stmt::ForeachStmt(_)
        )
    )
}

fn green_start(green: &rowan::GreenNodeData, base: TextSize) -> TextSize {
    fn first_non_trivia(green: &rowan::GreenNodeData, offset: TextSize) -> Option<TextSize> {
        fn go(green: &rowan::GreenNodeData, offset: TextSize, depth: u32) -> Option<TextSize> {
            if depth != 0 && depth & 0xff == 0 {
                return stacker::maybe_grow(RED_ZONE, STACK_SEGMENT, || {
                    go_inner(green, offset, depth)
                });
            }
            go_inner(green, offset, depth)
        }
        fn go_inner(
            green: &rowan::GreenNodeData,
            mut offset: TextSize,
            depth: u32,
        ) -> Option<TextSize> {
            for child in green.children() {
                match child {
                    rowan::NodeOrToken::Node(node) => {
                        if let Some(pos) = go(node, offset, depth + 1) {
                            return Some(pos);
                        }
                    }
                    rowan::NodeOrToken::Token(token) => {
                        if !SyntaxKind::from_raw(token.kind().0).is_trivia() {
                            return Some(offset);
                        }
                    }
                }
                offset += child.text_len();
            }
            None
        }
        go(green, offset, 0)
    }
    let mut current = green;
    let mut pos = base;
    'descend: loop {
        for child in current.children() {
            match child {
                rowan::NodeOrToken::Node(node) if node.children().len() != 0 => {
                    current = node;
                    continue 'descend;
                }
                rowan::NodeOrToken::Node(_) => {}
                rowan::NodeOrToken::Token(token) => {
                    if !SyntaxKind::from_raw(token.kind().0).is_trivia() {
                        return pos;
                    }
                    pos += token.text_len();
                }
            }
        }
        break;
    }
    first_non_trivia(green, base).unwrap_or(base)
}

pub(crate) fn start(node: &SyntaxNode) -> TextSize {
    let base = node.text_range().start();
    let green = node.green();
    green_start(&green, base)
}

fn green_token_start(
    green: &rowan::GreenNodeData,
    base: TextSize,
    pred: impl Fn(SyntaxKind) -> bool,
) -> Option<TextSize> {
    let mut offset = base;
    for child in green.children() {
        let kind = SyntaxKind::from_raw(child.kind().0);
        if pred(kind) {
            return match child {
                rowan::NodeOrToken::Token(_) => Some(offset),
                rowan::NodeOrToken::Node(_) => None,
            };
        }
        offset += child.text_len();
    }
    None
}

pub(crate) fn token_of(
    node: &SyntaxNode,
    pred: impl Fn(SyntaxKind) -> bool,
) -> Option<SyntaxToken> {
    node.first_child_or_token_by_kind(&pred)?.into_token()
}

fn token_start_of(node: &SyntaxNode, pred: impl Fn(SyntaxKind) -> bool) -> Option<TextSize> {
    let green = node.green();
    green_token_start(&green, node.text_range().start(), pred)
}

fn green_child_node(
    green: &rowan::GreenNodeData,
    base: TextSize,
    pred: impl Fn(SyntaxKind) -> bool,
) -> Option<(&rowan::GreenNodeData, TextSize)> {
    let mut offset = base;
    for child in green.children() {
        if let rowan::NodeOrToken::Node(node) = child
            && pred(SyntaxKind::from_raw(node.kind().0))
        {
            return Some((node, offset));
        }
        offset += child.text_len();
    }
    None
}

pub(crate) fn pref(node: &SyntaxNode) -> TextSize {
    let base = node.text_range().start();
    let green = node.green();
    let found = match node.kind() {
        FIELD_ACCESS => green_token_start(&green, base, |k| k == DOT),
        METHOD_CALL => green_child_node(&green, base, |k| k == ARG_LIST)
            .map(|(arg_list, at)| green_start(arg_list, at)),
        BINARY_EXPR | ASSIGN_EXPR => green_token_start(&green, base, |k| k.is_punct()),
        INSTANCEOF_EXPR => green_token_start(&green, base, |k| k == INSTANCEOF_KW),
        CLASS_LITERAL => green_token_start(&green, base, |k| k == DOT),
        CONDITIONAL_EXPR => green_token_start(&green, base, |k| k == QUESTION),
        POSTFIX_EXPR => green_token_start(&green, base, |k| matches!(k, PLUS2 | MINUS2)),
        ARRAY_ACCESS => green_token_start(&green, base, |k| k == L_BRACK),
        NEW_EXPR => green_token_start(&green, base, |k| k == NEW_KW),
        STRING_TEMPLATE => green_token_start(&green, base, |k| {
            matches!(k, STRING_LITERAL | TEXT_BLOCK | TEMPLATE_BEGIN)
        }),
        LOCAL_VAR_DECL => {
            green_child_node(&green, base, |k| k == VARIABLE_DECLARATOR).and_then(|(decl, at)| {
                green_token_start(decl, at, |k| matches!(k, IDENT | UNDERSCORE))
            })
        }
        _ => None,
    };
    match found {
        Some(pos) => pos,
        None => start(node),
    }
}

fn is_string_literal(e: &ast::Expr) -> bool {
    matches!(e, ast::Expr::Literal(l) if matches!(l.kind(), Some(STRING_LITERAL | TEXT_BLOCK)))
}

fn plus(e: Option<ast::Expr>) -> Result<ast::BinaryExpr, Option<ast::Expr>> {
    match e {
        Some(ast::Expr::BinaryExpr(b)) if b.op() == Some(PLUS) => Ok(b),
        other => Err(other),
    }
}

fn outer_plus(b: &ast::BinaryExpr) -> Option<ast::BinaryExpr> {
    ast::BinaryExpr::cast(b.syntax().parent()?).filter(|outer| outer.op() == Some(PLUS))
}

fn has_adjacent_strings(mut chain: ast::BinaryExpr) -> bool {
    let mut before = false;
    loop {
        let literal = chain.rhs().as_ref().is_some_and(is_string_literal);
        if literal && before {
            return true;
        }
        before = literal;
        chain = match plus(chain.lhs()) {
            Ok(inner) => inner,
            Err(first) => return before && first.as_ref().is_some_and(is_string_literal),
        };
    }
}

fn folded_operand(b: &ast::BinaryExpr) -> Option<ast::Expr> {
    let mut operand = b.rhs()?;
    if !is_string_literal(&operand) {
        return Some(operand);
    }
    let next = outer_plus(b).and_then(|outer| outer.rhs());
    if next.as_ref().is_some_and(is_string_literal) {
        return None;
    }
    let mut left = b.lhs();
    loop {
        let (previous, rest) = match plus(left) {
            Ok(inner) => (inner.rhs(), inner.lhs()),
            Err(first) => (first, None),
        };
        match previous.filter(is_string_literal) {
            Some(literal) => operand = literal,
            None => return Some(operand),
        }
        left = rest;
    }
}

impl<'a, 'c> Attr<'a, 'c> {
    #[cold]
    fn untargeted_variable(&mut self, from: usize, at: Span, name: Symbol) {
        let mut reported = false;
        let mut found = self.diags.split_off(from.min(self.diags.len()));
        found.retain_mut(|d| {
            let key = match d.key {
                k if k == messages::UNEXPECTED_LAMBDA => messages::CANT_INFER_LAMBDA,
                k if k == messages::UNEXPECTED_MREF => messages::CANT_INFER_MREF,
                _ => return true,
            };
            *d = Diagnostic::error(key).arg(name.to_string()).at(at);
            !std::mem::replace(&mut reported, true)
        });
        self.diags.extend(found);
    }

    pub fn new(cx: &'c ClassCx<'a>, is_static: bool) -> Attr<'a, 'c> {
        crate::types::clear_captures();
        Attr {
            cx,
            diags: Vec::new(),
            locals: Vec::new(),
            info: Vec::new(),
            scopes: vec![Vec::new()],
            is_static,
            ret: None,
            unsafe_varargs: None,
            owner: OwnerDesc::Class,
            targets: Vec::new(),
            in_ctor: false,
            method_params: false,
            lambda_params: false,
            lambda_start: None,
            lambda_in_ctor: false,
            constant_only: false,
            ecj_named_type: None,
            class_header: false,
            no_var_location: false,
            outside_class: false,
            deferred_args: (0, 0),
            probing_target: false,
            select_super: false,
            in_prologue: false,
            early_owner: None,
            early_restricted: false,
            folded_chain: std::cell::Cell::new(None),
            case_label_uses: Vec::new(),
            case_label_refs: Vec::new(),
            case_label_exprs: Vec::new(),
            expected: None,
            poly_mode: false,
            last_partial: None,
            poly_args: Default::default(),
            ecj_poly_failed: false,
            boolean_or_numeric_cache: Default::default(),
            bound: Vec::new(),
            erroneous_call: None,
            classifying: false,
            first_passes: Vec::new(),
            classified: Vec::new(),
            settling: None,
            earlier_passes: Default::default(),
            exact_references: Default::default(),
            forced: None,
            nested_insts: Default::default(),
            resolved: None,
            lambda: None,
            ecj_super_invocation: false,
            speculative: false,
            no_static_fallback: false,
            labeled_loop: None,
            suppress: cx.class_suppress,
            ecj_casting: None,
            bad_arg_types: Default::default(),
            signature_types: false,
            type_enter: None,
            identity_new: None,
            ecj_decl_ctor: None,
            ecj_canonical: false,
            ecj_site: None,
            ecj_decl_name: None,
            access_error_first: None,
            hidden_candidates: None,
            ecj_plain_call: false,
            ecj_missing_formal: false,
            ecj_provisional: None,
            ecj_decl_expected: None,
            ecj_mref_lhs: false,
            ecj_undefined_name: None,
            ecj_missing_ctor: None,
            suppress_ctor_errors: false,
            anon_created: None,
            lambda_is_argument: false,
            ecj_lambda_argument: false,
            untyped_vars: Vec::new(),
            inferred_locals: Vec::new(),
            loose_selector: false,
            varargs_call: false,
            explicit_mismatch: None,
            missing_lookup: None,
            erroneous_calls: Vec::new(),
            ecj_wildcard_owners: Default::default(),
            recover_formals: None,
            recover_params: None,
            last_missing: None,
            arg_missing: 0,
            upcast_pos: Default::default(),
            diamond_at: None,
            serializable_ctx: cx
                .types
                .is_subtype(&Type::class(cx.class), &Type::class(cx.syms.serializable)),
            serializable_lambda: false,
            frame: next_frame(),
            enum_params: None,
            in_compact: false,
            compact_at: None,
            bindings: Default::default(),
            pattern_bindings: Vec::new(),
            clashes: Vec::new(),
            record_scope: None,
            preserved: Vec::new(),
            yields: Vec::new(),
            early_lhs: false,
            init_field: None,
            find_local: None,
            find_probe: None,
            scope: {
                let mut s = cx.scope.clone();
                s.static_ctx = is_static;
                s
            },
        }
    }

    fn owner_type_params(&self, vars: &[merapi_model::TypeVarId]) -> String {
        match self.syms().ecj {
            true => String::new(),
            false => crate::check::type_params_prefix(self.types(), vars),
        }
    }

    pub(crate) fn already_defined(&mut self, key: MessageKey, at: Span, name: &str) {
        let (kind, owner) = self.owner_desc();
        let class = self.cx.class;
        let class_kind = self.types().kind_name(class);
        let field = matches!(self.owner, OwnerDesc::Class) && !self.syms().ecj;
        let init = match self.owner {
            OwnerDesc::Initializer(_) if self.syms().ecj => None,
            OwnerDesc::Initializer("static initializer") => Some(("static initializer", "static")),
            OwnerDesc::Initializer(kind) => Some((kind, "instance")),
            _ if field && self.is_static => Some(("static initializer", "static")),
            _ => None,
        };
        if let Some((init, raw)) = init {
            let class = self.types().class_symbol(class);
            let args = ["variable", name, init, class_kind, &class, raw];
            let args = args.map(str::to_string);
            self.error(messages::ALREADY_DEFINED_IN_INITIALIZER, at, &args);
            return;
        }
        let signature = !self.syms().ecj && self.method_params;
        let constructor = field
            .then(|| {
                let info = self.model().complete(class).ok()?;
                let ctor = info.methods.iter().rfind(|m| m.is_constructor())?;
                Some(ctor.params.clone())
            })
            .flatten();
        let owner = match (&self.owner, constructor) {
            (OwnerDesc::Method { name, .. }, _)
                if signature && key == messages::ALREADY_DEFINED_PARAMETER =>
            {
                name.to_string()
            }
            (OwnerDesc::Constructor { .. }, _)
                if signature && key == messages::ALREADY_DEFINED_PARAMETER =>
            {
                self.types().class_symbol(class)
            }
            (_, Some(params)) => {
                let owner = self.types().class_symbol(class);
                format!("{owner}({})", self.types().display_list(&params))
            }
            _ => owner,
        };
        let kind = if field { "constructor" } else { kind };
        self.error(key, at, &[name.to_string(), kind.to_string(), owner]);
    }

    fn owner_params(&self, params: &[Type]) -> String {
        let own = |m: &&merapi_model::MethodInfo| std::ptr::eq(&*m.params, params);
        let own = self.cx.info.methods.iter().find(own);
        let varargs = !self.syms().ecj && own.is_some_and(|m| m.is_varargs());
        self.types().method_params(None, params, varargs)
    }

    pub(crate) fn owner_desc(&self) -> (&'static str, String) {
        match self.owner {
            OwnerDesc::Class => ("class", self.cx.types.class_symbol(self.cx.class)),
            OwnerDesc::Method {
                name,
                type_params,
                params,
            } => (
                "method",
                format!(
                    "{}{name}({})",
                    self.owner_type_params(type_params),
                    self.owner_params(params)
                ),
            ),
            OwnerDesc::Constructor {
                type_params,
                params,
            } => (
                "constructor",
                format!(
                    "{}{}({})",
                    self.owner_type_params(type_params),
                    self.cx.types.class_symbol(self.cx.class),
                    self.owner_params(params)
                ),
            ),
            OwnerDesc::Initializer(kind) => (kind, String::new()),
        }
    }

    pub fn types(&self) -> &Types<'a> {
        &self.cx.types
    }

    pub fn model(&self) -> &'a Model {
        self.cx.model
    }

    pub fn syms(&self) -> &'a Symtab {
        self.cx.syms
    }

    pub fn span_at(&self, pos: TextSize, node: &SyntaxNode) -> Span {
        node_span(self.cx.file, pos, node)
    }

    pub fn span_of(&self, node: &SyntaxNode) -> Span {
        node_span(self.cx.file, self.pref_of(node), node)
    }

    pub(crate) fn pref_of(&self, node: &SyntaxNode) -> TextSize {
        let folded = match ast::BinaryExpr::cast(node.clone()) {
            Some(b) if b.op() == Some(PLUS) && !self.syms().ecj && self.in_folded_chain(&b) => {
                folded_operand(&b)
            }
            _ => None,
        };
        folded.map_or_else(|| pref(node), |operand| start(operand.syntax()))
    }

    fn in_folded_chain(&self, b: &ast::BinaryExpr) -> bool {
        let range = b.syntax().text_range();
        if let Some((chain, folded)) = self.folded_chain.get()
            && chain.start() == range.start()
            && chain.end() >= range.end()
        {
            return folded;
        }
        let mut top = b.clone();
        while let Some(outer) = outer_plus(&top) {
            top = outer;
        }
        let operand = top
            .syntax()
            .parent()
            .is_some_and(|p| matches!(p.kind(), BINARY_EXPR | INSTANCEOF_EXPR));
        let chain = top.syntax().text_range();
        let folded = !operand && has_adjacent_strings(top);
        self.folded_chain.set(Some((chain, folded)));
        folded
    }

    pub(crate) fn has_errors_since(&self, mark: usize) -> bool {
        self.diags[mark..]
            .iter()
            .any(|d| d.severity == merapi_diag::Severity::Error)
    }

    pub fn error(&mut self, key: MessageKey, at: Span, args: &[String]) {
        self.error_where(key, at, args, "");
    }

    pub fn error_where(&mut self, key: MessageKey, at: Span, args: &[String], where_: &str) {
        if self.suppress_ctor_errors {
            return;
        }
        let mut caps = self.types().take_capture_where();
        if !args.iter().any(|a| a.contains("CAP#")) && !where_.contains("CAP#") {
            caps.clear();
        }
        caps.insert_str(0, where_);
        if self.constant_only {
            return;
        }
        let key = match key.code {
            _ if self.cx.sources.options.javac > 25 => key,
            c if c == messages::CANT_REF_BEFORE_CTOR_CALLED.code => {
                messages::CANT_REF_BEFORE_CTOR_CALLED_LEGACY
            }
            c if c == messages::CANT_ASSIGN_INITIALIZED_BEFORE_CTOR_CALLED.code => {
                messages::CANT_ASSIGN_INITIALIZED_BEFORE_CTOR_CALLED_LEGACY
            }
            _ => key,
        };
        let mut d = Diagnostic::error(key).at(at);
        d.args = args.to_vec();
        d.where_clause = caps;
        self.diags.push(d);
    }

    pub fn unsupported(&mut self, node: &SyntaxNode, what: &str) {
        if self.constant_only {
            return;
        }
        self.diags.push(not_implemented(self.cx.file, node, what));
    }

    pub fn display(&self, ty: &Type) -> String {
        self.types().display(ty)
    }

    pub fn location(&self) -> String {
        let class = match self.cx.outers.first() {
            Some(outer) if self.class_header => outer.class,
            _ => self.cx.class,
        };
        if self
            .cx
            .sources
            .class_index(class)
            .is_some_and(|i| self.cx.sources.generic_location_type(i).is_some())
        {
            return self.cx.sources.site_location(self.cx.model, class);
        }
        self.types().location(class)
    }

    pub(crate) fn name_range(&self, pos: TextSize, name: &str) -> TextRange {
        let root = self.cx.sources.root(self.cx.scope.file_index);
        root.syntax()
            .token_at_offset(pos)
            .right_biased()
            .filter(|t| t.text_range().start() == pos)
            .map(|t| t.text_range())
            .unwrap_or_else(|| TextRange::at(pos, TextSize::of(name)))
    }

    pub(crate) fn declare_local(
        &mut self,
        name: Symbol,
        ty: Type,
        pos: TextSize,
        at: Option<Span>,
        info: LocalInfo,
    ) -> LocalId {
        let options = &self.cx.sources.options;
        let unnamed =
            name.as_str() == "_" && options.source >= if options.ecj.active { 22 } else { 9 };
        if at.is_some() && !unnamed {
            self.check_local_hiding(name, info.kind, pos);
        }
        if let Some(at) = at
            && !unnamed
            && !matches!(ty, Type::Error)
            && let Some(existing) = self.lookup_local(name)
            && !matches!(self.locals[existing.index()].ty, Type::Error)
        {
            let outside_lambda = self
                .lambda_start
                .is_some_and(|first| existing.index() < first);
            let key = match info.kind {
                VarKind::Param if self.lambda_params && outside_lambda => {
                    messages::LAMBDA_REDECLARES_PARAMETER
                }
                VarKind::Param | VarKind::CatchParam | VarKind::MultiCatchParam => {
                    messages::ALREADY_DEFINED_PARAMETER
                }
                _ if outside_lambda => messages::LAMBDA_REDECLARES_LOCAL,
                _ => messages::ALREADY_DEFINED_LOCAL,
            };
            let at = if self.cx.sources.options.ecj.active {
                Span::new(
                    at.file,
                    TextRange::new(
                        at.range.start(),
                        self.name_range(pos, name.as_str())
                            .end()
                            .max(at.range.start()),
                    ),
                )
            } else {
                at
            };
            let ecj = self.syms().ecj;
            if ecj && key == messages::ALREADY_DEFINED_LOCAL && self.pattern_variable(existing) {
                let at = Span::new(at.file, self.name_range(pos, name.as_str()));
                self.error(messages::MATCH_BINDING_EXISTS, at, &[]);
            } else {
                self.already_defined(key, at, name.as_str());
            }
        }
        if let Some(at) = at.filter(|_| !unnamed && self.untyped_var(name).is_some()) {
            let key = match info.kind {
                VarKind::Param => messages::ALREADY_DEFINED_PARAMETER,
                _ => messages::ALREADY_DEFINED_LOCAL,
            };
            self.already_defined(key, at, name.as_str());
        }
        let id = LocalId(self.locals.len() as u32);
        self.locals.push(LocalVar {
            name,
            ty,
            pos,
            synthetic: false,
            is_final: info.is_final,
            constant: info.constant.is_some(),
            kind: info.kind,
            annos: Vec::new(),
            decl_annos: Vec::new(),
        });
        self.info.push(info);
        if !unnamed && let Some(scope) = self.scopes.last_mut() {
            scope.push(id);
        }
        id
    }

    pub(crate) fn synthetic_local(&mut self, name: &str, ty: Type, pos: TextSize) -> LocalId {
        let id = LocalId(self.locals.len() as u32);
        self.locals.push(LocalVar {
            name: Symbol::intern(name),
            ty,
            pos,
            synthetic: true,
            is_final: false,
            constant: false,
            kind: VarKind::Local,
            annos: Vec::new(),
            decl_annos: Vec::new(),
        });
        self.info.push(LocalInfo {
            is_final: false,
            constant: None,
            has_init: true,
            kind: VarKind::Local,
        });
        id
    }

    pub(crate) fn untyped_var(&self, name: Symbol) -> Option<Span> {
        let mut vars = self.untyped_vars.iter().filter(|_| !self.syms().ecj);
        vars.find(|(var, _)| *var == name).map(|(_, at)| *at)
    }

    pub(crate) fn lookup_local(&self, name: Symbol) -> Option<LocalId> {
        for scope in self.scopes.iter().rev() {
            for &id in scope.iter().rev() {
                let local = &self.locals[id.index()];
                if local.name == name
                    && !self
                        .scope
                        .hidden_body
                        .is_some_and(|b| b.contains_inclusive(local.pos))
                {
                    return Some(id);
                }
            }
        }
        None
    }

    pub(crate) fn resolve_type_node(&mut self, ty: &ast::Type) -> Type {
        let mut diags = Vec::new();
        let t = self.scope.resolve_type(ty, &mut diags);
        if !self.constant_only {
            self.diags.extend(diags);
        }
        t
    }

    pub(crate) fn new_target(&mut self, label: Option<Symbol>, is_loop: bool) -> TargetId {
        let id = TargetId(self.cx.next_id());
        self.targets.push(Target {
            id,
            label,
            is_loop,
            is_switch: false,
            loop_target: None,
            is_switch_expr: false,
        });
        id
    }

    pub(crate) fn switch_target(&mut self, expression: bool) -> TargetId {
        let id = TargetId(self.cx.next_id());
        self.targets.push(Target {
            id,
            label: None,
            is_loop: false,
            is_switch: !expression,
            loop_target: None,
            is_switch_expr: expression,
        });
        id
    }

    pub fn block(&mut self, block: &ast::Block) -> Block {
        let range = block.syntax().text_range();
        let mut end = range.end();
        let mut offset = range.start();
        let mut count = 0;
        for child in block.syntax().green().children() {
            if let Some(node) = child.as_node() {
                count += usize::from(ast::Stmt::can_cast(SyntaxKind::from_raw(node.kind().0)));
                offset += node.text_len();
            } else if let Some(token) = child.as_token() {
                if SyntaxKind::from_raw(token.kind().0) == R_BRACE {
                    end = offset;
                }
                offset += token.text_len();
            }
        }
        self.scopes.push(Vec::new());
        let mut stmts = Vec::with_capacity(count);
        for s in block.statements() {
            self.stmt_into(&s, &mut stmts);
        }
        self.scopes.pop();
        Block { stmts, end }
    }

    pub(crate) fn stmt_into(&mut self, s: &ast::Stmt, out: &mut Vec<Stmt>) {
        self.analyze_stmt(s.syntax(), |a| a.stmt_into_unanalyzed(s, out));
    }

    pub(crate) fn stmt_into_unanalyzed(&mut self, s: &ast::Stmt, out: &mut Vec<Stmt>) {
        merapi_model::set_read_pos(self.cx.file, u32::from(s.syntax().text_range().start()));
        if let ast::Stmt::LocalVarDecl(decl) = s {
            self.local_var_decl(decl, out);
            return;
        }
        out.push(self.stmt(s));
    }

    fn sub_stmt(&mut self, s: Option<ast::Stmt>, node: &SyntaxNode) -> Stmt {
        match s {
            Some(s) => {
                self.scopes.push(Vec::new());
                if !matches!(s, ast::Stmt::LocalVarDecl(_)) {
                    let stmt = self.analyze_stmt(s.syntax(), |a| {
                        merapi_model::set_read_pos(
                            a.cx.file,
                            u32::from(s.syntax().text_range().start()),
                        );
                        a.stmt(&s)
                    });
                    self.scopes.pop();
                    return stmt;
                }
                let mut out = Vec::new();
                self.stmt_into(&s, &mut out);
                self.scopes.pop();
                if out.len() == 1 {
                    out.pop().unwrap_or(Stmt {
                        kind: StmtKind::Empty,
                        pos: start(node),
                    })
                } else {
                    Stmt {
                        kind: StmtKind::Block(Block {
                            stmts: out,
                            end: s.syntax().text_range().end(),
                        }),
                        pos: start(s.syntax()),
                    }
                }
            }
            None => Stmt {
                kind: StmtKind::Empty,
                pos: start(node),
            },
        }
    }

    pub fn condition(&mut self, e: Option<ast::Expr>, node: &SyntaxNode) -> Expr {
        let Some(e) = e else {
            return Expr::error(start(node));
        };
        self.boolean_expr(&e)
    }

    fn paren_condition(&mut self, e: Option<ast::Expr>, node: &SyntaxNode) -> Expr {
        let paren = e.as_ref().and_then(|e| e.syntax().parent());
        let mut cond = self.condition(e, node);
        if let Some(paren) = paren {
            cond.set_start(paren.text_range().start());
        }
        cond
    }

    pub fn boolean_expr(&mut self, e: &ast::Expr) -> Expr {
        let boolean = Type::Primitive(PrimitiveType::Boolean);
        let inner = crate::lambda::strip_parens(e);
        let is_switch =
            |e: &ast::Expr| matches!(crate::lambda::strip_parens(e), ast::Expr::SwitchExpr(_));
        let ecj = self.cx.sources.options.ecj.active;
        if let ast::Expr::ConditionalExpr(c) = &inner
            && !ecj
            && let Some(v) = self.conditional_to(c, &boolean)
        {
            return v;
        }
        let poly = !ecj && (crate::infer::is_poly_call(&inner) || is_switch(&inner));
        if poly {
            self.expected = Some(boolean);
        }
        let functional = matches!(inner, ast::Expr::LambdaExpr(_) | ast::Expr::MethodRef(_));
        if functional && !ecj {
            return self.expr_to(e, &Type::Primitive(PrimitiveType::Boolean));
        }
        let value = self.value(e);
        self.expected = None;
        if ecj {
            self.ecj_accidental_assignment(&value, e);
        }
        self.boolean_value(value, e)
    }

    fn ecj_accidental_assignment(&mut self, value: &Expr, node: &ast::Expr) {
        if matches!(
            value.kind,
            ExprKind::Assign { .. } | ExprKind::Let { .. } | ExprKind::Seq { .. }
        ) && !self.speculative
            && value.ty == Type::Primitive(PrimitiveType::Boolean)
            && let ast::Expr::AssignExpr(assignment) = crate::lambda::strip_parens(node)
            && assignment.op() == Some(EQ)
        {
            let at = Span::new(self.cx.file, crate::unused::trimmed_range(node.syntax()));
            self.diags.push(
                Diagnostic::warning(crate::ecj_messages::ACCIDENTAL_BOOLEAN_ASSIGNMENT).at(at),
            );
        }
    }

    fn ecj_annotation_superinterfaces(&mut self, nodes: &[ast::Type]) {
        let interfaces = &self.cx.info.interfaces;
        let mut found: Vec<Type> = interfaces.to_vec();
        if interfaces.len() != nodes.len() {
            let resolved = nodes
                .iter()
                .map(|n| self.scope.resolve_type(n, &mut Vec::new()));
            found = resolved.collect();
            for i in 0..found.len() {
                let known = |t: &Type| t.class_id() == found[i].class_id();
                if !interfaces.iter().any(known) || found[..i].iter().any(known) {
                    found[i] = Type::Error;
                }
            }
        }
        for (ty, node) in found.iter().zip(nodes) {
            let class = ty.class_id().and_then(|c| self.model().complete(c).ok());
            if class.is_some_and(|c| c.flags.contains(Flags::ANNOTATION)) {
                let at = Span::new(self.cx.file, crate::unused::trimmed_range(node.syntax()));
                self.diags.push(
                    Diagnostic::warning(crate::ecj_messages::ANNOTATION_AS_SUPERINTERFACE)
                        .arg(self.ecj_short_type(ty))
                        .arg(self.types().simple_name(self.cx.class))
                        .at(at),
                );
            }
        }
    }

    fn ecj_varargs_need_cast(
        &mut self,
        cand: &crate::resolve::Cand,
        args: &[Expr],
        list: Option<&ast::ArgList>,
    ) {
        fn shape(t: &Type) -> (usize, &Type) {
            match t {
                Type::Array(e) => {
                    let (n, leaf) = shape(e);
                    (n + 1, leaf)
                }
                _ => (0, t),
            }
        }
        let (Some(last), Some(varargs @ Type::Array(element)), Some(list)) =
            (args.last(), cand.params.last(), list)
        else {
            return;
        };
        let (dims, leaf) = shape(varargs);
        let (mut found, found_leaf) = shape(&last.ty);
        let primitive = |t: &Type| matches!(t, Type::Primitive(_));
        let report = if last.ty == Type::Null {
            !(primitive(leaf) && dims == 1)
        } else {
            let types = self.types();
            let compatible = |t: &Type| {
                !matches!(
                    types.is_subtype_unchecked(&last.ty, t),
                    crate::generics::Conversion::No
                )
            };
            let wide = found >= dims;
            found -= usize::from(wide && primitive(found_leaf) && found > 0);
            wide && (dims < found
                || dims == found
                    && last.ty != *varargs
                    && types.erasure(found_leaf) != types.erasure(leaf)
                    && compatible(element)
                    && compatible(varargs))
        };
        let Some(call) = list.syntax().parent().filter(|_| report) else {
            return;
        };
        let constructor = cand.name.as_str() == "<init>";
        let shown = self.ecj_short_type(&last.ty);
        let array = self.ecj_short_type(varargs);
        let element = self.ecj_short_type(element);
        let params = self.ecj_shown_params(cand);
        let owner = self.ecj_short_type(&Type::class(cand.owner));
        let (key, args) = match constructor {
            true => (
                crate::ecj_messages::CONSTRUCTOR_VARARGS_NEED_CAST,
                vec![shown, array, owner, params, element],
            ),
            false => (
                crate::ecj_messages::METHOD_VARARGS_NEED_CAST,
                vec![shown, array, cand.name.to_string(), params, owner, element],
            ),
        };
        let at = Span::new(self.cx.file, crate::unused::statement_range(&call));
        let mut d = Diagnostic::warning(key).at(at);
        d.args = args;
        self.diags.push(d);
    }

    pub fn boolean_value(&mut self, value: Expr, node: &ast::Expr) -> Expr {
        let boolean = Type::Primitive(PrimitiveType::Boolean);
        self.assign_convert(value, &boolean, node.syntax())
    }

    fn local_annotation_sealed_cascade(&mut self, d: &ast::AnnotationTypeDecl) -> bool {
        if !self.cx.sources.options.ecj.active {
            return false;
        }
        let Some(mods) = d.modifiers() else {
            return false;
        };
        let mod_tokens: Vec<SyntaxToken> = mods
            .syntax()
            .descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| !t.kind().is_trivia())
            .collect();
        let decl_toks: Vec<SyntaxToken> = d
            .syntax()
            .descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| !t.kind().is_trivia())
            .collect();
        let permits_gate = d.permits_clause().is_some()
            && decl_toks
                .iter()
                .position(|t| t.kind() == PERMITS_KW)
                .is_some_and(|i| decl_toks.get(i + 1).is_some_and(|t| t.kind() == IDENT));
        if permits_gate {
            return false;
        }
        let sealed_pos: Vec<usize> = mod_tokens
            .iter()
            .enumerate()
            .filter(|(_, t)| t.kind() == SEALED_KW)
            .map(|(i, _)| i)
            .collect();
        let nonsealed_pos: Vec<usize> = mod_tokens
            .iter()
            .enumerate()
            .filter(|(_, t)| t.kind() == NON_SEALED_KW)
            .map(|(i, _)| i)
            .collect();
        let dirty_before = |upto: usize| {
            mod_tokens[..upto]
                .iter()
                .any(|t| matches!(t.kind(), PUBLIC_KW | PROTECTED_KW | PRIVATE_KW | STATIC_KW))
        };
        let annotation_starts: Vec<TextSize> = mods
            .annotations()
            .flat_map(|a| {
                a.syntax()
                    .descendants_with_tokens()
                    .filter_map(|e| e.into_token())
                    .map(|t| t.text_range().start())
            })
            .collect();
        let gap_allowed = |from: usize, to: usize| {
            mod_tokens[from..to].iter().all(|t| {
                matches!(t.kind(), FINAL_KW | ABSTRACT_KW | STATIC_KW | STRICTFP_KW)
                    || annotation_starts.contains(&t.text_range().start())
            })
        };
        let file = self.cx.file;
        if sealed_pos.len() == 1 && nonsealed_pos.is_empty() {
            let si = sealed_pos[0];
            let tok = &mod_tokens[si];
            if !dirty_before(si) {
                let at = token_span(file, tok);
                self.error(
                    merapi_syntax::messages::INSERT_TO_COMPLETE,
                    at,
                    &[
                        "VariableDeclarators".to_string(),
                        "LocalVariableDeclaration".to_string(),
                    ],
                );
                self.error(
                    merapi_syntax::messages::INSERT_TO_COMPLETE,
                    at,
                    &[";".to_string(), "BlockStatements".to_string()],
                );
                return true;
            }
            return false;
        }
        if sealed_pos.len() == 2 && nonsealed_pos.is_empty() && sealed_pos[1] == sealed_pos[0] + 1 {
            let tok = &mod_tokens[sealed_pos[1]];
            if !dirty_before(sealed_pos[0]) {
                let at = token_span(file, tok);
                self.error(
                    merapi_syntax::messages::INSERT_TO_COMPLETE,
                    at,
                    &[";".to_string(), "BlockStatements".to_string()],
                );
                return true;
            }
            return false;
        }
        if sealed_pos.len() == 2
            && nonsealed_pos.is_empty()
            && sealed_pos[1] > sealed_pos[0] + 1
            && !dirty_before(sealed_pos[0])
            && gap_allowed(sealed_pos[0] + 1, sealed_pos[1])
        {
            let first_at = token_span(file, &mod_tokens[sealed_pos[0]]);
            self.error(
                merapi_syntax::messages::INSERT_TO_COMPLETE,
                first_at,
                &[
                    "VariableDeclarators".to_string(),
                    "LocalVariableDeclaration".to_string(),
                ],
            );
            self.error(
                merapi_syntax::messages::INSERT_TO_COMPLETE,
                first_at,
                &[";".to_string(), "BlockStatements".to_string()],
            );
            let second_at = token_span(file, &mod_tokens[sealed_pos[1]]);
            self.error(
                merapi_syntax::messages::INSERT_TO_COMPLETE,
                second_at,
                &[
                    "VariableDeclarators".to_string(),
                    "LocalVariableDeclaration".to_string(),
                ],
            );
            self.error(
                merapi_syntax::messages::INSERT_TO_COMPLETE,
                second_at,
                &[
                    ";".to_string(),
                    "LocalVariableDeclarationStatement".to_string(),
                ],
            );
            return true;
        }
        if sealed_pos.is_empty() && nonsealed_pos.len() == 1 {
            let ni = nonsealed_pos[0];
            let tok = &mod_tokens[ni];
            let start = tok.text_range().start();
            if ni == 0 && start > TextSize::from(0) {
                let at = Span::new(file, TextRange::new(start - TextSize::from(1), start));
                self.error(
                    merapi_syntax::messages::EXPECTED,
                    at,
                    &[
                        "(".to_string(),
                        "`~`".to_string(),
                        "~".to_string(),
                        "(".to_string(),
                    ],
                );
                let sealed_at = Span::new(
                    file,
                    TextRange::new(start + TextSize::from(4), tok.text_range().end()),
                );
                self.error(
                    merapi_syntax::messages::INSERT_TO_COMPLETE,
                    sealed_at,
                    &[")".to_string(), "Expression".to_string()],
                );
                self.error(
                    merapi_syntax::messages::INSERT_TO_COMPLETE,
                    sealed_at,
                    &[
                        "AssignmentOperator Expression".to_string(),
                        "Assignment".to_string(),
                    ],
                );
                self.error(
                    merapi_syntax::messages::INSERT_TO_COMPLETE,
                    sealed_at,
                    &[";".to_string(), "BlockStatements".to_string()],
                );
                return true;
            }
            return false;
        }
        if sealed_pos.len() == 1
            && nonsealed_pos.len() == 1
            && sealed_pos[0] < nonsealed_pos[0]
            && !dirty_before(sealed_pos[0])
        {
            let si = sealed_pos[0];
            let ni = nonsealed_pos[0];
            let tok = &mod_tokens[ni];
            let start = tok.text_range().start();
            let sealed_at = Span::new(
                file,
                TextRange::new(start + TextSize::from(4), tok.text_range().end()),
            );
            if ni == si + 1 {
                let non_at = Span::new(file, TextRange::new(start, start + TextSize::from(3)));
                self.error(
                    merapi_syntax::messages::EXPECTED_AFTER_THIS_TOKEN,
                    non_at,
                    &["non".to_string(), "=".to_string()],
                );
                self.error(
                    merapi_syntax::messages::INSERT_TO_COMPLETE,
                    sealed_at,
                    &[
                        ":: IdentifierOrNew".to_string(),
                        "ReferenceExpression".to_string(),
                    ],
                );
                self.error(
                    merapi_syntax::messages::INSERT_TO_COMPLETE,
                    sealed_at,
                    &[";".to_string(), "BlockStatements".to_string()],
                );
                return true;
            }
            if !gap_allowed(si + 1, ni) {
                return false;
            }
            if si == 0 && ni == si + 2 {
                let gap_tok = &mod_tokens[si + 1];
                self.error(
                    merapi_syntax::messages::INVALID_TOKEN,
                    token_span(file, gap_tok),
                    &[gap_tok.text().to_string(), "AssignmentOperator".to_string()],
                );
                self.error(
                    merapi_syntax::messages::INSERT_TO_COMPLETE,
                    sealed_at,
                    &[
                        ":: IdentifierOrNew".to_string(),
                        "ReferenceExpression".to_string(),
                    ],
                );
                self.error(
                    merapi_syntax::messages::INSERT_TO_COMPLETE,
                    sealed_at,
                    &[";".to_string(), "BlockStatements".to_string()],
                );
                return true;
            }
            let first_at = token_span(file, &mod_tokens[si]);
            self.error(
                merapi_syntax::messages::INSERT_TO_COMPLETE,
                first_at,
                &[
                    "VariableDeclarators".to_string(),
                    "LocalVariableDeclaration".to_string(),
                ],
            );
            self.error(
                merapi_syntax::messages::INSERT_TO_COMPLETE,
                first_at,
                &[";".to_string(), "BlockStatements".to_string()],
            );
            if ni == si + 2 {
                let gap_tok = &mod_tokens[si + 1];
                self.error(
                    merapi_syntax::messages::EXPECTED,
                    token_span(file, gap_tok),
                    &[
                        "(".to_string(),
                        format!("`{}`", gap_tok.text()),
                        gap_tok.text().to_string(),
                        "(".to_string(),
                    ],
                );
            } else {
                const REPLACE_TOKENS: MessageKey = MessageKey {
                    code: "M4101",
                    merapi: "expected {0} instead of these tokens",
                    javac: "{0} expected instead of these tokens",
                    ecj: "Syntax error on tokens, {0} expected instead",
                    raw: "",
                };
                let gap_at = Span::new(
                    file,
                    TextRange::new(
                        mod_tokens[si + 1].text_range().start(),
                        mod_tokens[ni - 1].text_range().end(),
                    ),
                );
                self.error(REPLACE_TOKENS, gap_at, &["(".to_string()]);
            }
            self.error(
                merapi_syntax::messages::INSERT_TO_COMPLETE,
                sealed_at,
                &[")".to_string(), "Expression".to_string()],
            );
            self.error(
                merapi_syntax::messages::INSERT_TO_COMPLETE,
                sealed_at,
                &[
                    "AssignmentOperator Expression".to_string(),
                    "Assignment".to_string(),
                ],
            );
            self.error(
                merapi_syntax::messages::INSERT_TO_COMPLETE,
                sealed_at,
                &[";".to_string(), "Statement".to_string()],
            );
            return true;
        }
        false
    }

    pub fn stmt(&mut self, s: &ast::Stmt) -> Stmt {
        let node = s.syntax();
        let pos = pref(node);
        if self.cx.sources.options.ecj.active
            && match s {
                ast::Stmt::IfStmt(i) => i.condition().is_none(),
                ast::Stmt::WhileStmt(w) => w.condition().is_none(),
                ast::Stmt::DoStmt(d) => d.condition().is_none(),
                ast::Stmt::SwitchStmt(sw) => sw.selector().is_none(),
                ast::Stmt::SynchronizedStmt(sy) => sy.lock().is_none(),
                _ => false,
            }
        {
            return Stmt {
                kind: StmtKind::Empty,
                pos,
            };
        }
        let kind = match s {
            ast::Stmt::Block(b) => StmtKind::Block(self.block(b)),
            ast::Stmt::LocalVarDecl(_) => {
                let mut out = Vec::new();
                self.stmt_into(s, &mut out);
                StmtKind::Block(Block {
                    stmts: out,
                    end: node.text_range().end(),
                })
            }
            ast::Stmt::ExprStmt(e) => match e.expr() {
                Some(expr) => {
                    if let ast::Expr::MethodCall(mc) = &expr
                        && mc.is_constructor_invocation()
                        && self.cx.sources.options.javac >= 22
                    {
                        StmtKind::Expr(self.ctor_invocation(mc).0)
                    } else if let ast::Expr::MethodCall(mc) = &expr
                        && mc.is_constructor_invocation()
                    {
                        self.error(
                            messages::CALL_MUST_BE_FIRST_STMT_IN_CTOR,
                            self.span_of(mc.syntax()),
                            &[mc.name().map(|t| t.text().to_string()).unwrap_or_default()],
                        );
                        StmtKind::Empty
                    } else {
                        StmtKind::Expr(self.expr(&expr))
                    }
                }
                None => StmtKind::Empty,
            },
            ast::Stmt::IfStmt(i) => {
                let cond = self.paren_condition(i.condition(), node);
                let cb = self.take_bindings();
                let then = Box::new(
                    self.in_bindings(&cb.when_true, |a| a.sub_stmt(i.then_branch(), node)),
                );
                let otherwise = i.else_branch().map(|e| {
                    Box::new(self.in_bindings(&cb.when_false, |a| a.sub_stmt(Some(e), node)))
                });
                if otherwise.is_none()
                    && let Some(ast::Stmt::EmptyStmt(empty)) = i.then_branch()
                {
                    let at = self.span_of(empty.syntax());
                    self.warn("empty", crate::lint_messages::EMPTY_IF, at, &[]);
                }
                if !cb.is_empty() {
                    let file = self.cx.file;
                    let alive_then = crate::flow::stmt_can_complete(file, &then);
                    let alive_else = otherwise
                        .as_ref()
                        .is_none_or(|o| crate::flow::stmt_can_complete(file, o));
                    if alive_then && !alive_else {
                        self.preserve_bindings(&cb.when_true);
                    } else if alive_else && !alive_then {
                        self.preserve_bindings(&cb.when_false);
                    }
                }
                StmtKind::If {
                    cond,
                    then,
                    otherwise,
                }
            }
            ast::Stmt::WhileStmt(w) => {
                let target = self.loop_target();
                let cond = self.paren_condition(w.condition(), node);
                let cb = self.take_bindings();
                let body =
                    Box::new(self.in_bindings(&cb.when_true, |a| a.sub_stmt(w.body(), node)));
                self.targets.pop();
                if !cb.when_false.is_empty() && !crate::flow::breaks_to(self.cx.file, &body, target)
                {
                    self.preserve_bindings(&cb.when_false);
                }
                StmtKind::While { target, cond, body }
            }
            ast::Stmt::DoStmt(d) => {
                let target = self.loop_target();
                let body = Box::new(self.sub_stmt(d.body(), node));
                self.targets.pop();
                let cond = self.paren_condition(d.condition(), node);
                let cb = self.take_bindings();
                if !cb.when_false.is_empty() && !crate::flow::breaks_to(self.cx.file, &body, target)
                {
                    self.preserve_bindings(&cb.when_false);
                }
                StmtKind::DoWhile { target, body, cond }
            }
            ast::Stmt::ForStmt(f) => {
                self.scopes.push(Vec::new());
                let mut init = Vec::new();
                if let Some(fi) = f.init() {
                    if let Some(decl) = fi.local_var_decl() {
                        self.analyze_stmt(decl.syntax(), |a| a.local_var_decl(&decl, &mut init));
                    } else {
                        for es in fi.expressions() {
                            if let Some(e) = es.expr() {
                                let ex = self.analyze_stmt(es.syntax(), |a| a.expr(&e));
                                init.push(Stmt {
                                    kind: StmtKind::Expr(ex),
                                    pos: start(es.syntax()),
                                });
                            }
                        }
                    }
                }
                let cond = f.condition().map(|c| self.boolean_expr(&c));
                let cb = self.take_bindings();
                let target = self.loop_target();
                let mut update = Vec::new();
                self.scopes.push(cb.when_true.clone());
                if let Some(fu) = f.update() {
                    for es in fu.expressions() {
                        if let Some(e) = es.expr() {
                            let ex = self.analyze_stmt(es.syntax(), |a| a.expr(&e));
                            update.push(Stmt {
                                kind: StmtKind::Expr(ex),
                                pos: start(es.syntax()),
                            });
                        }
                    }
                }
                let body = Box::new(self.sub_stmt(f.body(), node));
                self.scopes.pop();
                self.targets.pop();
                self.scopes.pop();
                if !cb.when_false.is_empty() && !crate::flow::breaks_to(self.cx.file, &body, target)
                {
                    self.preserve_bindings(&cb.when_false);
                }
                StmtKind::For {
                    target,
                    init,
                    cond,
                    update,
                    body,
                }
            }
            ast::Stmt::ForeachStmt(f) => self.foreach(f, node),
            ast::Stmt::LabeledStmt(l) => {
                let label = l.label().map(|t| Symbol::intern(&ast::token_name(&t)));
                if let Some(name) = label
                    && self.targets.iter().any(|t| t.label == Some(name))
                {
                    self.error(
                        messages::LABEL_IN_USE,
                        self.span_at(start(node), node),
                        &[name.to_string()],
                    );
                }
                let target = self.new_target(label, false);
                let outer =
                    std::mem::replace(&mut self.labeled_loop, labels_loop(l).then_some(target));
                let mark = self.preserved.len();
                let depth = self.scopes.len() + 1;
                let body = Box::new(self.sub_stmt(l.body(), node));
                self.labeled_loop = outer;
                self.targets.pop();
                let escaped: Vec<LocalId> = self.preserved[mark..]
                    .iter()
                    .filter(|(_, d)| *d == depth)
                    .map(|(id, _)| *id)
                    .collect();
                if !escaped.is_empty() && !crate::flow::breaks_to(self.cx.file, &body, target) {
                    self.preserve_bindings(&escaped);
                }
                StmtKind::Labeled {
                    target,
                    name: label,
                    body,
                }
            }
            ast::Stmt::BreakStmt(b) => self.jump(b.label(), node, true),
            ast::Stmt::ContinueStmt(c) => self.jump(c.label(), node, false),
            ast::Stmt::ReturnStmt(r) => self.return_stmt(r, node),
            ast::Stmt::ThrowStmt(t) => match t.expr() {
                Some(e) => {
                    let v = self.value(&e);
                    let throwable = self
                        .model()
                        .find("java/lang/Throwable")
                        .map(Type::class)
                        .unwrap_or(Type::Error);
                    if self.cx.sources.options.ecj.active
                        && !matches!(v.ty, Type::Error | Type::Null)
                        && !self.types().is_subtype(&v.ty, &throwable)
                    {
                        let at = self.span_of(e.syntax());
                        let args = [self.display(&v.ty)];
                        self.error(messages::CANNOT_THROW_TYPE, at, &args);
                        StmtKind::Throw(Expr::error(start(e.syntax())))
                    } else {
                        let at = match self.types().is_subtype(&v.ty, &throwable) {
                            true => e.syntax(),
                            false => node,
                        };
                        let v = self.assign_convert(v, &throwable, at);
                        StmtKind::Throw(v)
                    }
                }
                None => StmtKind::Empty,
            },
            ast::Stmt::EmptyStmt(_) => StmtKind::Empty,
            ast::Stmt::InterfaceDecl(_) if self.cx.sources.options.source < 16 => {
                let pos =
                    token_start_of(node, |k| k == INTERFACE_KW).unwrap_or_else(|| start(node));
                let at = self.span_at(pos, node);
                self.error(messages::INTF_NOT_ALLOWED_HERE, at, &[]);
                self.local_class_stmt(node)
            }
            ast::Stmt::ClassDecl(_)
            | ast::Stmt::InterfaceDecl(_)
            | ast::Stmt::EnumDecl(_)
            | ast::Stmt::RecordDecl(_) => self.local_class_stmt(node),
            ast::Stmt::AnnotationTypeDecl(d) => {
                if !self.local_annotation_sealed_cascade(d) {
                    if self.cx.sources.options.ecj.active {
                        if let Some(name) = d.name() {
                            let at = merapi_span::Span::new(self.cx.file, name.text_range());
                            self.error(
                                messages::ECJ_ANNOTATION_IN_INNER_TYPE,
                                at,
                                &[ast::token_name(&name).to_string()],
                            );
                        }
                    } else {
                        let pos = token_start_of(node, |k| k == INTERFACE_KW)
                            .unwrap_or_else(|| start(node));
                        let at = self.span_at(pos, node);
                        self.error(messages::ANNOTATION_DECL_NOT_ALLOWED_HERE, at, &[]);
                    }
                }
                StmtKind::Empty
            }
            ast::Stmt::TryStmt(t) => self.try_stmt(t, node),
            ast::Stmt::SwitchStmt(sw) => self.switch_stmt(sw, node),
            ast::Stmt::SynchronizedStmt(sy) => self.synchronized_stmt(sy, node),
            ast::Stmt::YieldStmt(y) => self.yield_stmt(y, node),
            ast::Stmt::AssertStmt(a) => self.assert_stmt(a, node),
        };
        Stmt { kind, pos }
    }

    fn loop_target(&mut self) -> TargetId {
        let id = TargetId(self.cx.next_id());
        if let Some(t) = self.targets.last_mut()
            && self.labeled_loop == Some(t.id)
        {
            t.loop_target = Some(id);
            self.labeled_loop = None;
        }
        self.targets.push(Target {
            id,
            label: None,
            is_loop: true,
            is_switch: false,
            loop_target: None,
            is_switch_expr: false,
        });
        id
    }

    fn jump(&mut self, label: Option<SyntaxToken>, node: &SyntaxNode, is_break: bool) -> StmtKind {
        let at = self.span_at(start(node), node);
        let crossing = if is_break {
            messages::BREAK_OUTSIDE_SWITCH_EXPRESSION
        } else {
            messages::CONTINUE_OUTSIDE_SWITCH_EXPRESSION
        };
        let mut pending = false;
        match label {
            Some(tok) => {
                let name = Symbol::intern(&ast::token_name(&tok));
                let mut found = None;
                for t in self.targets.iter().rev() {
                    if t.label == Some(name) {
                        found = Some(*t);
                        break;
                    }
                    if t.is_switch_expr {
                        pending = true;
                    }
                }
                match found {
                    None if pending && self.syms().ecj => {
                        self.error(crossing, at, &[]);
                        StmtKind::Break(TargetId(u32::MAX))
                    }
                    None => {
                        self.error(messages::UNDEF_LABEL, at, &[name.to_string()]);
                        StmtKind::Break(TargetId(u32::MAX))
                    }
                    Some(_) if pending => {
                        self.error(crossing, at, &[]);
                        StmtKind::Break(TargetId(u32::MAX))
                    }
                    Some(t) if is_break => StmtKind::Break(t.id),
                    Some(t) => match t.loop_target {
                        Some(l) => StmtKind::Continue(l),
                        None => {
                            self.error(messages::NOT_LOOP_LABEL, at, &[name.to_string()]);
                            StmtKind::Break(TargetId(u32::MAX))
                        }
                    },
                }
            }
            None => {
                let mut found = None;
                for t in self.targets.iter().rev() {
                    if t.is_loop || (is_break && t.is_switch) {
                        found = Some(*t);
                        break;
                    }
                    if t.is_switch_expr {
                        pending = true;
                    }
                }
                let into_switch = is_break
                    && !self.syms().ecj
                    && found.is_some_and(|t| t.is_switch && !t.is_loop);
                match found {
                    _ if pending && !into_switch => {
                        self.error(crossing, at, &[]);
                        StmtKind::Break(TargetId(u32::MAX))
                    }
                    Some(t) if is_break => StmtKind::Break(t.id),
                    Some(t) => StmtKind::Continue(t.id),
                    None => {
                        let key = if is_break {
                            messages::BREAK_OUTSIDE
                        } else {
                            messages::CONT_OUTSIDE
                        };
                        self.error(key, at, &[]);
                        StmtKind::Break(TargetId(u32::MAX))
                    }
                }
            }
        }
    }

    fn return_stmt(&mut self, r: &ast::ReturnStmt, node: &SyntaxNode) -> StmtKind {
        if !self.yields.is_empty() {
            let at = self.span_at(start(node), node);
            self.error(messages::RETURN_OUTSIDE_SWITCH_EXPRESSION, at, &[]);
            if let Some(e) = r.expr() {
                let _ = self.expr(&e);
            }
            return StmtKind::Empty;
        }
        if self.lambda.is_some() {
            return self.lambda_return_stmt(r, node);
        }
        let at = self.span_at(start(node), node);
        let ecj = self.cx.sources.options.ecj.active;
        let ret = match &self.ret {
            None if ecj && r.expr().is_some() => Some(Type::Void),
            ret => ret.clone(),
        };
        if self.compact_at.is_some() && ecj {
            self.diags
                .push(Diagnostic::error(messages::ECJ_COMPACT_CONSTRUCTOR_RETURN).at(at));
        }
        if let Some(compact) = self.compact_at.filter(|_| !ecj) {
            self.diags.push(
                Diagnostic::error(messages::INVALID_CANONICAL_CONSTRUCTOR_IN_RECORD)
                    .arg("compact")
                    .arg("<init>")
                    .arg("compact constructor must not have return statements")
                    .at(compact),
            );
            return StmtKind::Return(None);
        }
        match (r.expr(), ret) {
            (Some(e), Some(Type::Void)) if !ecj => {
                let at = self.span_of(e.syntax());
                self.error(messages::UNEXPECTED_RETURN_VALUE, at, &[]);
                self.void_result(&e, None);
                StmtKind::Return(None)
            }
            (Some(e), Some(Type::Void)) => {
                let mark = self.diags.len();
                let value = self.expr(&e);
                if ecj
                    && value.is_error()
                    && !{
                        let outer = match crate::lambda::strip_parens(&e) {
                            ast::Expr::MethodCall(mc) => mc.name().map(|n| n.text_range()),
                            _ => None,
                        };
                        self.diags[mark.min(self.diags.len())..].iter().any(|d| {
                            (d.key == messages::ECJ_METHOD_NOT_VISIBLE
                                || d.key == messages::NON_STATIC_METHOD
                                || d.key == messages::BOUND_MISMATCH_METHOD)
                                && outer.is_some_and(|r| {
                                    d.primary
                                        .as_ref()
                                        .is_some_and(|l| l.span.range.start() == r.start())
                                })
                        })
                    }
                {
                    return StmtKind::Return(None);
                }
                self.error(
                    messages::UNEXPECTED_RETURN_VALUE,
                    self.span_of(e.syntax()),
                    &[],
                );
                StmtKind::Return(None)
            }
            (Some(e), Some(ty)) => StmtKind::Return(Some(self.expr_to(&e, &ty))),
            (None, Some(Type::Void)) => StmtKind::Return(None),
            (None, Some(ty)) if ecj && crate::ecj_spans::unknown_type(&ty) => {
                let shown = crate::ecj_spans::declared_return_type(node);
                self.error(messages::MISSING_RETURN_VALUE, at, &[shown]);
                StmtKind::Return(None)
            }
            (None, Some(Type::Error)) => StmtKind::Return(None),
            (None, Some(ty)) => {
                let broken = self.cx.sources.options.ecj.active
                    && r.syntax().children().any(|c| c.kind() == ERROR);
                if !broken {
                    let args = [self.display(&ty)];
                    let hidden = self.where_clause(std::slice::from_ref(&ty));
                    self.error_where(messages::MISSING_RETURN_VALUE, at, &args, &hidden);
                }
                StmtKind::Return(None)
            }
            (_, None) => {
                self.error(messages::RETURN_OUTSIDE_METHOD, at, &[]);
                StmtKind::Return(None)
            }
        }
    }

    pub(crate) fn check_variable_modifiers(
        &mut self,
        mods: Option<&ast::Modifiers>,
        header: bool,
        name: Symbol,
        at: Span,
    ) {
        if mods.is_none_or(|m| m.syntax().green().children().next().is_none()) {
            return;
        }
        let standard = 0xfff | merapi_model::Flags::DEFAULT.0;
        let (written, sealed) = crate::enter::member_modifiers(mods);
        let flags = written.0 & standard & !merapi_model::Flags::FINAL.0;
        let flags = match header && !self.syms().ecj {
            true => flags & merapi_model::Flags::DEFAULT.0,
            false => flags,
        };
        let sealed = match self.syms().ecj {
            true => Default::default(),
            false => sealed,
        };
        if flags == 0 && !sealed.sealed && !sealed.non_sealed || self.speculative {
            return;
        }
        if self.syms().ecj {
            let end = at.range.start() + TextSize::of(name.as_str());
            let at = Span::new(at.file, TextRange::new(at.range.start(), end));
            let key = match mods.is_some_and(|m| in_method_scope(m.syntax())) {
                true => messages::ECJ_PARAMETER_MODIFIER,
                false => crate::ecj_messages::ILLEGAL_MODIFIER_FOR_VARIABLE,
            };
            self.error(key, at, &[name.to_string()]);
        } else {
            let shown = [
                (flags != 0).then(|| crate::enter::flag_set(flags)),
                sealed.sealed.then(|| "sealed".to_string()),
                sealed.non_sealed.then(|| "non-sealed".to_string()),
            ];
            let shown: Vec<String> = shown.into_iter().flatten().collect();
            self.error(messages::MOD_NOT_ALLOWED_HERE, at, &[shown.join(",")]);
        }
    }

    pub(crate) fn check_local_class_modifiers(&mut self, node: &SyntaxNode) {
        use merapi_model::Flags;
        let Some(decl) = ast::TypeDecl::cast(node.clone()) else {
            return;
        };
        let mods = crate::enter::decl_modifiers(&decl);
        let declared = crate::enter::modifier_flags(mods.as_ref()).0 & (0xfff | Flags::DEFAULT.0);
        let Some(name) = crate::enter::decl_name(&decl).filter(|_| declared != 0) else {
            return;
        };
        if self.syms().ecj {
            let legal = Flags::FINAL.0 | Flags::ABSTRACT.0 | Flags::STRICT.0;
            if node.kind() == CLASS_DECL && declared & !legal != 0 {
                let at = Span::new(self.cx.file, name.text_range());
                let shown = ast::token_name(&name).to_string();
                self.error(messages::ILLEGAL_MODIFIER_FOR_LOCAL_CLASS, at, &[shown]);
            }
            return;
        }
        let interface = match node.kind() {
            INTERFACE_DECL => Flags::INTERFACE.0,
            ANNOTATION_TYPE_DECL => return,
            _ => 0,
        };
        let target = crate::enter::ModTarget::LocalClass {
            enumeration: node.kind() == ENUM_DECL,
            record: node.kind() == RECORD_DECL,
        };
        let at = self.span_at(crate::enter::decl_keyword_pos(&decl), node);
        let found = crate::enter::check_flags(target, Flags(declared | interface), at);
        self.diags.extend(found);
    }

    pub(crate) fn check_annotation_types(
        &mut self,
        node: &SyntaxNode,
        kind: impl FnOnce(&Self) -> crate::annotate::DeclKind,
    ) -> Vec<crate::annotate::Compound> {
        if self.speculative || !crate::enter::has_annotated_modifiers(node) {
            return Vec::new();
        }
        let mods = node.children().find_map(ast::Modifiers::cast);
        let kind = kind(self);
        self.body_annotations(mods.as_ref(), None, kind, "")
    }

    fn foreach(&mut self, f: &ast::ForeachStmt, node: &SyntaxNode) -> StmtKind {
        self.scopes.push(Vec::new());
        let iterable = match f.iterable() {
            Some(e) => self.value(&e),
            None => Expr::error(start(node)),
        };
        let pos = start(node);
        let mut iterable_mode = false;
        let iterable = match self.syms().ecj {
            true => crate::resolve::array_bounded_site(iterable),
            false => iterable,
        };
        let component = match &iterable.ty {
            Type::Array(c) => Some((**c).clone()),
            Type::Error => None,
            other => {
                let types = self.types();
                let iterable_class = self.model().find("java/lang/Iterable");
                let captured = match types.mt {
                    Some(mt) => mt.capture(other),
                    None => other.clone(),
                };
                let base = types.upper_bound(&captured);
                let iterated_again = match other {
                    Type::TypeVar(v)
                        if !self.cx.sources.options.ecj.active
                            && types.type_var_bounds(*v).len() == 1 =>
                    {
                        !FOREACH_VARS.with(|vars| vars.borrow_mut().insert(*v))
                    }
                    _ => false,
                };
                match iterable_class.and_then(|c| types.as_super(&base, c).map(|it| (c, it))) {
                    Some((iterable_class, it)) => {
                        iterable_mode = true;
                        Some(match it.as_class().and_then(|c| c.args.first()) {
                            Some(a @ Type::Wildcard(w))
                                if !matches!(**w, merapi_model::Wildcard::Extends(_))
                                    && !iterated_again =>
                            {
                                wildcard_formal_upper(types, &base, iterable_class)
                                    .unwrap_or_else(|| types.upper_bound(a))
                            }
                            Some(a) => types.upper_bound(a),
                            None => self.syms().object_type(),
                        })
                    }
                    None => {
                        if let Some(e) = f.iterable() {
                            let at = self.span_of(e.syntax());
                            let shown = match self.syms().ecj {
                                true => self.display(other),
                                false => {
                                    let pos = start(e.syntax());
                                    let arg = crate::mref::CAPTURE_ARG;
                                    self.display(&self.mref_capture(pos, arg, other))
                                }
                            };
                            self.error(messages::FOREACH_NOT_APPLICABLE, at, &[shown]);
                        }
                        None
                    }
                }
            }
        };
        let decl = f.variable();
        let mut decl_annos = Vec::new();
        if let Some(d) = &decl {
            decl_annos = self.check_annotation_types(d.syntax(), |a| {
                let var = a.var_rules() >= 27 && d.ty().is_some_and(|t| a.is_var_local(&t));
                crate::annotate::DeclKind::Local { var }
            });
        }
        let declarator = decl.as_ref().and_then(|d| d.declarators().next());
        let name_tok = declarator
            .as_ref()
            .and_then(|d| crate::enter::green_name_tok(d.syntax()));
        let marked = name_tok
            .as_ref()
            .is_some_and(|t| self.find_local_marked(t.range.start()));
        let type_mark = self.diags.len();
        let declared = match decl.as_ref().and_then(|d| d.ty()) {
            Some(_) if marked => {
                let ty = component.as_ref().map_or(Type::Error, |t| self.upward(t));
                self.find_probe = Some(ty.clone());
                ty
            }
            Some(t) if self.is_var_local(&t) => {
                component.as_ref().map_or(Type::Error, |t| self.upward(t))
            }
            Some(t) => {
                let mut ty = self.resolve_type_node(&t);
                if !self.speculative {
                    let saved = self.suppress;
                    self.suppress |= crate::lint::variable_suppressions(
                        decl.as_ref().and_then(|d| d.modifiers()).as_ref(),
                    );
                    self.validate_type(&t, &ty, true);
                    self.suppress = saved;
                }
                for _ in 0..declarator.as_ref().map_or(0, |d| d.dims()) {
                    ty = Type::array(ty);
                }
                ty
            }
            None => Type::Error,
        };
        self.settle_lints(type_mark, declarator.as_ref().map(|d| d.syntax()));
        let mut declared = declared;
        if self.var_rules() < 27
            && let Some(t) = decl.as_ref().and_then(|d| d.ty())
            && self.is_var_local(&t)
        {
            let at = (self.cx.sources.options.javac >= 25).then(|| self.span_of(t.syntax()));
            if self.check_synthetic_type(&declared, at) {
                declared = Type::Error;
            }
        }
        if let Some(d) = &decl
            && let Some(t) = d.ty()
            && self.identity_on()
            && crate::identity::requires_identity(self.model(), &declared)
        {
            let saved = self.suppress;
            self.suppress |= crate::lint::variable_suppressions(d.modifiers().as_ref());
            match &t {
                ast::Type::ClassType(c) if is_var(c) => {
                    let at = self.identity_var_pos(t.syntax(), d.syntax());
                    self.identity_decl_at(&declared, at, saved, d.syntax())
                }
                _ => self.identity_decl_node(&declared, t.syntax(), saved, d.syntax()),
            }
            self.suppress = saved;
        }
        let is_final = decl
            .as_ref()
            .and_then(|d| d.modifiers())
            .is_some_and(|m| m.has(FINAL_KW));
        let array_ty = iterable.ty.clone();
        let iter_pos = f.iterable().map(|e| start(e.syntax())).unwrap_or(pos);
        let iterator_class = self.model().find("java/util/Iterator");
        let iter_temp = match (iterable_mode, iterator_class) {
            (true, Some(c)) => Some(self.synthetic_local("i$", Type::class(c), iter_pos)),
            _ => None,
        };
        let temps = if iterable_mode {
            [LocalId(0); 3]
        } else {
            [
                self.synthetic_local("arr$", array_ty, pos),
                self.synthetic_local("len$", Type::Primitive(PrimitiveType::Int), pos),
                self.synthetic_local("i$", Type::Primitive(PrimitiveType::Int), pos),
            ]
        };
        if let (Some(component), Some(tok)) = (&component, &name_tok) {
            let probe = Expr::new(ExprKind::Error, component.clone(), pos);
            let ecj_fallback = if self.cx.sources.options.ecj.active && {
                let mut base = declared.clone();
                for _ in 0..declarator.as_ref().map_or(0, |d| d.dims()) {
                    if let Type::Array(elem) = base {
                        base = (*elem).clone();
                    } else {
                        break;
                    }
                }
                matches!(base, Type::Error)
            } {
                decl.as_ref()
                    .and_then(|d| d.ty())
                    .and_then(|t| self.scope.ecj_error_type(&t))
                    .map(|(mut ty, mut shown, missing)| {
                        for _ in 0..declarator.as_ref().map_or(0, |d| d.dims()) {
                            ty = Type::array(ty);
                            shown.push_str("[]");
                        }
                        (ty, shown, missing)
                    })
            } else {
                None
            };
            let incompatible = match &ecj_fallback {
                Some((_, _, true)) => !matches!(component, Type::Error),
                Some((ty, _, false))
                    if crate::enter::mentions_unresolved_class(self.model(), &probe.ty)
                        || crate::enter::mentions_unresolved_class(self.model(), ty) =>
                {
                    self.types().is_subtype_unchecked(&probe.ty, ty)
                        == crate::generics::Conversion::No
                }
                Some((ty, _, false)) => !self.assignable(&probe, ty),
                None => !matches!(declared, Type::Error) && !self.assignable(&probe, &declared),
            };
            if incompatible {
                let at = match f.iterable() {
                    Some(e) => self.span_of(e.syntax()),
                    None => node_span(self.cx.file, tok.range.start(), node),
                };
                let key = if self.cx.sources.options.ecj.active {
                    messages::INCOMPATIBLE_TYPES_IN_FOREACH
                } else {
                    messages::INCOMPATIBLE_TYPES
                };
                let shown = ecj_fallback
                    .as_ref()
                    .map(|(_, shown, _)| shown.clone())
                    .unwrap_or_else(|| self.display(&declared));
                let (at, found) = match f.iterable().filter(|_| self.syms().ecj) {
                    Some(e) => (
                        Span::new(self.cx.file, crate::unused::trimmed_range(e.syntax())),
                        self.ecj_captured_type(component),
                    ),
                    None => (at, self.display(component)),
                };
                self.error(key, at, &[found, shown]);
            } else if self.cx.sources.options.ecj.active
                && ecj_fallback.is_none()
                && self.is_unchecked_conversion(component, &declared)
            {
                let at = match f.iterable() {
                    Some(e) => self.span_of(e.syntax()),
                    None => node_span(self.cx.file, tok.range.start(), node),
                };
                let suppressed = decl.as_ref().and_then(|d| d.modifiers()).is_some_and(|m| {
                    crate::lint::variable_suppressions(Some(&m))
                        & const { crate::lint::category_bit("unchecked") }
                        != 0
                });
                if !suppressed {
                    self.diags.push(
                        Diagnostic::warning(messages::UNSAFE_ELEMENT_TYPE_CONVERSION)
                            .arg(self.display(component))
                            .arg(self.display(&declared))
                            .at(at),
                    );
                }
            } else if self.cx.sources.options.ecj.boxing
                && !iterable_mode
                && ecj_fallback.is_none()
                && component.is_primitive() != declared.is_primitive()
                && let Some(e) = f.iterable()
            {
                let key = match component.is_primitive() {
                    true => crate::ecj_messages::BOXING_CONVERSION,
                    false => crate::ecj_messages::UNBOXING_CONVERSION,
                };
                let range = crate::unused::trimmed_range(e.syntax());
                let d = Diagnostic::warning(key)
                    .arg(self.ecj_short_type(component))
                    .arg(self.ecj_short_type(&declared))
                    .at(Span::new(self.cx.file, range));
                self.diags.push(d);
            }
        }
        let var = match &name_tok {
            Some(tok) => {
                let name = Symbol::intern(tok.as_str());
                let at = node_span(self.cx.file, tok.range.start(), node);
                let mods = decl.as_ref().and_then(|d| d.modifiers());
                self.deprecated_no_effect(mods.as_ref(), at);
                self.check_variable_modifiers(mods.as_ref(), true, name, at);
                let id = self.declare_local(
                    name,
                    declared.clone(),
                    tok.range.start(),
                    Some(at),
                    LocalInfo {
                        is_final,
                        constant: None,
                        has_init: false,
                        kind: VarKind::Local,
                    },
                );
                let written = decl.as_ref().and_then(|d| d.ty());
                if written.is_some_and(|t| self.is_var_local(&t)) {
                    self.inferred_locals.push(id);
                }
                if let Some(d) = &decl
                    && let Some(t) = d.ty()
                    && !matches!(&t, ast::Type::ClassType(c) if self.is_var_type(c))
                {
                    let dims = declarator.as_ref().map_or(0, |dd| dd.dims());
                    if self.declared_type_annotations(&t) {
                        self.lint_type_annotations(t.syntax());
                    }
                    let (mut annos, preceding_len) = self.collect_type_annos_parts(
                        d.syntax(),
                        &t,
                        &declared,
                        vec![(0u8, 0u8); dims],
                    );
                    if let Some(dd) = &declarator {
                        let mark = self.diags.len();
                        let dims_annos = self.dims_annotations(dd.syntax(), 0);
                        annos.splice(preceding_len..preceding_len, dims_annos);
                        self.defer_type_annotation_diags(mark);
                    }
                    self.locals[id.index()].annos = annos;
                }
                id
            }
            None => self.synthetic_local("v$", declared, pos),
        };
        self.locals[var.index()].decl_annos = decl_annos;
        let target = self.loop_target();
        let body = Box::new(self.sub_stmt(f.body(), node));
        self.targets.pop();
        self.scopes.pop();
        if let (Some(temp), Some(iter_class), Some(elem)) = (iter_temp, iterator_class, component) {
            return self.lower_iterable_foreach(
                target, var, iterable, temp, iter_class, elem, body, iter_pos,
            );
        }
        StmtKind::ForEachArray {
            target,
            var,
            array: iterable,
            temps,
            cast: false,
            body,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn lower_iterable_foreach(
        &mut self,
        target: TargetId,
        var: LocalId,
        iterable: Expr,
        temp: LocalId,
        iter_class: ClassId,
        elem: Type,
        body: Box<Stmt>,
        pos: TextSize,
    ) -> StmtKind {
        let iterable_class = self.model().find("java/lang/Iterable");
        let mut iterable = iterable;
        let mut erased = self.types().erasure(&iterable.ty);
        if let Some(it) = iterable_class
            && erased
                .class_id()
                .is_none_or(|c| !self.types().is_subclass(c, it))
        {
            erased = Type::class(it);
            let ipos = iterable.pos;
            iterable = Expr::new(
                ExprKind::CheckCast(Box::new(iterable)),
                erased.clone(),
                ipos,
            );
        }
        let Some(site) = erased.class_id() else {
            return StmtKind::Empty;
        };
        let call = |this: &mut Self, recv: Expr, site: ClassId, name: &str, ret: Type| -> Expr {
            let (cands, _) = this.method_candidates(&Type::class(site), site, name, None);
            let Some(cand) = cands.into_iter().find(|c| c.params.is_empty()) else {
                return Expr::error(pos);
            };
            let (kind, member) = this.invoke_kind(&cand, site, false);
            Expr::new(
                ExprKind::Invoke {
                    kind,
                    receiver: Some(Box::new(recv)),
                    method: member,
                    args: Vec::new(),
                    thrown: cand.thrown.clone(),
                    param_types: Box::new([]),
                },
                ret,
                pos,
            )
        };
        let iter_ty = Type::class(iter_class);
        let init = call(self, iterable, site, "iterator", iter_ty.clone());
        let local = |id: LocalId, ty: &Type| Expr::new(ExprKind::Local(id), ty.clone(), pos);
        let cond = call(
            self,
            local(temp, &iter_ty),
            iter_class,
            "hasNext",
            Type::Primitive(PrimitiveType::Boolean),
        );
        let next = call(self, local(temp, &iter_ty), iter_class, "next", elem);
        let var_ty = self.locals[var.index()].ty.clone();
        let value = if var_ty.is_primitive() || self.assignable(&next, &var_ty) {
            self.coerce(next, &var_ty)
        } else {
            Expr::new(ExprKind::CheckCast(Box::new(next)), var_ty, pos)
        };
        let end = match &body.kind {
            StmtKind::Block(b) => b.end,
            _ if self.syms().ecj => body.pos,
            StmtKind::Synchronized { body, .. } => body.end,
            StmtKind::Try(t) => {
                t.finalizer
                    .as_ref()
                    .or(t.catches.last().map(|c| &c.body))
                    .unwrap_or(&t.body)
                    .end
            }
            StmtKind::Switch(s) => s.end,
            _ => body.pos,
        };
        StmtKind::For {
            target,
            init: vec![Stmt {
                kind: StmtKind::Local {
                    local: temp,
                    init: Some(init),
                },
                pos,
            }],
            cond: Some(cond),
            update: Vec::new(),
            body: Box::new(Stmt {
                kind: StmtKind::Block(Block {
                    stmts: vec![
                        Stmt {
                            kind: StmtKind::Local {
                                local: var,
                                init: Some(value),
                            },
                            pos,
                        },
                        *body,
                    ],
                    end,
                }),
                pos,
            }),
        }
    }

    pub fn local_var_decl(&mut self, decl: &ast::LocalVarDecl, out: &mut Vec<Stmt>) {
        let saved = self.suppress;
        self.suppress |= crate::lint::variable_suppressions(decl.modifiers().as_ref());
        self.local_var_decl_inner(decl, out, saved);
        self.suppress = saved;
    }

    fn local_var_decl_inner(
        &mut self,
        decl: &ast::LocalVarDecl,
        out: &mut Vec<Stmt>,
        outer: crate::lint::LintSet,
    ) {
        let is_final = decl.modifiers().is_some_and(|m| m.has(FINAL_KW));
        let ty_node = decl.ty();
        let is_var_decl = ty_node.as_ref().is_some_and(|t| self.is_var_local(t));
        let mut decl_annos = Vec::new();
        let type_mark = self.diags.len();
        if !self.speculative {
            let name_tok = decl
                .declarators()
                .next()
                .and_then(|d| crate::enter::green_name_tok(d.syntax()));
            let name = name_tok.as_ref().map_or("", |t| t.as_str());
            let kind = crate::annotate::DeclKind::Local { var: is_var_decl };
            let ty = if is_var_decl { None } else { ty_node.as_ref() };
            let untyped = is_var_decl && !self.syms().ecj;
            if untyped {
                let at = node_span(
                    self.cx.file,
                    name_tok
                        .as_ref()
                        .map_or_else(|| start(decl.syntax()), |t| t.range.start()),
                    decl.syntax(),
                );
                self.untyped_vars.push((Symbol::intern(name), at));
            }
            decl_annos = self.body_annotations(decl.modifiers().as_ref(), ty, kind, name);
            if untyped {
                self.untyped_vars.pop();
            }
        }
        self.suppress |= crate::annotate::compound_suppressions(self.model(), &decl_annos);
        let diag_mark = self.diags.len();
        let base = match (&ty_node, is_var_decl) {
            (Some(_), true) => None,
            (Some(t), false) => {
                let ty = self.resolve_type_node(t);
                let saved = self.suppress;
                self.suppress |= crate::lint::variable_suppressions(decl.modifiers().as_ref());
                self.validate_type(t, &ty, true);
                self.suppress = saved;
                Some(ty)
            }
            (None, _) => Some(Type::Error),
        };
        let (validated, queue, mut annotated) = if self.defers_lints() {
            let javac = self.cx.sources.options.javac;
            let queue = crate::deferred::split_deferred(&mut self.diags, diag_mark, javac);
            let annotated = crate::deferred::split_deferred(&mut self.diags, type_mark, javac);
            let warnings: Vec<Diagnostic> = self.diags[type_mark..]
                .iter()
                .filter(|d| d.severity == merapi_diag::Severity::Warning)
                .cloned()
                .collect();
            (warnings, queue, annotated)
        } else {
            Default::default()
        };
        if self.cx.sources.options.ecj.active && decl.declarators().all(|d| d.name().is_none()) {
            self.diags.truncate(diag_mark);
        }
        let shared_dims = (decl.declarators().count() > 1)
            .then(|| decl.declarators().last().map_or(0, |d| d.dims()));
        let mut merge_group = 0;
        let mods = decl.modifiers();
        for (nth, d) in decl.declarators().enumerate() {
            let Some(name_tok) = crate::enter::green_name_tok(d.syntax()) else {
                continue;
            };
            let name = Symbol::intern(name_tok.as_str());
            let name_pos = name_tok.range.start();
            let at = node_span(self.cx.file, name_pos, d.syntax());
            if mods.is_some() {
                let header = nth == 0 && decl.syntax().parent().is_some_and(|p| p.kind() != BLOCK);
                self.check_variable_modifiers(mods.as_ref(), header, name, at);
            }
            let init_node = d.initializer();
            let defers = self.defers_lints();
            if !defers {
                self.deprecated_no_effect(mods.as_ref(), at);
            } else if nth > 0 {
                self.diags.extend(validated.iter().cloned());
            }
            let marked = self.find_local_marked(name_pos);
            if let Some(base) = base.as_ref().filter(|_| !marked) {
                let mut ty = base.clone();
                for _ in 0..d.dims() {
                    ty = Type::array(ty);
                }
                let local = self.declare_local(
                    name,
                    ty.clone(),
                    name_pos,
                    Some(at),
                    LocalInfo {
                        is_final,
                        constant: None,
                        has_init: init_node.is_some(),
                        kind: VarKind::Local,
                    },
                );
                if shared_dims.is_some() && merge_group == 0 {
                    merge_group = local.index() as u32 + 1;
                }
                let mut annos = Vec::new();
                if let Some(t) = &ty_node {
                    let (collected, preceding_len) = self.collect_type_annos_parts(
                        decl.syntax(),
                        t,
                        &ty,
                        vec![(0u8, 0u8); d.dims()],
                    );
                    annos = collected;
                    if let Some(last) = shared_dims {
                        for anno in annos.iter_mut().skip(preceding_len) {
                            anno.2 = merge_group;
                            crate::annotate::rebase_dims(&mut anno.1, d.dims(), last);
                        }
                    }
                    let mark = self.diags.len();
                    let dims_annos = self.dims_annotations(d.syntax(), 0);
                    annos.splice(preceding_len..preceding_len, dims_annos);
                    self.defer_type_annotation_diags(mark);
                }
                self.locals[local.index()].annos = annos;
                self.locals[local.index()].decl_annos = decl_annos.clone();
                let lints =
                    self.local_lints(&d, &queue, &mut annotated, is_final, mods.as_ref(), at);
                let init = init_node.as_ref().map(|e| self.initializer(e, &ty));
                self.finish_local_lints(lints, mods.as_ref(), at);
                if is_final && (ty.is_primitive() || self.syms().is_string(&ty)) {
                    let constant = init.as_ref().and_then(|e| e.constant.clone());
                    self.locals[local.index()].constant = constant.is_some();
                    self.info[local.index()].constant = constant;
                }
                if let Some(t) = &ty_node
                    && crate::identity::candidate(&ty)
                {
                    self.identity_decl_declarator(
                        &ty,
                        t.syntax(),
                        Some(d.syntax()),
                        outer,
                        decl.syntax(),
                    );
                }
                out.push(Stmt {
                    kind: StmtKind::Local { local, init },
                    pos: name_pos,
                });
                continue;
            }
            let lints = self.local_lints(&d, &queue, &mut annotated, is_final, mods.as_ref(), at);
            let (ty, init) = match &base {
                Some(_) if !marked => (Type::Error, None),
                _ => match &init_node {
                    Some(e) => {
                        if let ast::Expr::ArrayInitializer(_) = e {
                            let key = match self.syms().ecj {
                                true => messages::CANT_INFER_NO_INIT,
                                false => messages::CANT_INFER_ARRAY_INITIALIZER,
                            };
                            self.error(key, at, &[name.to_string()]);
                            (Type::Error, None)
                        } else {
                            let from = self.diags.len();
                            self.untyped_vars.push((name, at));
                            let v = self.value(e);
                            self.untyped_vars.pop();
                            if v.is_error() && !self.syms().ecj {
                                self.untargeted_variable(from, at, name);
                            }
                            match &v.ty {
                                Type::Null => {
                                    let at = match self.syms().ecj {
                                        true => Span::new(at.file, name_tok.range),
                                        false => at,
                                    };
                                    self.error(messages::CANT_INFER_NULL, at, &[name.to_string()]);
                                    (Type::Error, Some(v))
                                }
                                ty => (self.inferred_local_type(&v, ty), Some(v)),
                            }
                        }
                    }
                    None => {
                        self.error(messages::CANT_INFER_NO_INIT, at, &[name.to_string()]);
                        (Type::Error, None)
                    }
                },
            };
            self.finish_local_lints(lints, mods.as_ref(), at);
            if marked {
                self.find_probe = Some(ty.clone());
            }
            let constant = if is_final && (ty.is_primitive() || self.syms().is_string(&ty)) {
                init.as_ref().and_then(|e| e.constant.clone())
            } else {
                None
            };
            if let Some(t) = &ty_node {
                let at = self.identity_var_pos(t.syntax(), decl.syntax());
                self.identity_decl_at(&ty, at, outer, decl.syntax());
            }
            let from_call = init.as_ref().is_some_and(called);
            let local = self.declare_local(
                name,
                ty,
                name_pos,
                Some(at),
                LocalInfo {
                    is_final,
                    constant,
                    has_init: init.is_some(),
                    kind: VarKind::Local,
                },
            );
            self.locals[local.index()].decl_annos = decl_annos.clone();
            if from_call {
                self.inferred_locals.push(local);
            }
            out.push(Stmt {
                kind: StmtKind::Local { local, init },
                pos: name_pos,
            });
        }
    }

    pub fn initializer(&mut self, e: &ast::Expr, ty: &Type) -> Expr {
        if let ast::Expr::ArrayInitializer(init) = e {
            return self.array_literal(init, ty);
        }
        self.expr_to(e, ty)
    }

    pub fn assignable(&self, e: &Expr, target: &Type) -> bool {
        self.conversion_error(e, target).is_none()
    }

    pub fn conversion_error(&self, e: &Expr, target: &Type) -> Option<MessageKey> {
        let types = self.types();
        let syms = self.syms();
        if crate::enter::mentions_unresolved_class(self.model(), &e.ty)
            || crate::enter::mentions_unresolved_class(self.model(), target)
        {
            let s = crate::enter::unresolved_to_error(self.model(), &e.ty);
            let t = crate::enter::unresolved_to_error(self.model(), target);
            return if types.is_subtype_unchecked(&s, &t) == crate::generics::Conversion::No {
                Some(messages::INCOMPATIBLE_TYPES)
            } else {
                None
            };
        }
        match (&e.ty, target) {
            (Type::Error, _) | (_, Type::Error) => None,
            (Type::Primitive(a), Type::Primitive(b)) => {
                if prim_widens(*a, *b) {
                    return None;
                }
                if matches!(
                    a,
                    PrimitiveType::Byte
                        | PrimitiveType::Short
                        | PrimitiveType::Char
                        | PrimitiveType::Int
                ) && matches!(
                    b,
                    PrimitiveType::Byte | PrimitiveType::Short | PrimitiveType::Char
                ) && let Some(Const::Int(v)) = &e.constant
                    && fits(*b, *v)
                {
                    return None;
                }
                if *a != PrimitiveType::Boolean && *b != PrimitiveType::Boolean {
                    Some(messages::POSSIBLE_LOSS)
                } else {
                    Some(messages::INCOMPATIBLE_TYPES)
                }
            }
            (Type::Primitive(a), t) => {
                if types.is_subtype(&syms.boxed(*a), t) {
                    return None;
                }
                if let Some(b) = syms.unboxed(t)
                    && matches!(
                        b,
                        PrimitiveType::Byte | PrimitiveType::Short | PrimitiveType::Char
                    )
                    && matches!(
                        a,
                        PrimitiveType::Byte
                            | PrimitiveType::Short
                            | PrimitiveType::Char
                            | PrimitiveType::Int
                    )
                    && let Some(Const::Int(v)) = &e.constant
                    && fits(b, *v)
                {
                    return None;
                }
                Some(messages::INCOMPATIBLE_TYPES)
            }
            (s, Type::Primitive(b)) => match self.unboxed(s) {
                Some(a) if prim_widens(a, *b) => None,
                _ => Some(messages::INCOMPATIBLE_TYPES),
            },
            (Type::Void, _) => Some(messages::INCOMPATIBLE_TYPES),
            (s, t) => {
                if types.is_subtype_unchecked(s, t) != crate::generics::Conversion::No {
                    None
                } else {
                    Some(messages::INCOMPATIBLE_TYPES)
                }
            }
        }
    }

    pub fn is_unchecked_conversion(&self, s: &Type, t: &Type) -> bool {
        s.is_reference()
            && t.is_reference()
            && !crate::enter::mentions_unresolved_class(self.model(), s)
            && !crate::enter::mentions_unresolved_class(self.model(), t)
            && self.types().is_subtype_unchecked(s, t) == crate::generics::Conversion::Unchecked
    }

    pub(crate) fn warn_serializable_access(
        &mut self,
        owner: ClassId,
        name: &str,
        public: bool,
        at: Span,
        lambda: bool,
    ) {
        if self.speculative || self.cx.sources.options.ecj.active {
            return;
        }
        if !self.cx.sources.options.warn_on_access {
            return;
        }
        if !lambda && !self.serializable_ctx {
            return;
        }
        let types = self.types();
        if types.is_subtype(&Type::class(owner), &Type::class(self.syms().serializable)) {
            return;
        }
        if !self.effectively_non_public(public, owner) {
            return;
        }
        let model = self.model();
        let package = model.package_name(model.class_package(owner));
        let package = package.as_str();
        let key = if lambda {
            if !(package.starts_with("java.")
                || package.starts_with("javax.")
                || package.starts_with("sun.")
                || package.contains(".internal."))
            {
                return;
            }
            crate::lint_messages::ACCESS_TO_MEMBER_FROM_SERIALIZABLE_LAMBDA
        } else {
            crate::lint_messages::ACCESS_TO_MEMBER_FROM_SERIALIZABLE_ELEMENT
        };
        if self.suppress & const { crate::lint::category_bit("serial") } != 0 {
            return;
        }
        let mut d = Diagnostic::warning(key).lint("serial").at(at);
        d.args = vec![name.to_string()];
        self.diags.push(d);
    }

    fn effectively_non_public(&self, public: bool, owner: ClassId) -> bool {
        let model = self.model();
        if !public {
            return true;
        }
        let mut cur = owner;
        for _ in 0..64 {
            let Ok(info) = model.complete(cur) else {
                return true;
            };
            if !info.flags.contains(merapi_model::Flags::PUBLIC) {
                return true;
            }
            match info.nesting {
                merapi_model::Nesting::Member { outer } => cur = outer,
                _ => return false,
            }
        }
        false
    }

    fn has_varargs_type(&self, e: &Expr, param: crate::ir::LocalId) -> bool {
        if e.ty != self.locals[param.index()].ty {
            return false;
        }
        let (method, args) = match &e.kind {
            ExprKind::Local(l) => return *l == param,
            ExprKind::CheckCast(inner) => match &inner.kind {
                ExprKind::Invoke { method, args, .. } => (method, args),
                _ => return false,
            },
            ExprKind::Invoke { method, args, .. } => (method, args),
            _ => return false,
        };
        let model = self.model();
        let named = model.methods_named(method.owner, method.name.as_str());
        let mut methods = named.into_iter().flatten().filter_map(|m| model.method(m));
        let Some(m) = methods.find(|m| m.descriptor == method.descriptor) else {
            return false;
        };
        let Type::TypeVar(var) = &m.ret else {
            return false;
        };
        m.type_params.contains(var)
            && m.params
                .iter()
                .zip(args)
                .any(|(p, a)| *p == m.ret && self.has_varargs_type(a, param))
    }

    pub fn warn_unsafe_varargs_use(&mut self, e: &Expr, target: &Type) {
        if let Some(p) = self.unsafe_varargs.filter(|_| !self.syms().ecj)
            && matches!(target, Type::Class(_) | Type::Array(_))
            && self.has_varargs_type(e, p)
        {
            let name = self.locals[p.index()].name.to_string();
            let at = merapi_span::Span::new(self.cx.file, merapi_span::TextRange::empty(e.pos));
            self.warn(
                "varargs",
                crate::lint_messages::VARARGS_UNSAFE_USE_VARARGS_PARAM,
                at,
                &[name],
            );
        }
    }

    pub fn inaccessible_varargs(
        &mut self,
        cand: &crate::resolve::Cand,
        phase: u8,
        list: Option<&ast::ArgList>,
        fallback: TextSize,
        created: Option<&Type>,
        args: &[Expr],
    ) -> bool {
        let diamond = self.cx.sources.options.ecj.active
            && created.is_some()
            && list
                .and_then(|l| l.syntax().parent())
                .and_then(ast::NewExpr::cast)
                .and_then(|n| n.ty())
                .is_some_and(|t| {
                    t.syntax()
                        .descendants()
                        .filter_map(ast::TypeArguments::cast)
                        .last()
                        .is_some_and(|a| a.is_diamond())
                });
        if (phase < 3 && !diamond) || !cand.flags.contains(Flags::VARARGS) {
            return false;
        }
        let Some(Type::Array(elem)) = cand.params.last() else {
            return false;
        };
        let erased = self.types().erasure(elem);
        if self.site_type_accessible(&erased) {
            return false;
        }
        let new_class = list
            .and_then(|l| l.syntax().parent())
            .and_then(ast::NewExpr::cast)
            .and_then(|n| n.ty());
        if !self.syms().ecj
            && created.is_some()
            && let Some(ct) = new_class.as_ref()
            && ct.type_arguments().is_some_and(|a| a.is_diamond())
        {
            let class = created.and_then(Type::class_id);
            let shown = match class {
                Some(c) => format!("{}<>", self.types().class_symbol(c)),
                None => format!("{}<>", self.types().display(created.unwrap())),
            };
            let msg = format!(
                "cannot infer type arguments for {shown}\n  reason: formal varargs element type {} is not accessible from class {}",
                self.types().display(&erased),
                self.types().class_symbol(self.cx.class)
            );
            let at = self.diamond_span(ct);
            self.error(messages::PROB_FOUND_REQ, at, &[msg]);
            return true;
        }
        let pos = list
            .and_then(|l| token_start_of(l.syntax(), |k| k == merapi_syntax::SyntaxKind::L_PAREN))
            .unwrap_or(fallback);
        let at = Span::new(self.cx.file, merapi_span::TextRange::empty(pos));
        let generic = cand
            .method
            .and_then(|m| self.model().method(m))
            .is_some_and(|i| !i.type_params.is_empty());
        if !self.syms().ecj && !generic && !self.speculative {
            let owner_ty = self.types().this_type(cand.owner);
            let owner_shown = self.display(&owner_ty);
            let owner_kind = self.types().symbol_kind_name(cand.owner).to_string();
            let params = self.member_params(cand);
            let required = if params.is_empty() {
                "no arguments".to_string()
            } else {
                self.types().display_list(&params)
            };
            let found = if args.is_empty() {
                "no arguments".to_string()
            } else {
                args.iter()
                    .map(|a| self.display(&a.ty))
                    .collect::<Vec<_>>()
                    .join(",")
            };
            let reason = format!(
                "formal varargs element type {} is not accessible from class {}",
                self.types().display(&erased),
                self.types().class_symbol(self.cx.class)
            );
            let ctor = cand.name.as_str() == "<init>";
            let at = if ctor {
                Span::new(self.cx.file, merapi_span::TextRange::empty(fallback))
            } else {
                at
            };
            let shown = if ctor {
                self.types().simple_name(cand.owner)
            } else {
                cand.name.to_string()
            };
            self.error(
                if ctor {
                    messages::CANT_APPLY_CTOR
                } else {
                    messages::CANT_APPLY_METHOD
                },
                at,
                &[
                    shown,
                    String::new(),
                    owner_kind,
                    owner_shown,
                    required,
                    found,
                    reason,
                ],
            );
            return true;
        }
        if diamond && let Some(site) = list.and_then(|l| l.syntax().parent()) {
            let mut leaf = erased.clone();
            while let Type::Array(e) = leaf {
                leaf = (*e).clone();
            }
            let shown = leaf.class_id().map_or_else(
                || self.display(&leaf),
                |c| self.model().class_name(c).as_str().replace(['/', '$'], "."),
            );
            let at = Span::new(self.cx.file, crate::unused::trimmed_range(&site));
            self.error(messages::ECJ_TYPE_NOT_VISIBLE, at, &[shown]);
            return true;
        }
        if self.cx.sources.options.ecj.active
            && let Some(site) = list.and_then(|l| l.syntax().parent())
        {
            let ctor = cand.name.as_str() == "<init>";
            let range = match ast::MethodCall::cast(site.clone()).and_then(|m| m.name()) {
                Some(name) if !ctor => name.text_range(),
                Some(_) => site
                    .parent()
                    .filter(|p| p.kind() == merapi_syntax::SyntaxKind::EXPR_STMT)
                    .map_or_else(
                        || crate::unused::trimmed_range(&site),
                        |p| crate::unused::trimmed_range(&p),
                    ),
                None => crate::unused::trimmed_range(&site),
            };
            let params = if ctor {
                cand.params.to_vec()
            } else {
                self.method_desc(cand).1
            };
            let mut shown: Vec<String> = params.iter().map(|p| self.ecj_short_type(p)).collect();
            if let Some(last) = shown.last_mut()
                && let Some(base) = last.strip_suffix("[]")
            {
                *last = format!("{base}...");
            }
            let mut leaf = params.last().cloned().unwrap_or(Type::Error);
            while let Type::Array(e) = leaf {
                leaf = (*e).clone();
            }
            let name = if ctor {
                self.types().simple_name(cand.owner)
            } else {
                cand.name.to_string()
            };
            let args = [
                name,
                shown.join(", "),
                match created {
                    Some(t) if ctor => self.ecj_short_type(t),
                    _ if ctor => self.ecj_short_type(&Type::class(cand.owner)),
                    _ => crate::unused::Short(self.model()).short_class(cand.owner),
                },
                self.ecj_short_type(&leaf),
            ];
            let key = if ctor {
                messages::ECJ_VARARGS_ELEMENT_NOT_VISIBLE_CTOR
            } else {
                messages::ECJ_VARARGS_ELEMENT_NOT_VISIBLE
            };
            self.error(key, Span::new(self.cx.file, range), &args);
            return true;
        }
        let shown = [
            self.types().display(&erased),
            self.types().class_symbol(self.cx.class),
        ];
        self.error(messages::INACCESSIBLE_VARARGS_TYPE, at, &shown);
        true
    }

    pub fn warn_inexact_varargs(
        &mut self,
        cand: &crate::resolve::Cand,
        phase: u8,
        args: &[Expr],
        list: Option<&ast::ArgList>,
    ) {
        if phase >= 3
            || self.speculative
            || !cand.flags.contains(Flags::VARARGS)
            || cand.flags.contains(Flags::SIGNATURE_POLYMORPHIC)
        {
            return;
        }
        let (Some(last), Some(var_param @ Type::Array(elem))) = (args.last(), cand.params.last())
        else {
            return;
        };
        if args.len() != cand.params.len() || last.is_error() {
            return;
        }
        if self.syms().ecj {
            self.ecj_varargs_need_cast(cand, args, list);
            return;
        }
        let types = self.types();
        if matches!(
            types.is_subtype_unchecked(&last.ty, elem),
            crate::generics::Conversion::No
        ) || types.erasure(var_param) == types.erasure(&last.ty)
        {
            return;
        }
        let shown = [types.display(elem), types.display(var_param)];
        let pos = list
            .and_then(|l| l.args().last())
            .map_or(last.pos, |a| self.pref_of(a.syntax()));
        let at = Span::new(self.cx.file, merapi_span::TextRange::empty(pos));
        self.diags.push(
            Diagnostic::warning(crate::lint_messages::INEXACT_NON_VARARGS_CALL)
                .arg(shown[0].clone())
                .arg(shown[1].clone())
                .at(at),
        );
    }

    pub fn warn_unsafe_varargs_args(
        &mut self,
        cand: &crate::resolve::Cand,
        phase: u8,
        args: &[Expr],
    ) {
        if self.unsafe_varargs.is_none() || args.is_empty() {
            return;
        }
        let (_, declared) = self.declared_signature(cand);
        let model = self.model();
        let method_var = |t: &Type| match t {
            Type::TypeVar(v) => model
                .type_var_info(*v)
                .is_some_and(|i| matches!(i.owner, merapi_model::TypeVarOwner::Method(_))),
            _ => false,
        };
        let last = declared.len().saturating_sub(1);
        let varargs = cand.flags.contains(Flags::VARARGS);
        for (i, a) in args.iter().enumerate() {
            let (decl, inst) = if varargs && i >= last {
                if phase < 3 {
                    if !self.syms().ecj
                        && let (Some(d), Some(t)) = (declared.last(), cand.params.last())
                        && d != t
                    {
                        self.warn_unsafe_varargs_use(a, t);
                    }
                    continue;
                }
                match (declared.last(), cand.params.last()) {
                    (Some(Type::Array(d)), Some(Type::Array(t))) => ((**d).clone(), (**t).clone()),
                    _ => continue,
                }
            } else {
                match (declared.get(i), cand.params.get(i)) {
                    (Some(d), Some(t)) => (d.clone(), t.clone()),
                    _ => continue,
                }
            };
            if method_var(&decl) {
                continue;
            }
            self.warn_unsafe_varargs_use(a, &inst);
        }
    }

    pub(crate) fn ecj_found_display(&self, ty: &Type, node: &SyntaxNode) -> String {
        if !self.cx.sources.options.ecj.active {
            return self.display(ty);
        }
        let capturing = match ast::Expr::cast(node.clone()) {
            Some(e) => matches!(
                crate::lambda::strip_parens(&e),
                ast::Expr::NameExpr(_)
                    | ast::Expr::FieldAccess(_)
                    | ast::Expr::MethodCall(_)
                    | ast::Expr::CastExpr(_)
                    | ast::Expr::ConditionalExpr(_)
                    | ast::Expr::ArrayAccess(_)
            ),
            None => false,
        };
        let captured = if capturing {
            self.ecj_direct_capture(ty)
        } else {
            ty.clone()
        };
        if mentions_captured(&captured) {
            self.ecj_captured_type(&captured)
        } else {
            self.display(ty)
        }
    }

    #[inline(always)]
    pub(crate) fn incomplete(&self, t: &Type) -> bool {
        matches!(t, Type::Class(c) if !crate::enter::hierarchy_complete(self.model(), c.class))
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn conversion_misses(
        &mut self,
        from: &Type,
        to: &Type,
        pos: TextSize,
        node: &SyntaxNode,
    ) -> bool {
        self.ecj_walk_cast(from, to, node);
        let walked = self.walks_missing(from, to).or_else(|| {
            self.walks_missing(to, from)
                .filter(|_| !self.types().is_subtype(from, to))
        });
        let Some(class) = walked else {
            return false;
        };
        let at = self.span_at(pos, node);
        self.push_missing(class, at, self.diags.len());
        true
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn permitted_misses(
        &mut self,
        from: &Type,
        to: &Type,
        pos: TextSize,
        node: &SyntaxNode,
    ) -> bool {
        let types = self.types().mt.filter(|_| !self.syms().ecj);
        let missing = types.and_then(|types| types.missing_permitted(from, to));
        let missing = missing.filter(|&class| !self.cx.sources.is_unresolved_name(class));
        if let Some(class) = missing {
            self.push_missing(class, self.span_at(pos, node), self.diags.len());
        }
        missing.is_some()
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn operand_misses(&mut self, operands: &[&Type], pos: TextSize) -> bool {
        let mut walked = operands.iter();
        let Some(class) = walked.find_map(|t| self.walks_missing(t, &Type::Null)) else {
            return false;
        };
        let at = Span::new(self.cx.file, TextRange::empty(pos));
        self.push_missing(class, at, self.diags.len());
        true
    }

    pub(crate) fn walks_missing(&self, from: &Type, to: &Type) -> Option<ClassId> {
        let Type::Class(from) = from else {
            return None;
        };
        if crate::enter::hierarchy_complete(self.model(), from.class) {
            return None;
        }
        self.walks_missing_slow(from.class, to)
    }

    #[cold]
    #[inline(never)]
    fn walks_missing_slow(&self, from: ClassId, to: &Type) -> Option<ClassId> {
        let sources = self.cx.sources;
        let model = self.model();
        if sources.options.ecj.active
            || self.speculative
            || self.constant_only
            || crate::find::active()
            || sources.hierarchy_missing(model, from).is_empty()
        {
            return None;
        }
        let to = match to {
            Type::Class(c) if c.class == self.syms().object => return None,
            Type::Class(c) => Some(c.class),
            Type::Array(_) | Type::Primitive(_) | Type::Null => None,
            _ => return None,
        };
        crate::enter::javac_subtype_missing(model, from, to)
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn push_missing(&mut self, class: ClassId, at: Span, mark: usize) {
        let mut d = crate::enter::missing_class_file(self.model(), class, at);
        d.fallback = self.diags.split_off(mark.min(self.diags.len()));
        for f in &mut d.fallback {
            f.region = true;
        }
        self.diags.push(d);
    }

    #[inline(never)]
    pub(crate) fn missing_argument(
        &self,
        cands: &[crate::resolve::Cand],
        args: &[Expr],
    ) -> Option<ClassId> {
        let walked = |t: &Type| match t {
            Type::Class(c) => !crate::enter::hierarchy_complete(self.model(), c.class),
            _ => false,
        };
        let null = |a: &Expr| matches!(a.ty, Type::Null);
        if !args.iter().any(|a| walked(&a.ty))
            && !(cands.len() > 1
                && args.iter().any(null)
                && cands.iter().any(|c| c.params.iter().any(walked)))
        {
            return None;
        }
        self.missing_argument_slow(cands, args)
    }

    #[cold]
    fn missing_argument_slow(
        &self,
        cands: &[crate::resolve::Cand],
        args: &[Expr],
    ) -> Option<ClassId> {
        for phase in 1..=3u8 {
            let mut applicable = Vec::new();
            for c in cands {
                if phase < 3 && c.params.len() != args.len()
                    || phase == 3 && (!c.varargs || args.len() + 1 < c.params.len())
                {
                    continue;
                }
                let mut fits = true;
                for (i, a) in args.iter().enumerate() {
                    let param = match phase {
                        3 => c.vararg_param_ref(i),
                        _ => c.params.get(i),
                    };
                    let Some(param) = param else {
                        continue;
                    };
                    if let Some(class) = self.walks_missing(&a.ty, param) {
                        return Some(class);
                    }
                    if !self.compatible(a, param, phase > 1) {
                        fits = false;
                        break;
                    }
                }
                if fits {
                    applicable.push(c);
                }
            }
            if !applicable.is_empty() {
                return self.missing_most_specific(&applicable, args.len(), phase);
            }
        }
        None
    }

    fn missing_most_specific(
        &self,
        cands: &[&crate::resolve::Cand],
        count: usize,
        phase: u8,
    ) -> Option<ClassId> {
        let param = |c: &crate::resolve::Cand, i: usize| match phase {
            3 => c.vararg_param_ref(i).cloned(),
            _ => c.params.get(i).cloned(),
        };
        for (at, a) in cands.iter().enumerate() {
            for (_, b) in cands.iter().enumerate().filter(|(i, _)| *i != at) {
                for i in 0..count {
                    let (Some(a), Some(b)) = (param(a, i), param(b, i)) else {
                        break;
                    };
                    if let Some(c) = a.class_id()
                        && let Some(class) = self.members_missing(c)
                    {
                        return Some(class);
                    }
                    if !self.types().is_subtype(&a, &b) {
                        break;
                    }
                }
            }
        }
        None
    }

    pub(crate) fn members_missing(&self, class: ClassId) -> Option<ClassId> {
        let sources = self.cx.sources;
        if sources.options.ecj.active
            || self.speculative
            || self.constant_only
            || crate::find::active()
        {
            return None;
        }
        let missing = sources.hierarchy_missing(self.model(), class);
        missing.first().copied()
    }

    #[inline]
    pub fn assign_convert(&mut self, e: Expr, target: &Type, node: &SyntaxNode) -> Expr {
        if self.last_missing.is_none() && !self.incomplete(&e.ty) {
            return self.assign_convert_inner(e, target, node);
        }
        self.assign_convert_incomplete(e, target, node)
    }

    #[cold]
    #[inline(never)]
    fn assign_convert_incomplete(&mut self, e: Expr, target: &Type, node: &SyntaxNode) -> Expr {
        self.ecj_walk(&e.ty, target, node);
        if let Some(class) = self.walks_missing(&e.ty, target) {
            let mark = self.diags.len();
            let inner = self.unparenthesized(node);
            let at = self.span_of(inner.as_ref().unwrap_or(node));
            let pos = e.pos;
            self.assign_convert_inner(e, target, node);
            self.push_missing(class, at, mark);
            return Expr::error(pos);
        }
        if self.last_missing.is_none() {
            return self.assign_convert_inner(e, target, node);
        }
        self.assign_convert_missing(e, target, node)
    }

    pub(crate) fn last_missing_index(&self, pos: TextSize) -> Option<usize> {
        let (last, index, span) = self.last_missing?;
        let d = self.diags.get(index)?;
        (last == pos
            && d.key == crate::messages::CANT_ACCESS_MISSING_OUTER
            && d.primary.as_ref().map(|l| l.span) == span)
            .then_some(index)
    }

    pub(crate) fn ecj_uninferred_diamond(&mut self, e: &ast::Expr, at: Span) -> bool {
        let ast::Expr::NewExpr(n) = e else {
            return false;
        };
        if !self.syms().ecj || !crate::infer::new_is_diamond(n) {
            return false;
        }
        let Some(ty) = n.ty() else {
            return false;
        };
        let shown = ty.syntax().text().to_string();
        self.error(
            messages::CANT_APPLY_DIAMOND,
            Span::new(at.file, parenthesized_range(n.syntax())),
            &[shown.trim().to_string()],
        );
        true
    }

    fn unparenthesized(&self, node: &SyntaxNode) -> Option<SyntaxNode> {
        if self.syms().ecj || node.kind() != PAREN_EXPR {
            return None;
        }
        let e = ast::Expr::cast(node.clone())?;
        Some(crate::lambda::strip_parens(&e).syntax().clone())
    }

    #[inline(never)]
    fn assign_convert_missing(&mut self, e: Expr, target: &Type, node: &SyntaxNode) -> Expr {
        let dependent = self
            .last_missing_index(e.pos)
            .map(|index| (index, self.diags.len()));
        let out = self.assign_convert_inner(e, target, node);
        if let Some((index, mark)) = dependent
            && mark <= self.diags.len()
        {
            let mut region = self.diags.split_off(mark);
            for d in &mut region {
                d.region = true;
            }
            self.diags[index].fallback.extend(region);
        }
        out
    }

    fn assign_convert_inner(&mut self, e: Expr, target: &Type, node: &SyntaxNode) -> Expr {
        let inner = self.unparenthesized(node);
        let node = inner.as_ref().unwrap_or(node);
        if let Some(key) = self.conversion_error(&e, target) {
            let at = if self.cx.sources.options.ecj.active && node.kind() == CLASS_LITERAL {
                Span::new(self.cx.file, crate::unused::trimmed_range(node))
            } else {
                self.span_of(node)
            };
            let required = if self.cx.sources.options.ecj.active && mentions_captured(target) {
                let anchor = node
                    .parent()
                    .and_then(ast::AssignExpr::cast)
                    .and_then(|a| a.lhs())
                    .map(|l| crate::unused::trimmed_range(l.syntax()).start())
                    .unwrap_or_else(|| pref(node));
                crate::ecj_spans::anchor_captures(&self.ecj_captured_type(target), anchor)
            } else {
                self.display(target)
            };
            let args = [self.ecj_found_display(&self.shown_type(&e), node), required];
            let diamond = ast::Expr::cast(node.clone())
                .is_some_and(|e| self.ecj_uninferred_diamond(&crate::lambda::strip_parens(&e), at));
            if !diamond {
                self.error(key, at, &args);
            }
            if self.cx.sources.options.ecj.active
                && node.kind() == METHOD_CALL
                && !node.children().any(|n| n.kind() == TYPE_ARGUMENTS)
                && self.diags.iter().any(|d| {
                    d.key == crate::ecj_messages::UNSAFE_RAW_GENERIC_METHOD
                        && d.primary.as_ref().is_some_and(|l| {
                            l.span.file == self.cx.file && l.span.range == node.text_range()
                        })
                })
            {
                let range = node.text_range();
                let has_generic_invocation = |n: &SyntaxNode| {
                    self.diags.iter().any(|d| {
                        d.key == crate::ecj_messages::UNSAFE_RAW_GENERIC_METHOD
                            && d.primary.as_ref().is_some_and(|l| {
                                l.span.file == self.cx.file && l.span.range == n.text_range()
                            })
                    })
                };
                let nested: Vec<_> = node
                    .descendants()
                    .filter(|n| n != node && n.kind() == METHOD_CALL && has_generic_invocation(n))
                    .map(|n| n.text_range())
                    .collect();
                self.diags.retain(|d| {
                    if d.lint != Some("unchecked") {
                        return true;
                    }
                    let Some(l) = &d.primary else {
                        return true;
                    };
                    !range.contains_range(l.span.range)
                        || nested.iter().any(|r| r.contains_range(l.span.range))
                });
            }
            return Expr::new(e.kind, Type::Error, e.pos);
        }
        self.warn_unsafe_varargs_use(&e, target);
        if self.is_unchecked_conversion(&e.ty, target)
            && !self.checked_as_argument(node)
            && !self.ecj_forced_to_be_raw(&e, node)
        {
            self.warn_unchecked_result(node, &e.ty, target);
        }
        self.coerce(e, target)
    }

    pub(crate) fn coerce_result(&self, e: Expr, target: &Type) -> Expr {
        let converted = e.ty != *target;
        let mut e = self.coerce(e, target);
        if converted && matches!(e.kind, ExprKind::Convert { .. }) {
            e.literal = true;
        }
        e
    }

    pub fn coerce(&self, e: Expr, target: &Type) -> Expr {
        let syms = self.syms();
        if e.ty == *target || e.is_error() || matches!(target, Type::Error) {
            return e;
        }
        let pos = e.pos;
        let start = e.start();
        let source = e.ty.clone();
        match (&source, target) {
            (Type::Primitive(a), Type::Primitive(b)) => convert_prim(e, *a, *b),
            (Type::Primitive(a), t) => {
                let prim = syms.unboxed(t).unwrap_or(*a);
                let e = if prim != *a {
                    convert_prim(e, *a, prim)
                } else {
                    e
                };
                let mut boxed = Expr::new(
                    ExprKind::Box {
                        expr: Box::new(e),
                        prim,
                    },
                    syms.boxed(prim),
                    pos,
                );
                boxed.set_start(start);
                boxed
            }
            (s, Type::Primitive(b)) => {
                let (e, from) = match self.unboxed(s) {
                    Some(p) => (e, p),
                    None => {
                        let boxed = syms.boxed(*b);
                        let mut cast = Expr::new(ExprKind::CheckCast(Box::new(e)), boxed, pos);
                        cast.literal = !syms.ecj;
                        (cast, *b)
                    }
                };
                let mut unboxed = Expr::new(
                    ExprKind::Unbox {
                        expr: Box::new(e),
                        prim: from,
                    },
                    Type::Primitive(from),
                    pos,
                );
                unboxed.set_start(start);
                convert_prim(unboxed, from, *b)
            }
            (Type::Null, _) => e,
            (s, t) => {
                if self.types().is_subtype_unchecked(s, t) != crate::generics::Conversion::No {
                    e
                } else {
                    Expr::new(ExprKind::CheckCast(Box::new(e)), t.clone(), pos)
                }
            }
        }
    }
}

impl Attr<'_, '_> {
    pub(crate) fn is_var_local(&self, t: &ast::Type) -> bool {
        match t {
            ast::Type::ClassType(c) => self.is_var_type(c),
            ast::Type::ArrayType(a) if self.syms().ecj => {
                a.element().is_some_and(|e| self.is_var_local(&e))
            }
            _ => false,
        }
    }

    pub(crate) fn is_var_type(&self, c: &ast::ClassType) -> bool {
        is_var(c) && self.cx.sources.options.source >= 10
    }
}

pub(crate) fn is_var(c: &ast::ClassType) -> bool {
    c.qualifier().is_none()
        && c.type_arguments().is_none()
        && c.name().is_some_and(|t| t.text() == "var")
}

pub fn convert_prim(e: Expr, from: PrimitiveType, to: PrimitiveType) -> Expr {
    if from == to {
        return e;
    }
    let pos = e.pos;
    let constant = e
        .constant
        .as_ref()
        .and_then(|c| crate::constfold::convert(c, to));
    Expr {
        kind: ExprKind::Convert {
            expr: Box::new(e),
            from,
            to,
        },
        ty: Type::Primitive(to),
        constant,
        pos,
        annos: Vec::new(),
        literal: false,
        before: [0; 3],
    }
}

pub struct Attributed {
    pub units: Vec<ClassUnit>,
    pub diagnostics: Vec<Diagnostic>,
    pub annotate_diagnostics: Vec<Diagnostic>,
    pub validate_diagnostics: Vec<Diagnostic>,
    pub signature_diagnostics: Vec<Diagnostic>,
    pub receiver_diagnostics: Vec<Diagnostic>,
    pub find: Vec<Diagnostic>,
}

#[derive(Clone, Debug)]
pub struct OuterLocal {
    pub name: Symbol,
    pub pos: TextSize,
    pub frame: u32,
    pub local: LocalId,
    pub ty: Type,
    pub constant: Option<Const>,
    pub is_final: bool,
    pub resource: bool,
}

#[derive(Clone)]
pub struct OuterLevel<'a> {
    pub class: ClassId,
    pub index: usize,
    pub marker: std::marker::PhantomData<&'a ()>,
    pub this_type: Type,
    pub locals: Vec<OuterLocal>,
    pub instance: bool,
    pub static_code: bool,
    pub block_locals: usize,
    pub early: bool,
    pub suppress: crate::lint::LintSet,
}

static NEXT_FRAME: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

pub fn next_frame() -> u32 {
    NEXT_FRAME.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl<'a> ClassCx<'a> {
    pub fn build(
        model: &'a Model,
        mt: Option<&'a merapi_types::Types<'a>>,
        sources: &'a Sources,
        index: usize,
        outers: Vec<OuterLevel<'a>>,
    ) -> Option<ClassCx<'a>> {
        let class = &sources.classes()[index];
        let info = model.complete(class.id).ok()?;
        let header = sources.header(model, index)?;
        let file = &sources.files[class.file];
        Some(ClassCx {
            model,
            sources,
            syms: &sources.syms,
            types: Types::with(model, &sources.syms, mt),
            index,
            class: class.id,
            info,
            header,
            file: file.file,
            scope: sources.type_scope(model, index),
            ids: std::cell::Cell::new(0),
            uses_assert: std::cell::Cell::new(false),
            label_refs: Default::default(),
            label_classes: Default::default(),
            this_type: sources.source_this_type(index),
            class_suppress: class_suppressions(sources, index)
                | outers.iter().fold(0, |acc, o| acc | o.suppress),
            outers,
            nested: std::cell::RefCell::new(Vec::new()),
            preview: sources.options.preview,
            uses_preview: std::cell::Cell::new(false),
            early_reads: Default::default(),
            candidates: Default::default(),
            explicit_params: Default::default(),
            mref_captures: Default::default(),
            unresolved_mrefs: Default::default(),
            mref_unchecked: Default::default(),
            ecj_inference_missing: Default::default(),
            members: std::cell::OnceCell::new(),
            pattern_flips: std::cell::OnceCell::new(),
            field_positions: std::cell::OnceCell::new(),
            clash_members: Default::default(),
            ecj_plan: Default::default(),
            clashed: Default::default(),
            reifiable_reported: Default::default(),
            final_assigns: Default::default(),
            implementation_cache: Default::default(),
            override_sites: Default::default(),
            override_methods: Default::default(),
        })
    }

    pub fn level(&self, locals: Vec<OuterLocal>) -> OuterLevel<'a> {
        OuterLevel {
            class: self.class,
            index: self.index,
            marker: std::marker::PhantomData,
            this_type: self.this_type.clone(),
            locals,
            instance: true,
            static_code: false,
            block_locals: 0,
            early: false,
            suppress: self.class_suppress,
        }
    }
}

pub(crate) fn class_suppressions(sources: &Sources, index: usize) -> crate::lint::LintSet {
    let mods = sources
        .decl(index)
        .as_ref()
        .and_then(crate::enter::decl_modifiers);
    match sources.class_node(index) {
        Some(node) => crate::lint::decl_suppressions(&node, mods.as_ref()),
        None => crate::lint::suppressions(mods.as_ref()),
    }
}

pub fn member_outers<'a>(
    model: &'a Model,
    sources: &'a Sources,
    index: usize,
) -> Vec<OuterLevel<'a>> {
    let mut out = Vec::new();
    let mut instance = sources.classes()[index].has_outer_this;
    let mut current = sources.classes()[index].outer;
    while let Some(o) = current {
        let c = &sources.classes()[o];
        if model.complete(c.id).is_err() {
            break;
        }
        out.push(OuterLevel {
            class: c.id,
            index: o,
            marker: std::marker::PhantomData,
            this_type: sources.source_this_type(o),
            locals: Vec::new(),
            instance,
            static_code: false,
            block_locals: 0,
            early: false,
            suppress: class_suppressions(sources, o),
        });
        instance = instance && c.has_outer_this;
        current = c.outer;
    }
    crate::nested::recompute_instances(sources, index, &mut out);
    out
}

fn share_local_annotations(sources: &Sources, units: &mut [ClassUnit]) {
    for i in 0..units.len() {
        for b in 0..units[i].annotations.bridges.len() {
            let (name, descriptor, target) = units[i].annotations.bridges[b];
            let local = target.owner != units[i].class
                && sources.class_index(target.owner).is_some_and(|c| {
                    !matches!(
                        sources.classes()[c].kind,
                        crate::enter::NestKind::Top | crate::enter::NestKind::Member
                    )
                });
            if !local {
                continue;
            }
            let owner = units.iter().find(|u| u.class == target.owner);
            let found = owner.and_then(|u| {
                let mut members = u.annotations.members.iter();
                members.find(|m| {
                    !m.field && m.name == target.name && m.descriptor == target.descriptor
                })
            });
            if let Some(found) = found.cloned() {
                let inherited = &mut units[i].annotations.inherited;
                inherited.push((name, descriptor, found));
            }
        }
    }
}

fn inherited_annotations<'a>(
    model: &'a Model,
    mt: Option<&'a merapi_types::Types<'a>>,
    sources: &'a Sources,
    owner: ClassId,
    methods: &[MemberRef],
) -> Option<crate::annotate::ClassAnnotations> {
    if sources.class_index(owner).is_some() {
        return source_annotations(model, mt, sources, owner);
    }
    if sources.options.ecj.active {
        return None;
    }
    let methods: Vec<MemberRef> = methods
        .iter()
        .copied()
        .filter(|m| m.owner == owner)
        .collect();
    Some(crate::annotate::ClassAnnotations {
        members: crate::inherited::compiled_annotations(model, owner, &methods),
        ..Default::default()
    })
}

fn source_annotations<'a>(
    model: &'a Model,
    mt: Option<&'a merapi_types::Types<'a>>,
    sources: &'a Sources,
    class: ClassId,
) -> Option<crate::annotate::ClassAnnotations> {
    let index = sources.class_index(class)?;
    if !matches!(
        sources.classes()[index].kind,
        crate::enter::NestKind::Top | crate::enter::NestKind::Member
    ) {
        return None;
    }
    let outers = member_outers(model, sources, index);
    let cx = ClassCx::build(model, mt, sources, index, outers)?;
    Some(crate::annotate::class_annotations(&cx).0)
}

pub fn attribute<'a>(
    model: &'a Model,
    mt: Option<&'a merapi_types::Types<'a>>,
    sources: &'a Sources,
    index: usize,
) -> Option<Attributed> {
    let class = &sources.classes()[index];
    if !class.supported || class.kind != crate::enter::NestKind::Top {
        return None;
    }
    let outers = member_outers(model, sources, index);
    crate::find::take();
    FOREACH_VARS.with(|v| v.borrow_mut().clear());
    let mut a = attribute_with(model, mt, sources, index, outers)?;
    a.find = crate::find::take();
    share_local_annotations(sources, &mut a.units);
    if let Some(map) = sources.switch_map_unit(model, index) {
        if let Some(top) = a.units.first_mut() {
            top.nest.nest_members.insert(0, map.class);
            top.nest.members.push(map.class);
        }
        a.units.push(map);
    }
    if let Some((holder, users, probe)) = sources.assertions_users(index) {
        for unit in a.units.iter_mut().filter(|u| users.contains(&u.class)) {
            unit.assertions = Some(InterfaceAssertions {
                flag: crate::assertions::assertions_disabled(holder),
                probe: unit.class == probe,
            });
        }
        if let Some(unit) = sources.assertions_holder_unit(model, index) {
            if let Some(top) = a.units.first_mut() {
                top.nest.nest_members.insert(0, unit.class);
                top.nest.members.push(unit.class);
            }
            a.units.push(unit);
        }
    }
    Some(a)
}

fn ecj_abstract_declared_diagnostics(
    cx: &ClassCx,
    class_node: &SyntaxNode,
    is_enum: bool,
    report: Option<&(Span, Option<String>, String)>,
) -> Vec<Diagnostic> {
    let info = cx.info;
    let own: Vec<_> = info
        .methods
        .iter()
        .filter(|m| m.flags.contains(Flags::ABSTRACT) && !m.is_constructor())
        .collect();
    if own.is_empty() {
        return Vec::new();
    }
    let constant_name = class_node
        .parent()
        .and_then(ast::EnumConstant::cast)
        .and_then(|c| c.name());
    let mut out = Vec::new();
    if is_enum && constant_name.is_none() {
        for constant in cx.sources.enum_constants(cx.index) {
            if constant.body().is_some() {
                continue;
            }
            let Some(name) = constant.name() else {
                continue;
            };
            for m in &own {
                out.push(
                    Diagnostic::error(crate::ecj_messages::ENUM_CONSTANT_MUST_IMPLEMENT_ABSTRACT)
                        .arg(name.text().to_string())
                        .arg(format!("{}({})", m.name, cx.types.display_list(&m.params)))
                        .at(Span::new(cx.file, name.text_range())),
                );
            }
        }
        return out;
    }
    if info.is_interface()
        || info.flags.contains(Flags::ANNOTATION)
        || info.flags.contains(Flags::ABSTRACT)
    {
        return out;
    }
    if let Some(name) = constant_name {
        out.push(
            Diagnostic::error(messages::ENUM_CONSTANT_CANNOT_DEFINE_ABSTRACT_METHOD)
                .arg(name.text().to_string())
                .at(Span::new(cx.file, name.text_range())),
        );
    } else if let Some((at, _, shown)) = report {
        let arg = if matches!(info.nesting, merapi_model::Nesting::Anonymous { .. }) {
            shown.clone()
        } else {
            cx.types.simple_name(cx.class)
        };
        out.push(
            Diagnostic::error(messages::ABSTRACT_METHODS_IN_CONCRETE_CLASS)
                .arg(arg)
                .at(*at),
        );
    }
    out
}

fn erroneous_parameter_type(cx: &ClassCx<'_>, ty: &Type) -> bool {
    if crate::enter::is_erroneous_type(cx.model, ty) {
        return true;
    }
    match ty {
        Type::Class(c) => {
            cx.sources.class_is_cyclic(c.class)
                || c.args.iter().any(|a| erroneous_parameter_type(cx, a))
                || c.outer
                    .as_ref()
                    .is_some_and(|o| erroneous_parameter_type(cx, o))
        }
        Type::Array(e) => erroneous_parameter_type(cx, e),
        Type::Wildcard(w) => match &**w {
            merapi_model::Wildcard::Extends(b) | merapi_model::Wildcard::Super(b) => {
                erroneous_parameter_type(cx, b)
            }
            merapi_model::Wildcard::Unbounded => false,
        },
        Type::Intersection(i) => i.components.iter().any(|c| erroneous_parameter_type(cx, c)),
        _ => false,
    }
}

fn erroneous_parameter_duplicates(cx: &ClassCx<'_>) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let header = cx.header;
    let members = cx.members();
    for (mi, source) in header.methods.iter().enumerate() {
        let crate::enter::MethodSource::Declared { member } = *source else {
            continue;
        };
        let Some(minfo) = cx.info.methods.get(mi) else {
            continue;
        };
        let params = match members.get(member) {
            Some(ast::Member::MethodDecl(d)) => d.parameters(),
            Some(ast::Member::ConstructorDecl(c)) => c.parameters(),
            _ => continue,
        };
        let Some(params) = params else {
            continue;
        };
        let mut attr = Attr::new(cx, minfo.flags.contains(merapi_model::Flags::STATIC));
        attr.owner = if minfo.is_constructor() {
            OwnerDesc::Constructor {
                type_params: &minfo.type_params,
                params: &minfo.params,
            }
        } else {
            OwnerDesc::Method {
                name: minfo.name,
                type_params: &minfo.type_params,
                params: &minfo.params,
            }
        };
        attr.method_params = true;
        let mut seen: Vec<(Symbol, bool)> = Vec::new();
        for (i, p) in params.params().enumerate() {
            let Some(tok) = crate::enter::green_name_tok(p.syntax()) else {
                continue;
            };
            let name = Symbol::intern(tok.as_str());
            let unnamed = name.as_str() == "_"
                && cx.sources.options.source >= if cx.sources.options.ecj.active { 22 } else { 9 };
            let ty = minfo.params.get(i).cloned().unwrap_or(Type::Error);
            let erroneous = erroneous_parameter_type(cx, &ty);
            if !unnamed && seen.iter().any(|(n, erroneous)| *n == name && !*erroneous) {
                let at = crate::enter::node_span(cx.file, tok.range.start(), p.syntax());
                attr.already_defined(messages::ALREADY_DEFINED_PARAMETER, at, name.as_str());
            }
            if !unnamed {
                seen.push((name, erroneous));
            }
        }
        out.extend(attr.diags);
    }
    out
}

pub fn attribute_with<'a>(
    model: &'a Model,
    mt: Option<&'a merapi_types::Types<'a>>,
    sources: &'a Sources,
    index: usize,
    outers: Vec<OuterLevel<'a>>,
) -> Option<Attributed> {
    if !sources.options.ecj.active && sources.class_erroneous(index) {
        let local = matches!(
            sources.classes()[index].kind,
            crate::enter::NestKind::Local | crate::enter::NestKind::Anonymous
        );
        let mut diagnostics = Vec::new();
        if local || sources.inside_local(index) {
            diagnostics.extend(sources.supers(model, index).diagnostics.iter().cloned());
            if let Some(header) = sources.header(model, index) {
                diagnostics.extend(sources.header_diagnostics_kept(model, header));
            }
        }
        let Some(cx) = ClassCx::build(model, mt, sources, index, outers) else {
            return Some(Attributed {
                units: Vec::new(),
                diagnostics,
                annotate_diagnostics: Vec::new(),
                validate_diagnostics: Vec::new(),
                signature_diagnostics: Vec::new(),
                receiver_diagnostics: Vec::new(),
                find: Vec::new(),
            });
        };
        diagnostics.extend(erroneous_parameter_duplicates(&cx));
        let outer_deferred = crate::annotate::suspend_deferred();
        let (_, anno_diags) = crate::annotate::class_annotations(&cx);
        let mut annotate_diagnostics = anno_diags.annotate;
        let mut validate_diagnostics = anno_diags.validate;
        diagnostics.extend(anno_diags.attr);
        diagnostics.extend(crate::annotate::take_deferred());
        crate::annotate::restore_deferred(outer_deferred);
        if local {
            diagnostics.append(&mut annotate_diagnostics);
            diagnostics.append(&mut validate_diagnostics);
        }
        return Some(Attributed {
            units: Vec::new(),
            diagnostics,
            annotate_diagnostics,
            validate_diagnostics,
            signature_diagnostics: Vec::new(),
            receiver_diagnostics: Vec::new(),
            find: Vec::new(),
        });
    }
    let mut cx = ClassCx::build(model, mt, sources, index, outers)?;
    let info = cx.info;
    let header = cx.header;
    let decl = sources.decl(index);
    let decl_mods = match &decl {
        Some(d) => crate::enter::decl_modifiers(d),
        None if sources.classes()[index].node.kind == merapi_syntax::SyntaxKind::MODULE_DECL => {
            sources
                .class_node(index)
                .and_then(ast::ModuleDecl::cast)
                .and_then(|m| m.modifiers())
        }
        None => None,
    };
    let mut diagnostics = Vec::new();
    let defers = sources.options.defers_lints();
    if sources.classes()[index].kind == crate::enter::NestKind::Local
        && !defers
        && let Some(d) = &decl
        && (matches!(
            d,
            ast::TypeDecl::ClassDecl(_) | ast::TypeDecl::InterfaceDecl(_)
        ) || sources.options.ecj.active)
    {
        let mods = decl_mods.as_ref();
        let flags = crate::enter::modifier_flags(mods);
        let pos = crate::enter::decl_keyword_pos(d);
        diagnostics.extend(crate::enter::strictfp_warnings(
            sources.options.ecj.active,
            sources.options.source,
            mods,
            flags,
            crate::enter::node_span(cx.file, pos, d.syntax()),
        ));
    }
    if matches!(
        sources.classes()[index].kind,
        crate::enter::NestKind::Local | crate::enter::NestKind::Anonymous
    ) || sources.inside_local(index)
    {
        diagnostics.extend(sources.supers(model, index).diagnostics.iter().cloned());
        diagnostics.extend(sources.header_diagnostics(model, header));
    }
    let receiver_at = diagnostics.len();
    if defers {
        diagnostics.extend(crate::sealed::check(&cx));
    }
    let class_at = diagnostics.len();
    let is_enum = sources.is_enum(index);
    let decl_pos = sources.class_pos(index);
    let start_pos = sources.class_start(index);
    let class_node = sources.class_node(index)?;
    crate::hiding::check_type_parameter_hiding(&cx, &class_node, cx.members());
    if sources.classes()[index].kind == crate::enter::NestKind::Local {
        crate::hiding::check_local_type_hiding(&cx);
    } else if sources.classes()[index].kind == crate::enter::NestKind::Member {
        crate::hiding::check_member_enclosing_collision(&cx);
    }
    if sources.options.ecj.active {
        let local = matches!(
            sources.classes()[index].kind,
            crate::enter::NestKind::Local | crate::enter::NestKind::Anonymous
        );
        diagnostics.extend(crate::gattr::ecj_inherited_raw_types(&cx, local, start_pos));
    } else {
        diagnostics.extend(enclosing_name_clash(&cx, &class_node));
    }
    let mut unit_flags = info.flags;
    let deprecation = sources.class_deprecation(model, cx.class);
    if deprecation != Flags(0) {
        unit_flags = Flags(unit_flags.0 | Flags::DEPRECATED.0);
    }
    let own_abstract = if is_enum && !sources.specialized_enum(index) {
        info.methods
            .iter()
            .find(|m| m.flags.contains(Flags::ABSTRACT))
            .map(|m| {
                (
                    format!("{}({})", m.name, cx.types.display_list(&m.params)),
                    cx.class,
                )
            })
    } else {
        None
    };
    let own_unimplemented = own_abstract.is_some();
    let unimplemented = if info.flags.contains(Flags::ABSTRACT) {
        None
    } else {
        own_abstract.or_else(|| crate::resolve::first_unimplemented(&cx))
    };
    let ecj = sources.options.ecj.active;
    let report = (ecj || unimplemented.is_some()).then(|| {
        let at = match crate::check::ecj_type_name_range(&class_node) {
            Some(r) if ecj => Span::new(cx.file, r),
            _ => node_span(cx.file, decl_pos, &class_node),
        };
        let constant = class_node
            .parent()
            .and_then(ast::EnumConstant::cast)
            .and_then(|c| c.name())
            .filter(|_| ecj)
            .map(|n| n.text().to_string());
        let shown = match &info.nesting {
            merapi_model::Nesting::Anonymous { .. } if ecj => {
                let base = info
                    .interfaces
                    .first()
                    .or(info.superclass.as_ref())
                    .map(|t| cx.types.display(t))
                    .unwrap_or_default();
                format!("new {base}(){{}}")
            }
            _ if ecj => cx.types.mt.map_or_else(
                || cx.types.class_display(cx.class),
                |mt| cx.types.display(&mt.declared_type(cx.class)),
            ),
            _ => cx.types.class_display(cx.class),
        };
        (at, constant, shown)
    });
    if !ecj {
        diagnostics.extend(reserved_superclass(&cx, &class_node, decl_pos));
    }
    let mut abstract_at = None;
    if unimplemented.is_some()
        && info.flags.contains(Flags::ENUM)
        && sources.specialized_enum(index)
    {
        unit_flags = Flags(unit_flags.0 | Flags::ABSTRACT.0);
        model.mark_abstract_enum(cx.class);
    } else if let Some((method, owner)) = unimplemented
        && (!ecj || (own_unimplemented && !is_enum))
    {
        let (at, _, shown) = report.as_ref().expect("report for unimplemented method");
        abstract_at = Some(diagnostics.len());
        let mut d = Diagnostic::error(messages::DOES_NOT_OVERRIDE_ABSTRACT).at(*at);
        d.args = vec![shown.clone(), method, cx.types.class_symbol(owner)];
        diagnostics.push(d);
    }
    if ecj {
        diagnostics.extend(ecj_abstract_declared_diagnostics(
            &cx,
            &class_node,
            is_enum,
            report.as_ref(),
        ));
    }
    let extends_enum = match &decl {
        Some(ast::TypeDecl::ClassDecl(d)) => d
            .extends_clause()
            .and_then(|e| e.types().next())
            .and_then(|t| cx.scope.resolve_type(&t, &mut Vec::new()).class_id())
            .is_some_and(|c| {
                model
                    .complete(c)
                    .is_ok_and(|i| i.flags.contains(Flags::ENUM))
            }),
        _ => false,
    };
    if extends_enum {
        diagnostics.push(
            Diagnostic::error(messages::ENUM_TYPES_NOT_EXTENSIBLE).at(node_span(
                cx.file,
                decl_pos,
                &class_node,
            )),
        );
    }
    let outer_deferred = crate::annotate::suspend_deferred();
    let (annotations, anno_diags) = crate::annotate::class_annotations(&cx);
    cx.class_suppress |= crate::annotate::compound_suppressions(model, &annotations.class);
    let members = cx.members();
    let local = matches!(
        sources.classes()[index].kind,
        crate::enter::NestKind::Local | crate::enter::NestKind::Anonymous
    );
    let mut annotate_diagnostics = anno_diags.annotate;
    let mut validate_diagnostics = anno_diags.validate;
    diagnostics.extend(anno_diags.attr);
    diagnostics.extend(cx.check_type_param_bounds(&info.type_params, &class_node));
    if !defers {
        diagnostics.extend(crate::sealed::check(&cx));
    }
    let header_at = abstract_at.unwrap_or(diagnostics.len());
    diagnostics.extend(cx.check_value_supertype());
    if ecj {
        let (at, constant, shown) = report.expect("report for ecj verification");
        diagnostics.extend(cx.ecj_supertype_collisions(&class_node));
        diagnostics.extend(cx.check_implementations());
        diagnostics.extend(cx.ecj_verify_methods(crate::ecj_verify::Reporting {
            at,
            shown,
            constant,
        }));
    } else {
        if !info.flags.contains(Flags::ANNOTATION) {
            diagnostics.extend(cx.check_compatible_supertypes());
            diagnostics.extend(cx.check_default_method_clashes());
        }
        if let Some(mt) = mt {
            let at = node_span(cx.file, decl_pos, &class_node);
            cx.report_class_bounds(&mut diagnostics, &mt.declared_type(cx.class), at);
        }
        diagnostics.extend(generic_throwable(&cx, &class_node));
        diagnostics.extend(cx.check_implementations());
    }
    diagnostics.extend(inner_static_declarations(&cx, members));
    if ecj {
        diagnostics.extend(generic_throwable(&cx, &class_node));
    }
    diagnostics.extend(cx.dimension_limits());
    diagnostics.extend(cx.parameter_limits());
    let mut functional_errors = Vec::new();
    if let Some(mt) = mt
        && let Some(anno) = sources.functional_interface_annotation(model, index)
        && info.is_interface()
        && !info.flags.contains(Flags::ANNOTATION)
    {
        if cx.sources.options.ecj.active && info.flags.contains(Flags::SEALED) {
            let at = sources
                .class_node(index)
                .and_then(ast::TypeDecl::cast)
                .and_then(|d| crate::enter::decl_name(&d))
                .map(|n| Span::new(cx.file, n.text_range()))
                .unwrap_or_else(|| node_span(cx.file, start(anno.syntax()), anno.syntax()));
            functional_errors.push(
                Diagnostic::error(crate::ecj_messages::FUNCTIONAL_INTERFACE_NOT_SEALED).at(at),
            );
        } else if let Err(e) = mt.find_descriptor_symbol(cx.class) {
            let attr = Attr::new(&cx, false);
            let shown = cx.types.class_symbol(cx.class);
            let detail = attr.not_functional(&Type::class(cx.class), &e);
            let pos = start(anno.syntax());
            let name = sources
                .class_node(index)
                .and_then(ast::TypeDecl::cast)
                .and_then(|d| crate::enter::decl_name(&d))
                .filter(|_| cx.sources.options.ecj.active);
            let at = match &name {
                Some(n) => Span::new(cx.file, n.text_range()),
                None => node_span(cx.file, pos, anno.syntax()),
            };
            let shown = match name {
                Some(_) => sources.ecj_short_readable(model, index, true),
                None => shown,
            };
            let mut d = Diagnostic::error(messages::BAD_FUNCTIONAL_INTF_ANNO).at(at);
            d.args = vec![crate::lambda::indent(&detail, 2), shown];
            functional_errors.push(d);
        }
    }
    if ecj {
        diagnostics.append(&mut functional_errors);
    }
    let mut header_lints = Vec::new();
    let mut entered = Vec::new();
    let mut bound_lints = Vec::new();
    let enters = !ecj
        && sources.options.javac <= 25
        && matches!(
            sources.classes()[index].kind,
            crate::enter::NestKind::Top | crate::enter::NestKind::Member
        )
        && !sources.inside_local(index);
    let mut enter = |diagnostics: &mut Vec<Diagnostic>| {
        if enters {
            let auxiliary =
                |d: &mut Diagnostic| d.key == crate::lint_messages::AUXILIARY_CLASS_ACCESSED;
            entered.extend(diagnostics.extract_if(.., auxiliary));
        }
    };
    if let Some(decl) = &decl {
        let mut attr = Attr::new(&cx, false);
        let target_void = !info.flags.contains(Flags::RECORD)
            && members
                .iter()
                .find(|m| !matches!(m, ast::Member::EmptyDecl(_)))
                .is_some_and(|m| {
                    matches!(
                        m,
                        ast::Member::MethodDecl(d)
                            if d.return_type()
                                .is_some_and(|t| matches!(t, ast::Type::VoidType(_)))
                    )
                });
        let type_params = sources.decl_type_params(index);
        attr.validate_type_params(type_params.clone());
        attr.note_fused_bound_annotation_errors(type_params, target_void);
        enter(&mut attr.diags);
        if !ecj && !defers {
            let reported = |d: &mut Diagnostic| {
                d.key == crate::lint_messages::SUN_PROPRIETARY
                    || matches!(d.lint, Some("deprecation" | "removal" | "auxiliaryclass"))
            };
            bound_lints.extend(attr.diags.extract_if(.., reported));
        }
        let bounds = if defers {
            crate::deferred::split_deferred(&mut attr.diags, 0, sources.options.javac)
        } else {
            Vec::new()
        };
        let (extends, implements) = match decl {
            ast::TypeDecl::ClassDecl(d) => (d.extends_clause(), d.implements_clause()),
            ast::TypeDecl::InterfaceDecl(d) => (d.extends_clause(), None),
            ast::TypeDecl::EnumDecl(d) => (None, d.implements_clause()),
            ast::TypeDecl::RecordDecl(d) => (None, d.implements_clause()),
            _ => (None, None),
        };
        attr.signature_types = !ecj;
        for t in extends.iter().flat_map(|e| e.types()) {
            attr.validate_node(&t, true);
        }
        for t in implements.iter().flat_map(|e| e.types()) {
            attr.validate_node(&t, true);
        }
        attr.signature_types = false;
        let annotation = |t: &Type| {
            let class = t.class_id().and_then(|c| cx.model.complete(c).ok());
            class.is_some_and(|c| c.flags.contains(Flags::ANNOTATION))
        };
        if ecj && cx.info.interfaces.iter().any(annotation) {
            let nodes: Vec<_> = match decl {
                ast::TypeDecl::InterfaceDecl(_) => extends.iter().flat_map(|e| e.types()).collect(),
                _ => implements.iter().flat_map(|e| e.types()).collect(),
            };
            attr.ecj_annotation_superinterfaces(&nodes);
        }
        if let ast::TypeDecl::RecordDecl(d) = decl {
            attr.signature_types = !ecj;
            let components = || d.header().into_iter().flat_map(|h| h.components());
            let mark = attr.diags.len();
            for ty in components().filter_map(|c| c.ty()) {
                attr.validate_node(&ty, true);
            }
            let found = attr.diags.split_off(mark);
            let raw = |d: &&Diagnostic| d.key == messages::RAW_CLASS_USE;
            let bound = |d: &&Diagnostic| d.key == messages::NOT_WITHIN_BOUNDS;
            let kept = |d: &Diagnostic| match ecj {
                true => raw(&d) || bound(&d),
                false => !raw(&d),
            };
            attr.diags.extend(found.into_iter().filter(kept));
            attr.signature_types = false;
        }
        if defers {
            header_lints =
                crate::deferred::split_deferred(&mut attr.diags, 0, sources.options.javac);
            header_lints.extend(bounds);
        }
        let end = diagnostics.len();
        diagnostics.append(&mut attr.diags);
        diagnostics.extend(crate::identity::class_decl(&cx, decl));
        if !ecj && end < diagnostics.len() {
            diagnostics[header_at..].rotate_left(end - header_at);
        }
    } else if sources.classes()[index].kind == crate::enter::NestKind::Anonymous {
        diagnostics.extend(crate::identity::anonymous(&cx));
    }
    let lints_overloads =
        sources.options.lints & const { crate::lint::category_bit("overloads") } != 0;
    let class_overloads = sources.options.javac >= crate::overloads::CLASS_OVERLOADS;
    if lints_overloads && class_overloads {
        let mut attr = Attr::new(&cx, false);
        attr.lint_overloads(&cx, cx.members());
        diagnostics.extend(attr.diags);
    }
    let (mut signature, mut component_lints, mut member_signatures) =
        crate::lints::signature_deprecations(&cx, cx.members());
    enter(&mut signature);
    if !ecj && let Some(decl) = &decl {
        let mut supertypes = crate::lints::supertype_deprecations(&cx, decl);
        enter(&mut supertypes);
        if defers {
            supertypes.append(&mut header_lints);
            header_lints = supertypes;
        } else if !supertypes.is_empty() || !bound_lints.is_empty() {
            supertypes.append(&mut bound_lints);
            supertypes.append(&mut signature);
            signature = supertypes;
        }
    }
    if sources.options.ecj.invalid_docs.enabled {
        let mut attr = Attr::new(&cx, false);
        attr.ecj_invalid_docs();
        diagnostics.extend(attr.diags);
    }
    let restricts = ecj && model.restricts_access();
    if sources.options.ecj.deprecation || restricts {
        let mut attr = Attr::new(&cx, false);
        if sources.options.ecj.deprecation {
            attr.ecj_deprecated_type_members();
        }
        if sources.options.source <= 8 {
            attr.ecj_deprecated_imports();
        }
        diagnostics.extend(attr.diags);
    }
    let mut constant_lints: Vec<Vec<Diagnostic>> = Vec::new();
    if defers {
        let node = sources.class_node(index)?;
        let mut queue = match &decl {
            Some(d) => crate::deferred::parse_lints(&cx, &node, decl_mods.as_ref(), {
                crate::enter::decl_keyword_pos(d)
            }),
            None => Vec::new(),
        };
        queue.append(&mut header_lints);
        queue.append(&mut signature);
        sources.repeat_entered(&cx, &mut queue);
        signature = queue;
        if decl.is_some() && sources.has_dangling() {
            signature.splice(0..0, sources.dangling_at(cx.file, start(&node)));
        }
        let constants: Vec<SyntaxNode> = if is_enum {
            sources
                .enum_constants(index)
                .iter()
                .map(|c| c.syntax().clone())
                .collect()
        } else {
            Vec::new()
        };
        constant_lints = constants
            .iter()
            .map(|c| sources.dangling_at(cx.file, start(c)))
            .collect();
        let mut annotated =
            crate::deferred::split_deferred(&mut annotate_diagnostics, 0, sources.options.javac);
        if class_node.kind() == merapi_syntax::SyntaxKind::PACKAGE_DECL {
            annotated.extend(annotate_diagnostics.extract_if(.., |d| {
                d.key == crate::lint_messages::DEPRECATED_ANNOTATION_HAS_NO_EFFECT
            }));
        }
        for d in annotated {
            let at = d
                .primary
                .as_ref()
                .map(|l| l.span.range.start())
                .unwrap_or_default();
            let i = members.partition_point(|m| m.syntax().text_range().end() <= at);
            if let Some(i) = constants.iter().position(|c| c.text_range().contains(at)) {
                constant_lints[i].push(d);
            } else if let Some(lints) = member_signatures.get_mut(i)
                && members[i].syntax().text_range().contains(at)
            {
                lints.add(&members[i], at, d);
            } else if let Some((_, queue)) = component_lints
                .components
                .rest
                .iter_mut()
                .find(|(range, _)| range.contains(at))
            {
                queue.push(d);
            } else {
                signature.push(d);
            }
        }
    }
    let mut receivers = receiver_checks(&cx);
    let signature_at = diagnostics.len();
    diagnostics.extend(crate::lints::autocloseable_class(
        &cx,
        cx.members(),
        sources.class_pos(index),
        &sources.class_node(index)?,
    ));
    diagnostics.extend(component_lints.drain());
    let mut member_units = Vec::new();
    let extra_lints = !sources.options.ecj.active
        && sources.options.lints
            != crate::lint::defaults(sources.options.source, sources.options.preview);
    let mut fields = Vec::with_capacity(header.fields.len() + usize::from(is_enum));
    let mut initializers = Vec::new();
    let mut constant_inits = Vec::new();
    let mut init_order = Vec::new();
    let mut methods = Vec::with_capacity(header.methods.len() + usize::from(is_enum));
    let method_of_member = |member: usize| -> Option<usize> {
        header
            .methods
            .iter()
            .position(|m| *m == MethodSource::Declared { member })
    };
    let mut field_cursor = 0usize;
    let duplicate_fields = !sources.options.ecj.active
        && header
            .diagnostics
            .iter()
            .any(|d| d.key == messages::ALREADY_DEFINED_FIELD);
    let mut enum_constants = Vec::new();
    fields.extend(crate::records::component_fields(&cx));
    if header.record.is_some() {
        diagnostics.extend(crate::records::illegal_component_names(&cx, &class_node));
    }
    if let Some(i) = header
        .methods
        .iter()
        .position(|m| *m == MethodSource::RecordCanonical)
    {
        let (unit, d) = crate::records::implicit_canonical(&cx, i, decl_pos, &class_node);
        diagnostics.extend(d);
        methods.push(unit);
    }
    if header.record.is_some() {
        let mut attr = Attr::new(&cx, false);
        attr.warn_raw_components();
        diagnostics.append(&mut attr.diags);
    }
    let safe_varargs = if info.flags.contains(Flags::RECORD) {
        crate::records::safe_varargs_components(&cx, &class_node)
    } else {
        Vec::new()
    };
    if is_enum {
        methods.push(crate::enums::values_method(&cx, start_pos));
        methods.push(crate::enums::value_of_method(&cx, start_pos));
        for (ordinal, constant) in sources.enum_constants(index).iter().enumerate() {
            let Some(finfo) = info.fields.get(ordinal) else {
                continue;
            };
            let pos = start(constant.syntax());
            if let Some(queue) = constant_lints.get_mut(ordinal) {
                diagnostics.append(queue);
            }
            {
                let mut attr = Attr::new(&cx, true);
                attr.suppress |= crate::lint::suppressions(constant.modifiers().as_ref());
                if let Some(name) = constant.name() {
                    let field = merapi_model::FieldId {
                        class: cx.class,
                        index: ordinal as u32,
                    };
                    attr.check_field_hiding(field, Span::new(cx.file, name.text_range()));
                }
                let at = attr.span_at(pos, constant.syntax());
                attr.lint_dep_ann(
                    finfo.flags.contains(Flags::DEPRECATED),
                    constant.modifiers().as_ref(),
                    at,
                );
                diagnostics.extend(attr.diags);
            }
            let mut attr = Attr::new(&cx, true);
            attr.in_ctor = true;
            attr.init_field = Some(Some(ordinal as u32));
            let value = attr.enum_constant(constant, ordinal);
            diagnostics.extend(attr.diags);
            let field = MemberRef {
                owner: cx.class,
                name: finfo.name,
                descriptor: finfo.descriptor,
                owner_is_interface: false,
            };
            enum_constants.push(field);
            init_order.push(InitEntry {
                is_static: true,
                pos,
                block: None,
            });
            initializers.push(Initializer::Field {
                is_static: true,
                field,
                value,
                pos,
                start: pos,
                frame: attr.frame,
                locals: attr.locals,
            });
            fields.push(FieldUnit {
                name: finfo.name,
                descriptor: finfo.descriptor,
                flags: finfo.flags,
                constant: None,
                ty: finfo.ty.clone(),
                has_init: true,
                pos,
                signature: None,
            });
        }
        let (init, _) = crate::enums::values_init(&cx, start_pos);
        initializers.push(init);
    }
    if let Some(i) = header
        .methods
        .iter()
        .position(|m| *m == MethodSource::DefaultConstructor)
    {
        let (unit, d) = if sources.classes()[index].kind == crate::enter::NestKind::Anonymous {
            crate::nested::anon_constructor(&cx, i, decl_pos)
        } else {
            crate::body::default_constructor(&cx, i, decl_pos, &class_node)
        };
        diagnostics.extend(d);
        methods.push(unit);
    }
    for (member_index, member) in members.iter().enumerate() {
        let mut lints = member_signatures
            .get_mut(member_index)
            .map(std::mem::take)
            .unwrap_or_default();
        diagnostics.append(&mut lints.own);
        if lints_overloads
            && !class_overloads
            && let ast::Member::MethodDecl(method) = member
            && let Some(name) = method.name()
            && let Some(i) = method_of_member(member_index)
        {
            let mut attr = Attr::new(&cx, false);
            let at = node_span(cx.file, name.text_range().start(), method.syntax());
            let sym = merapi_model::MethodId {
                class: cx.class,
                index: i as u32,
            };
            attr.lint_method_overloads(sym, at);
            diagnostics.append(&mut attr.diags);
        }
        match member {
            ast::Member::FieldDecl(f) => {
                let mut validated = Vec::new();
                if let Some(t) = f.ty() {
                    let mut attr = Attr::new(&cx, false);
                    attr.signature_types = true;
                    attr.suppress |=
                        crate::lint::decl_suppressions(f.syntax(), f.modifiers().as_ref());
                    attr.validate_node(&t, true);
                    validated = attr.diags;
                }
                if !defers {
                    diagnostics.append(&mut validated);
                }
                while field_cursor < header.fields.len()
                    && (header.fields[field_cursor].member >= usize::MAX - 1
                        || header.fields[field_cursor].member < member_index)
                {
                    field_cursor += 1;
                }
                let field_start = field_cursor;
                while field_cursor < header.fields.len()
                    && header.fields[field_cursor].member == member_index
                {
                    field_cursor += 1;
                }
                if defers && field_start == field_cursor {
                    diagnostics.append(&mut validated);
                    diagnostics.extend(lints.drain());
                }
                if duplicate_fields {
                    for decl in f.declarators() {
                        let Some(name) = decl.name() else { continue };
                        if !header.diagnostics.iter().any(|d| {
                            d.key == messages::ALREADY_DEFINED_FIELD
                                && d.primary
                                    .as_ref()
                                    .is_some_and(|p| p.span.range == name.text_range())
                        }) {
                            continue;
                        }
                        let (Some(init), Some(t)) = (decl.initializer(), f.ty()) else {
                            continue;
                        };
                        let flags = crate::enter::member_modifiers(f.modifiers().as_ref()).0;
                        let mut attr =
                            Attr::new(&cx, info.is_interface() || flags.contains(Flags::STATIC));
                        attr.in_ctor = true;
                        attr.init_field = Some(None);
                        attr.suppress |=
                            crate::lint::decl_suppressions(f.syntax(), f.modifiers().as_ref());
                        let mut ty = attr.scope.resolve_type(&t, &mut Vec::new());
                        for _ in 0..decl.dims() {
                            ty = Type::array(ty);
                        }
                        attr.initializer(&init, &ty);
                        attr.flush_type_annotations(0);
                        diagnostics.extend(attr.diags);
                    }
                }
                for fi in field_start..field_cursor {
                    let FieldSource { declarator, .. } = header.fields[fi];
                    let finfo = &info.fields[fi];
                    let member_suppress = annotations
                        .field(finfo.name, finfo.descriptor)
                        .map_or(0, |m| {
                            crate::annotate::compound_suppressions(model, &m.decl)
                        });
                    let d = f.declarators().nth(declarator);
                    let constant = crate::body::declared_constant(&cx, fi);
                    let init = d.as_ref().and_then(|d| d.initializer());
                    let is_static = finfo.flags.contains(Flags::STATIC);
                    let name_tok = d
                        .as_ref()
                        .and_then(|d| crate::enter::green_name_tok(d.syntax()));
                    let field_pos = name_tok
                        .as_ref()
                        .map(|t| t.range.start())
                        .unwrap_or_else(|| start(f.syntax()));
                    let has_init = init.is_some();
                    let mut variable = None;
                    if defers && let Some(d) = &d {
                        diagnostics.extend(validated.iter().cloned());
                        variable = Some(crate::deferred::VariableLints::new(
                            &mut diagnostics,
                            lints.take(d.syntax()),
                            finfo.flags.contains(Flags::FINAL),
                            init.as_ref(),
                        ));
                    }
                    let own_at = diagnostics.len();
                    {
                        let mut attr = Attr::new(&cx, is_static);
                        attr.suppress |=
                            crate::lint::suppressions(f.modifiers().as_ref()) | member_suppress;
                        let at = attr.span_at(field_pos, f.syntax());
                        if let Some(name) = &name_tok {
                            attr.check_field_hiding(
                                merapi_model::FieldId {
                                    class: cx.class,
                                    index: fi as u32,
                                },
                                Span::new(cx.file, name.range),
                            );
                        }
                        attr.lint_dep_ann(
                            finfo.flags.contains(Flags::DEPRECATED),
                            f.modifiers().as_ref(),
                            at,
                        );
                        diagnostics.extend(attr.diags);
                    }
                    let own_lints = if variable.as_ref().is_some_and(|v| v.lazy()) {
                        diagnostics.split_off(own_at)
                    } else {
                        Vec::new()
                    };
                    init_order.push(InitEntry {
                        is_static,
                        pos: field_pos,
                        block: None,
                    });
                    if let Some(init) = &init
                        && is_static
                        && constant.is_some()
                        && (green_has_ident(&init.syntax().green())
                            || constant.as_ref().is_some_and(Const::is_too_long)
                            || extra_lints)
                    {
                        let mut attr = Attr::new(&cx, is_static);
                        attr.in_ctor = true;
                        attr.init_field = Some(Some(fi as u32));
                        attr.suppress |=
                            crate::lint::decl_suppressions(f.syntax(), f.modifiers().as_ref())
                                | member_suppress;
                        let value = attr.initializer(init, &finfo.ty);
                        attr.flush_type_annotations(0);
                        diagnostics.extend(attr.diags);
                        constant_inits.push((field_pos, value));
                    }
                    if let Some(init) = init
                        && (!is_static || constant.is_none())
                    {
                        let mut attr = Attr::new(&cx, is_static);
                        attr.in_ctor = true;
                        attr.init_field = Some(Some(fi as u32));
                        attr.in_prologue = !is_static
                            && finfo.flags.contains(Flags::STRICT)
                            && sources.options.value_classes();
                        attr.suppress |=
                            crate::lint::decl_suppressions(f.syntax(), f.modifiers().as_ref())
                                | member_suppress;
                        let snapshot = attr.find_begin();
                        let value = attr.initializer(&init, &finfo.ty);
                        attr.flush_type_annotations(0);
                        if let Some(d) = &d {
                            attr.find_end(snapshot, d.syntax());
                        }
                        diagnostics.extend(attr.diags);
                        initializers.push(Initializer::Field {
                            is_static,
                            field: MemberRef {
                                owner: cx.class,
                                name: finfo.name,
                                descriptor: finfo.descriptor,
                                owner_is_interface: info.is_interface(),
                            },
                            value,
                            pos: field_pos,
                            start: start(f.syntax()),
                            frame: attr.frame,
                            locals: attr.locals,
                        });
                    }
                    if let Some(variable) = variable {
                        variable.finish(&mut diagnostics, sources.options.javac);
                    }
                    diagnostics.extend(own_lints);
                    if let Some(t) = f.ty()
                        && crate::identity::enabled(&cx)
                        && crate::identity::requires_identity(model, &finfo.ty)
                    {
                        let mut attr = Attr::new(&cx, is_static);
                        let outer = attr.suppress;
                        attr.suppress |=
                            crate::lint::decl_suppressions(f.syntax(), f.modifiers().as_ref());
                        attr.identity_decl_declarator(
                            &finfo.ty,
                            t.syntax(),
                            d.as_ref().map(|d| d.syntax()),
                            outer,
                            f.syntax(),
                        );
                        diagnostics.extend(attr.diags);
                    }
                    fields.push(FieldUnit {
                        name: finfo.name,
                        descriptor: finfo.descriptor,
                        flags: finfo.flags,
                        constant,
                        ty: finfo.ty.clone(),
                        has_init,
                        pos: field_pos,
                        signature: finfo
                            .generic_signature
                            .then(|| Symbol::intern(&finfo.ty.signature(model))),
                    });
                }
            }
            ast::Member::MethodDecl(_)
            | ast::Member::ConstructorDecl(_)
            | ast::Member::CompactConstructorDecl(_) => {
                if let Some(mi) = method_of_member(member_index) {
                    let minfo = &cx.info.methods[mi];
                    diagnostics
                        .extend(cx.check_type_param_bounds(&minfo.type_params, member.syntax()));
                    diagnostics.extend(cx.ecj_method_bound_collisions(
                        member.syntax(),
                        &cx.info.methods[mi].type_params,
                    ));
                    diagnostics.extend(crate::records::check_member(&cx, mi, member));
                    diagnostics.extend(cx.check_method_override(mi, member));
                    let method_pos = match member {
                        ast::Member::ConstructorDecl(c) => c
                            .name()
                            .map(|t| t.text_range().start())
                            .unwrap_or_else(|| start(member.syntax())),
                        _ => start(member.syntax()),
                    };
                    let method_suppress = annotations
                        .method(
                            minfo.name,
                            minfo.descriptor,
                            method_pos,
                            info.flags.contains(Flags::RECORD),
                        )
                        .map_or(0, |m| {
                            crate::annotate::compound_suppressions(model, &m.decl)
                        });
                    let (unit, d) = crate::body::method(&cx, mi, member, lints, method_suppress);
                    diagnostics.extend(d);
                    methods.push(unit);
                } else if let Some((_, minfo)) = cx
                    .header
                    .duplicates
                    .iter()
                    .find(|(m, _)| *m == member_index)
                {
                    diagnostics
                        .extend(cx.check_type_param_bounds(&minfo.type_params, member.syntax()));
                    diagnostics.extend(sources.throws_diagnostics_in(
                        model,
                        header,
                        Some(member.syntax().text_range()),
                    ));
                    let (_, d) = crate::body::method_with(&cx, None, minfo, member, lints, 0);
                    diagnostics.extend(d);
                } else {
                    diagnostics.extend(sources.throws_diagnostics_in(
                        model,
                        header,
                        Some(member.syntax().text_range()),
                    ));
                }
            }
            ast::Member::Initializer(init) => {
                let is_static = init.is_static();
                let mut attr = Attr::new(&cx, is_static);
                attr.in_ctor = true;
                attr.init_field = Some(None);
                attr.owner = OwnerDesc::Initializer(if is_static {
                    "static initializer"
                } else {
                    "instance initializer"
                });
                let body = match init.body() {
                    Some(b) => attr.block(&b),
                    None if !sources.options.ecj.active => {
                        for error in init.syntax().children().filter(|n| n.kind() == ERROR) {
                            for stmt in error.children().filter_map(ast::Stmt::cast) {
                                attr.stmt(&stmt);
                            }
                        }
                        attr.flush_type_annotations(0);
                        diagnostics.extend(attr.diags);
                        continue;
                    }
                    None => Block::default(),
                };
                attr.flush_type_annotations(0);
                diagnostics.extend(attr.diags);
                init_order.push(InitEntry {
                    is_static,
                    pos: start(init.syntax()),
                    block: Some(initializers.len()),
                });
                initializers.push(Initializer::Block {
                    is_static,
                    locals: attr.locals,
                    body,
                    pos: start(init.syntax()),
                    frame: attr.frame,
                });
            }
            ast::Member::ClassDecl(_)
            | ast::Member::InterfaceDecl(_)
            | ast::Member::EnumDecl(_)
            | ast::Member::RecordDecl(_)
            | ast::Member::AnnotationTypeDecl(_) => {
                let Some(m) = sources.class_at(sources.classes()[index].file, member.syntax())
                else {
                    continue;
                };
                if !sources.classes()[m].supported {
                    continue;
                }
                let mut outers = vec![cx.level(Vec::new())];
                outers.extend(cx.outers.iter().cloned());
                crate::nested::recompute_instances(sources, m, &mut outers);
                if let Some(a) = attribute_with(model, mt, sources, m, outers) {
                    match sources.options.javac <= 25 {
                        true => entered.extend(a.signature_diagnostics),
                        false => signature.extend(a.signature_diagnostics),
                    }
                    receivers.extend(a.receiver_diagnostics);
                    diagnostics.extend(a.diagnostics);
                    annotate_diagnostics.extend(a.annotate_diagnostics);
                    validate_diagnostics.extend(a.validate_diagnostics);
                    member_units.extend(a.units);
                }
            }
            _ => {}
        }
    }
    diagnostics.extend(functional_errors);
    let first_references = std::cell::OnceCell::new();
    diagnostics.extend(crate::lints::class_lints(
        &cx,
        &|name| {
            let first = first_references.get_or_init(|| {
                let nested = cx.nested.borrow();
                crate::lints::first_references(
                    cx.class,
                    &methods,
                    &initializers,
                    &constant_inits,
                    nested.iter().chain(&member_units),
                )
            });
            first.get(&name).copied()
        },
        members,
        decl_pos,
        &class_node,
    ));
    {
        let mut attr = Attr::new(&cx, false);
        let at = attr.span_at(decl_pos, &class_node);
        attr.lint_dep_ann(
            (ecj || (deprecation != Flags(0)
                && class_node.kind() != merapi_syntax::SyntaxKind::PACKAGE_DECL))
                && crate::enter::javadoc_deprecated(&class_node)
                && crate::enter::deprecation_flags(decl_mods.as_ref()) == 0,
            decl_mods.as_ref(),
            at,
        );
        attr.lint_equals_hashcode(at);
        diagnostics.extend(attr.diags);
    }
    if ecj {
        if sources.options.ecj.api_leak {
            let mut attr = Attr::new(&cx, false);
            attr.ecj_api_leaks(&cx, members);
            diagnostics.extend(attr.diags);
        }
    } else if sources.options.lints & const { crate::lint::category_bit("exports") } != 0 {
        let mut attr = Attr::new(&cx, false);
        attr.lint_exports(&cx, members);
        diagnostics.extend(attr.diags);
    }
    if info.flags.contains(Flags::RECORD) {
        let (ctors, rest): (Vec<MethodUnit>, Vec<MethodUnit>) = std::mem::take(&mut methods)
            .into_iter()
            .partition(|m| matches!(m.kind, MethodKind::Constructor { .. }));
        let (implicit, explicit): (Vec<MethodUnit>, Vec<MethodUnit>) =
            ctors.into_iter().partition(|m| {
                matches!(
                    m.kind,
                    MethodKind::Constructor {
                        generated: true,
                        ..
                    }
                )
            });
        methods = explicit;
        methods.extend(implicit);
        methods.extend(rest);
    }
    for (i, source) in header.methods.iter().enumerate() {
        if crate::records::is_generated(*source)
            && let Some(m) = crate::records::generated_method(&cx, i, start_pos)
        {
            methods.push(m);
        }
    }
    let mut annotations = annotations;
    let mut owners: Vec<(ClassId, Option<crate::annotate::ClassAnnotations>)> = Vec::new();
    let bridges = crate::bridges::bridges(model, &cx.types, sources, cx.class, start_pos);
    methods.reserve_exact(bridges.len() + usize::from(is_enum));
    let inherited: Vec<MemberRef> = bridges
        .iter()
        .map(|(_, target)| *target)
        .filter(|target| target.owner != cx.class)
        .collect();
    for (unit, target) in bridges {
        if target.owner != cx.class {
            let at = match owners.iter().position(|(c, _)| *c == target.owner) {
                Some(i) => i,
                None => {
                    owners.push((
                        target.owner,
                        inherited_annotations(model, mt, sources, target.owner, &inherited),
                    ));
                    owners.len() - 1
                }
            };
            if let Some(m) = owners[at]
                .1
                .as_ref()
                .and_then(|a| a.method(target.name, target.descriptor, decl_pos, false))
            {
                annotations
                    .inherited
                    .push((unit.name, unit.descriptor, m.clone()));
            }
        }
        annotations
            .bridges
            .push((unit.name, unit.descriptor, target));
        methods.push(unit);
    }
    if is_enum {
        methods.push(crate::enums::private_values_method(
            &cx,
            &enum_constants,
            start_pos,
        ));
        let (_, field) = crate::enums::values_init(&cx, start_pos);
        fields.push(field);
    }
    if class_node.kind() == merapi_syntax::SyntaxKind::COMPILATION_UNIT
        && !info.methods.iter().any(|m| {
            m.name.as_str() == "main"
                && !m.flags.contains(Flags::PRIVATE)
                && matches!(m.descriptor.as_str(), "()V" | "([Ljava/lang/String;)V")
        })
        && let Some(member) =
            ast::CompilationUnit::cast(class_node.clone()).and_then(|root| root.members().next())
    {
        let options = &cx.sources.options;
        let unnamed = crate::features::Feature::ImplicitClasses.preview_in(options.javac);
        let name = match &member {
            _ if options.ecj.active || !unnamed => None,
            ast::Member::MethodDecl(md) => md.name(),
            ast::Member::FieldDecl(f) => f.declarators().next().and_then(|d| d.name()),
            _ => None,
        };
        let pos = name.map_or_else(|| start(member.syntax()), |n| n.text_range().start());
        diagnostics.push(match options.ecj.active || !unnamed {
            true => Diagnostic::error(messages::IMPLICIT_CLASS_NO_MAIN)
                .at(Span::new(cx.file, TextRange::empty(pos))),
            false => Diagnostic::error(messages::UNNAMED_CLASS_NO_MAIN).at(node_span(
                cx.file,
                pos,
                member.syntax(),
            )),
        });
    }
    let interfaces = info.interfaces.iter().filter_map(Type::class_id).collect();
    let module = if class_node.kind() == merapi_syntax::SyntaxKind::MODULE_DECL {
        crate::modules::directives(&cx, &class_node, &mut diagnostics).map(Box::new)
    } else {
        None
    };
    let strict_fields = fields
        .iter()
        .any(|f: &FieldUnit| f.flags.contains(Flags::STRICT) && !f.flags.contains(Flags::STATIC));
    let unit = ClassUnit {
        class: cx.class,
        name: info.name,
        flags: unit_flags,
        superclass: info.superclass_id(),
        interfaces,
        fields,
        methods,
        initializers,
        constant_inits,
        pruned_refs: true,
        label_refs: cx.label_refs.take(),
        label_classes: cx.label_classes.take(),
        lower_accesses: Vec::new(),
        moved_updates: Vec::new(),
        switches: Vec::new(),
        init_order,
        uses_assert: cx.uses_assert.get(),
        assertions: None,
        preview: cx.uses_preview.get()
            || cx.sources.scope(model, cx.scope.file_index).uses_preview
            || strict_fields,
        decl_pos,
        start_pos,
        file: cx.file,
        source_file: info
            .source_file
            .unwrap_or_else(|| Symbol::intern("Unknown.java")),
        signature: info
            .generic_signature
            .then(|| Symbol::intern(&model.class_signature(info))),
        nest: crate::ir::Nest {
            early_reads: cx.early_reads.take(),
            ..crate::nested::nest_info(&cx)
        },
        annotations,
        module,
        final_assigns: cx.final_assigns.take(),
        init_return: None,
    };
    if sources.options.javac >= 22 {
        let options = &sources.options;
        let flexible = (!options.ecj.active).then(|| {
            crate::features::Lang::new(
                options.source,
                options.javac,
                options.preview,
                options.force_preview,
            )
        });
        let flexible = flexible
            .filter(|lang| lang.needs_check(crate::features::Feature::FlexibleConstructors));
        diagnostics.extend(crate::check::super_init_calls(
            cx.file,
            &class_node,
            crate::check::implicit_super_last(sources, info.flags),
            flexible,
        ));
    }
    diagnostics.extend(match sources.options.ecj.active {
        true => crate::check::ecj_cyclic_constructors(&cx, &unit),
        false => crate::check::cyclic_constructors(&unit, cx.sources.options.javac),
    });
    let nested = cx.nested.take();
    let mut units = Vec::with_capacity(1 + nested.len() + member_units.len());
    units.push(unit);
    units.extend(nested);
    units.extend(member_units);
    diagnostics.extend(crate::annotate::take_deferred());
    crate::annotate::restore_deferred(outer_deferred);
    let member = sources.classes()[index].kind == crate::enter::NestKind::Member;
    if sources.options.javac <= 25 {
        let tail = diagnostics.split_off(if defers { class_at } else { signature_at });
        diagnostics.append(&mut signature);
        diagnostics.extend(tail);
    }
    signature.append(&mut entered);
    if local && !signature.is_empty() {
        let tail = diagnostics.split_off(signature_at);
        diagnostics.append(&mut signature);
        diagnostics.extend(tail);
    }
    if !member {
        let tail = diagnostics.split_off(receiver_at);
        diagnostics.append(&mut receivers);
        diagnostics.extend(tail);
    }
    diagnostics.extend(safe_varargs);
    if local {
        annotate_diagnostics.append(&mut validate_diagnostics);
        annotate_diagnostics.append(&mut diagnostics);
        diagnostics = annotate_diagnostics;
        annotate_diagnostics = Vec::new();
    }
    Some(Attributed {
        units,
        diagnostics,
        annotate_diagnostics,
        validate_diagnostics,
        signature_diagnostics: signature,
        receiver_diagnostics: receivers,
        find: Vec::new(),
    })
}

fn wildcard_formal_upper(types: &Types<'_>, base: &Type, target: ClassId) -> Option<Type> {
    let mt = types.mt?;
    let ct = match base {
        Type::Class(ct) => ct,
        Type::TypeVar(v) => {
            return types
                .type_var_bounds(*v)
                .iter()
                .find(|b| types.as_super(b, target).is_some())
                .and_then(|b| wildcard_formal_upper(types, b, target));
        }
        Type::Intersection(i) => {
            return i
                .components
                .iter()
                .find(|b| types.as_super(b, target).is_some())
                .and_then(|b| wildcard_formal_upper(types, b, target));
        }
        _ => return None,
    };
    let params = types.type_params(ct.class);
    if params.is_empty() || params.len() != ct.args.len() {
        return None;
    }
    let formal = Type::parameterized(
        ct.class,
        params.iter().map(|&v| Type::TypeVar(v)).collect(),
        None,
    );
    let sup = types.as_super(&formal, target)?;
    let Some(Type::TypeVar(f)) = sup.as_class()?.args.first() else {
        return None;
    };
    let i = params.iter().position(|p| p == f)?;
    matches!(ct.args[i], Type::Wildcard(_)).then(|| mt.type_var_upper(*f))
}

pub(crate) fn mentions_captured(t: &Type) -> bool {
    match t {
        Type::Captured(_) => true,
        Type::Class(c) => {
            c.args.iter().any(mentions_captured) || c.outer.as_ref().is_some_and(mentions_captured)
        }
        Type::Array(c) => mentions_captured(c),
        Type::Wildcard(w) => match &**w {
            merapi_model::Wildcard::Unbounded => false,
            merapi_model::Wildcard::Extends(b) | merapi_model::Wildcard::Super(b) => {
                mentions_captured(b)
            }
        },
        Type::Intersection(i) => i.components.iter().any(mentions_captured),
        _ => false,
    }
}

pub(crate) fn parenthesized_range(node: &SyntaxNode) -> TextRange {
    let mut outer = node.clone();
    while let Some(parent) = outer.parent().filter(|p| p.kind() == PAREN_EXPR) {
        outer = parent;
    }
    crate::unused::trimmed_range(&outer)
}

fn called(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Invoke { .. } | ExprKind::New { .. } | ExprKind::Local(_) => true,
        ExprKind::CheckCast(e) => called(e),
        _ => false,
    }
}

impl Attr<'_, '_> {
    pub fn upward(&self, t: &Type) -> Type {
        if self.syms().ecj
            && let Type::Captured(c) = t
            && matches!(c.upper(), Type::Array(_))
        {
            return self.syms().object_type();
        }
        self.upward_type(t)
    }

    pub(crate) fn inferred_local_type(&self, v: &Expr, t: &Type) -> Type {
        let wild = matches!(t, Type::Class(_)) && !crate::infer::capture_identity(t);
        let mt = self.types().mt.filter(|_| wild && !self.syms().ecj);
        let Some(mt) = mt.filter(|_| !self.uncaptured_operand(v)) else {
            return self.upward(t);
        };
        let captured = mt.capture(t);
        let fresh: Vec<Type> = match (&captured, t) {
            (Type::Class(c), Type::Class(w)) => {
                let pairs = c.args.iter().zip(w.args.iter());
                pairs
                    .filter(|(a, b)| a != b)
                    .map(|(a, _)| a.clone())
                    .collect()
            }
            _ => Vec::new(),
        };
        self.upward(&mt.upward(&captured, &fresh))
    }

    pub(crate) fn upward_type(&self, t: &Type) -> Type {
        self.upward_depth(t, &mut Vec::new())
    }

    fn upward_depth(&self, t: &Type, seen: &mut Vec<u64>) -> Type {
        if !mentions_captured(t) {
            return t.clone();
        }
        match t {
            Type::Captured(c) => {
                if seen.contains(&c.id()) || seen.len() > 64 {
                    return self.syms().object_type();
                }
                seen.push(c.id());
                let u = self.upward_depth(c.upper(), seen);
                seen.pop();
                u
            }
            Type::Array(c) => Type::array(self.upward_depth(c, seen)),
            Type::Intersection(i) => {
                let comps: Vec<Type> = i
                    .components
                    .iter()
                    .map(|c| self.upward_depth(c, seen))
                    .collect();
                Type::Intersection(Arc::new(merapi_model::IntersectionType {
                    components: comps.into_boxed_slice(),
                    all_interfaces: i.all_interfaces,
                }))
            }
            Type::Class(c) => {
                let args: Vec<Type> = c.args.iter().map(|a| self.upward_arg(a, seen)).collect();
                let outer = c.outer.as_ref().map(|o| self.upward_depth(o, seen));
                Type::parameterized(c.class, args, outer)
            }
            other => other.clone(),
        }
    }

    fn upward_arg(&self, a: &Type, seen: &mut Vec<u64>) -> Type {
        if !mentions_captured(a) {
            return a.clone();
        }
        match a {
            Type::Wildcard(w) => match &**w {
                merapi_model::Wildcard::Extends(b) => Type::Wildcard(Arc::new(
                    merapi_model::Wildcard::Extends(self.upward_depth(b, seen)),
                )),
                merapi_model::Wildcard::Super(b) => match self.downward(b) {
                    Some(l) => Type::Wildcard(Arc::new(merapi_model::Wildcard::Super(l))),
                    None => Type::Wildcard(Arc::new(merapi_model::Wildcard::Unbounded)),
                },
                merapi_model::Wildcard::Unbounded => a.clone(),
            },
            Type::Captured(c) if seen.contains(&c.id()) => {
                Type::Wildcard(Arc::new(merapi_model::Wildcard::Unbounded))
            }
            _ => {
                let u = self.upward_depth(a, seen);
                if u != self.syms().object_type() {
                    return Type::Wildcard(Arc::new(merapi_model::Wildcard::Extends(u)));
                }
                if let Type::Captured(c) = a
                    && !matches!(c.lower, Type::Null)
                    && let Some(l) = self.downward(&c.lower)
                {
                    return Type::Wildcard(Arc::new(merapi_model::Wildcard::Super(l)));
                }
                Type::Wildcard(Arc::new(merapi_model::Wildcard::Unbounded))
            }
        }
    }

    fn downward(&self, t: &Type) -> Option<Type> {
        self.downward_depth(t, &mut Vec::new())
    }

    fn downward_depth(&self, t: &Type, seen: &mut Vec<u64>) -> Option<Type> {
        if !mentions_captured(t) {
            return Some(t.clone());
        }
        match t {
            Type::Captured(c) => {
                if seen.contains(&c.id()) || seen.len() > 64 {
                    return None;
                }
                if matches!(c.lower, Type::Null) {
                    return None;
                }
                seen.push(c.id());
                let lower = self.downward_depth(&c.lower, seen);
                seen.pop();
                lower
            }
            Type::Array(c) => self.downward_depth(c, seen).map(Type::array),
            Type::Intersection(i) => {
                let mut comps = Vec::new();
                for c in i.components.iter() {
                    comps.push(self.downward_depth(c, seen)?);
                }
                Some(Type::Intersection(Arc::new(
                    merapi_model::IntersectionType {
                        components: comps.into_boxed_slice(),
                        all_interfaces: i.all_interfaces,
                    },
                )))
            }
            Type::Class(c) => {
                let mut args = Vec::new();
                for a in c.args.iter() {
                    args.push(self.downward_arg(a, seen)?);
                }
                let outer = match &c.outer {
                    Some(o) => Some(self.downward_depth(o, seen)?),
                    None => None,
                };
                Some(Type::parameterized(c.class, args, outer))
            }
            Type::Wildcard(w) => match &**w {
                merapi_model::Wildcard::Unbounded => Some(t.clone()),
                merapi_model::Wildcard::Extends(b) => self
                    .downward_depth(b, seen)
                    .map(|b| Type::Wildcard(Arc::new(merapi_model::Wildcard::Extends(b)))),
                merapi_model::Wildcard::Super(b) => {
                    let bound = self.upward_depth(b, seen);
                    Some(Type::Wildcard(Arc::new(merapi_model::Wildcard::Super(
                        bound,
                    ))))
                }
            },
            _ => Some(t.clone()),
        }
    }

    fn downward_arg(&self, a: &Type, seen: &mut Vec<u64>) -> Option<Type> {
        if !mentions_captured(a) {
            return Some(a.clone());
        }
        match a {
            Type::Wildcard(w) => match &**w {
                merapi_model::Wildcard::Unbounded => Some(a.clone()),
                merapi_model::Wildcard::Extends(b) => self
                    .downward_depth(b, seen)
                    .map(|b| Type::Wildcard(Arc::new(merapi_model::Wildcard::Extends(b)))),
                merapi_model::Wildcard::Super(b) => {
                    let bound = self.upward_depth(b, seen);
                    Some(Type::Wildcard(Arc::new(merapi_model::Wildcard::Super(
                        bound,
                    ))))
                }
            },
            _ => None,
        }
    }
}

fn green_has_ident(g: &rowan::GreenNodeData) -> bool {
    g.children().any(|c| match c {
        rowan::NodeOrToken::Node(n) => green_has_ident(n),
        rowan::NodeOrToken::Token(t) => merapi_syntax::SyntaxKind::from_raw(t.kind().0) == IDENT,
    })
}

fn inner_static_declarations(cx: &ClassCx<'_>, members: &[ast::Member]) -> Vec<Diagnostic> {
    let class = &cx.sources.classes()[cx.index];
    let anonymous = class.kind == crate::enter::NestKind::Anonymous;
    if cx.sources.options.source >= 16
        || class.outer.is_none()
        || (cx.info.flags.contains(Flags::STATIC) && !anonymous)
    {
        return Vec::new();
    }
    let has_static = |m: Option<ast::Modifiers>| m.is_some_and(|m| m.has(STATIC_KW));
    let mut positions = Vec::new();
    let mut ecj = Vec::new();
    for member in members {
        match member {
            ast::Member::FieldDecl(f) if has_static(f.modifiers()) => {
                for d in f.declarators() {
                    let Some(name) = d.name() else {
                        continue;
                    };
                    let constant = cx
                        .info
                        .fields
                        .iter()
                        .position(|x| x.name.as_str() == name.text())
                        .is_some_and(|i| crate::body::field_constant(cx, i).is_some());
                    if !constant {
                        positions.push(name.text_range().start());
                    }
                }
            }
            ast::Member::MethodDecl(m) if has_static(m.modifiers()) => {
                if let Some(name) = m.name() {
                    positions.push(name.text_range().start());
                }
            }
            ast::Member::Initializer(i) if i.is_static() => {
                positions.push(i.syntax().text_range().start());
            }
            ast::Member::InterfaceDecl(_) | ast::Member::AnnotationTypeDecl(_)
                if cx.sources.options.ecj.active =>
            {
                let key = if matches!(member, ast::Member::AnnotationTypeDecl(_)) {
                    messages::ECJ_ANNOTATION_IN_INNER_TYPE
                } else {
                    messages::ECJ_INTERFACE_IN_INNER_TYPE
                };
                if let Some(name) = member
                    .syntax()
                    .children_with_tokens()
                    .filter_map(|e| e.into_token())
                    .find(|t| t.kind() == IDENT)
                {
                    ecj.push(
                        Diagnostic::error(key)
                            .arg(ast::token_name(&name).to_string())
                            .at(Span::new(cx.file, name.text_range())),
                    );
                }
            }
            ast::Member::InterfaceDecl(_) | ast::Member::AnnotationTypeDecl(_) => {
                if let Some(keyword) = member
                    .syntax()
                    .children_with_tokens()
                    .filter_map(|e| e.into_token())
                    .find(|t| t.kind() == INTERFACE_KW)
                {
                    positions.push(keyword.text_range().start());
                }
            }
            _ => {}
        }
    }
    positions
        .into_iter()
        .map(|pos| {
            Diagnostic::error(messages::ICLS_CANT_HAVE_STATIC_DECL)
                .arg(cx.types.class_display(cx.class))
                .at(Span::new(cx.file, merapi_span::TextRange::empty(pos)))
        })
        .chain(ecj)
        .collect()
}

fn anonymous_generic_throwable_context(cx: &ClassCx<'_>) -> bool {
    let mut index = cx.index;
    loop {
        let class = &cx.sources.classes()[index];
        let Ok(info) = cx.model.complete(class.id) else {
            return false;
        };
        if !info.type_params.is_empty() {
            return true;
        }
        let stop = match class.kind {
            crate::enter::NestKind::Top => return false,
            crate::enter::NestKind::Member => info.flags.contains(Flags::STATIC),
            crate::enter::NestKind::Local | crate::enter::NestKind::Anonymous => class.static_ctx,
        };
        if stop {
            return false;
        }
        let outer = match info.nesting {
            merapi_model::Nesting::Member { outer } => outer,
            merapi_model::Nesting::Local { enclosing }
            | merapi_model::Nesting::Anonymous { enclosing } => enclosing,
            merapi_model::Nesting::TopLevel => return false,
        };
        let Some(next) = cx.sources.class_index(outer) else {
            return false;
        };
        index = next;
    }
}

fn reserved_superclass(
    cx: &ClassCx<'_>,
    class_node: &SyntaxNode,
    pos: TextSize,
) -> Option<Diagnostic> {
    let superclass = cx.info.superclass_id()?;
    if superclass == cx.syms.object {
        return None;
    }
    if !crate::enter::is_reserved_superclass(cx.model, superclass) {
        return None;
    }
    let at = node_span(cx.file, pos, class_node);
    if cx.model.class_name(superclass).as_str() == "java/lang/Enum" {
        let declared = cx.info.flags.contains(Flags::ENUM);
        return (!declared).then(|| Diagnostic::error(messages::ENUM_NO_SUBCLASSING).at(at));
    }
    let created = class_node
        .ancestors()
        .take(2)
        .find_map(ast::NewExpr::cast)?;
    let created = created.ty()?;
    let mut below = created.syntax().children();
    if below.any(|n| n.kind() == ANNOTATION) {
        return None;
    }
    Some(
        Diagnostic::error(messages::INVALID_SUPERTYPE_RECORD)
            .arg(cx.types.display(&Type::class(superclass)))
            .at(at),
    )
}

fn generic_throwable(cx: &ClassCx<'_>, class_node: &SyntaxNode) -> Option<Diagnostic> {
    if cx.sources.classes()[cx.index].kind == crate::enter::NestKind::Anonymous {
        if !cx.types.is_subclass(cx.class, cx.types.syms.throwable)
            || !anonymous_generic_throwable_context(cx)
        {
            return None;
        }
        let new_expr = ast::NewExpr::cast(class_node.parent()?)?;
        let ct = new_expr.ty()?;
        if cx.sources.options.ecj.active {
            let syntax = ct.syntax();
            let start = start(syntax);
            let end = syntax
                .children()
                .find(|c| c.kind() == TYPE_ARGUMENTS)
                .map_or_else(|| syntax.text_range().end(), |a| a.text_range().start());
            let base = cx
                .info
                .superclass
                .as_ref()
                .map(|t| cx.types.display(t))
                .unwrap_or_default();
            return Some(
                Diagnostic::error(messages::GENERIC_THROWABLE)
                    .arg(format!("new {base}(){{}}"))
                    .at(Span::new(cx.file, TextRange::new(start, end))),
            );
        }
        let syntax = ct.syntax();
        let pos = syntax
            .children()
            .find(|c| c.kind() == TYPE_ARGUMENTS)
            .map_or_else(|| start(syntax), |a| a.text_range().start());
        return Some(
            Diagnostic::error(messages::GENERIC_THROWABLE).at(node_span(cx.file, pos, syntax)),
        );
    }
    let mt = cx.types.mt?;
    let extends = class_node.children().find(|c| c.kind() == EXTENDS_CLAUSE)?;
    let ty_node = extends.children().find_map(ast::Type::cast)?;
    fn parameterized(t: &Type) -> bool {
        match t {
            Type::Class(c) => !c.args.is_empty() || c.outer.as_ref().is_some_and(parameterized),
            _ => false,
        }
    }
    if !parameterized(&mt.declared_type(cx.class))
        || !cx.types.is_subclass(cx.class, cx.types.syms.throwable)
    {
        return None;
    }
    if cx.sources.options.ecj.active {
        let at = node_span(
            cx.file,
            crate::attr::start(ty_node.syntax()),
            ty_node.syntax(),
        );
        return Some(
            Diagnostic::error(messages::GENERIC_THROWABLE)
                .arg(cx.types.display(&mt.declared_type(cx.class)))
                .at(at),
        );
    }
    let pos = crate::enter::javac_type_pos(ty_node.syntax());
    if cx.sources.options.ecj.active {
        let shown = crate::unused::Short(cx.model).short_type(&cx.types.this_type(cx.class));
        return Some(
            Diagnostic::error(messages::GENERIC_THROWABLE)
                .arg(shown)
                .at(node_span(
                    cx.file,
                    start(ty_node.syntax()),
                    ty_node.syntax(),
                )),
        );
    }
    Some(Diagnostic::error(messages::GENERIC_THROWABLE).at(node_span(cx.file, pos, class_node)))
}

fn receiver_checks(cx: &ClassCx<'_>) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for (member_index, member) in cx.members().iter().enumerate() {
        let (receiver, is_ctor, modifiers) = match member {
            ast::Member::MethodDecl(m) => (
                m.parameters().and_then(|l| l.receiver()),
                false,
                m.modifiers(),
            ),
            ast::Member::ConstructorDecl(c) => (
                c.parameters().and_then(|l| l.receiver()),
                true,
                c.modifiers(),
            ),
            _ => continue,
        };
        let Some(r) = receiver else {
            continue;
        };
        let Some(minfo) = cx
            .header
            .methods
            .iter()
            .position(|m| {
                *m == crate::enter::MethodSource::Declared {
                    member: member_index,
                }
            })
            .and_then(|i| cx.info.methods.get(i))
        else {
            continue;
        };
        let is_static = minfo.flags.contains(Flags::STATIC);
        let mut attr = Attr::new(cx, is_static);
        attr.suppress |= crate::lint::suppressions(modifiers.as_ref());
        if minfo.flags.contains(Flags::DEPRECATED) {
            attr.suppress |= crate::lint::WITHIN_DEPRECATED;
        }
        for v in minfo.type_params.iter() {
            if let Some(info) = cx.model.type_var_info(*v) {
                attr.scope.vars.push((info.name, *v, false));
            }
        }
        attr.check_receiver(&r, is_ctor, is_static);
        diags.extend(attr.diags);
    }
    diags
}

fn enclosing_name_clash(cx: &ClassCx<'_>, node: &SyntaxNode) -> Option<Diagnostic> {
    use crate::enter::{NestKind, type_kind_name};
    let classes = cx.sources.classes();
    let class = &classes[cx.index];
    if class.kind == NestKind::Anonymous {
        return None;
    }
    let mut local = class.kind == NestKind::Local;
    let mut clash = None;
    let mut outer = class.outer;
    while let Some(o) = outer {
        let c = &classes[o];
        local |= matches!(c.kind, NestKind::Local | NestKind::Anonymous);
        if clash.is_none()
            && c.kind != NestKind::Anonymous
            && c.simple_name == class.simple_name
            && c.node.kind != COMPILATION_UNIT
        {
            clash = Some(o);
        }
        outer = c.outer;
    }
    let o = clash.filter(|_| local)?;
    let found = &classes[o];
    let kind = type_kind_name(found.node.kind);
    let shown = cx.types.class_display(found.id);
    let at = node_span(cx.file, cx.sources.class_pos(cx.index), node);
    let clash = |key, args: &[&str]| {
        let d = Diagnostic::error(key).arg(kind).arg(shown.as_str());
        args.iter().fold(d, |d, a| d.arg(*a)).at(at)
    };
    let key = messages::DUPLICATE_NESTED_TYPE;
    let owner = match found.outer {
        Some(owner) => owner,
        None => {
            let package = cx.model.package_name(cx.model.class_package(found.id));
            let package = package.as_str().replace('/', ".");
            let shown = match package.as_str() {
                "" => "unnamed package",
                name => name,
            };
            return Some(clash(key, &["package", shown]));
        }
    };
    let owner_kind = type_kind_name(classes[owner].node.kind);
    let owner_name = cx.types.class_symbol(classes[owner].id);
    if found.kind != NestKind::Local {
        return Some(clash(key, &[owner_kind, &owner_name]));
    }
    let Some(m) = cx.sources.enclosing_method_info(cx.model, o) else {
        let initializer = cx.sources.class_node(o).and_then(|n| {
            n.ancestors()
                .find(|a| matches!(a.kind(), INITIALIZER | FIELD_DECL | CLASS_BODY))
        });
        let is_static = initializer.is_some_and(|i| {
            i.children()
                .find_map(ast::Modifiers::cast)
                .is_some_and(|m| m.has(STATIC_KW))
        });
        let (init, raw) = match is_static {
            true => ("static initializer", "static"),
            false => ("instance initializer", "instance"),
        };
        return Some(clash(
            messages::ALREADY_DEFINED_IN_INITIALIZER,
            &[init, owner_kind, &owner_name, raw],
        ));
    };
    let vars: Vec<Type> = m.type_params.iter().map(|v| Type::TypeVar(*v)).collect();
    let params = cx.types.display_list(&m.params);
    let params = crate::types::method_args(params, m.is_varargs());
    let (kind, name) = match m.is_constructor() {
        true => ("constructor", owner_name),
        false => ("method", m.name.to_string()),
    };
    let prefix = match vars.is_empty() {
        true => String::new(),
        false => format!("<{}>", cx.types.display_list(&vars)),
    };
    let mut d = clash(key, &[kind, &format!("{prefix}{name}({params})")]);
    let mut shown_types = vars;
    shown_types.extend(m.params.iter().cloned());
    d.where_clause = cx.types.where_clause(&shown_types);
    Some(d)
}

fn in_method_scope(modifiers: &SyntaxNode) -> bool {
    use merapi_syntax::SyntaxKind::*;
    let block = modifiers.ancestors().nth(2).filter(|n| n.kind() == BLOCK);
    let owner = block.and_then(|b| b.parent());
    owner.is_some_and(|n| {
        matches!(
            n.kind(),
            METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL | INITIALIZER | LAMBDA_EXPR
        )
    })
}
