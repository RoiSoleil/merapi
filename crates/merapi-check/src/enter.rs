use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use merapi_diag::{Diagnostic, messages as diag_messages};
use merapi_model::RecordComponentInfo;
use merapi_model::{
    ClassId, ClassInfo, ClassSource, EnclosingMethodInfo, Error, ErrorKind, FieldInfo, Flags,
    MethodId, MethodInfo, Model, ModuleId, Nesting, ParameterInfo, PrimitiveType, Result,
    SourceCompleter, Type, TypeContext, TypeVarId, TypeVarInfo, TypeVarOwner, Wildcard,
};
use merapi_span::{FileId, Span, Symbol, TextRange, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::ast::{self, AstNode};
use merapi_syntax::stack::{RED_ZONE, STACK_SEGMENT};
use merapi_syntax::{SyntaxNode, SyntaxToken};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::ir::Const;
use crate::messages;
use crate::types::{Symtab, Types};

static SOURCES_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn clear_thread_caches() {
    CLASS_NODE_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.0 = 0;
        cache.1 = rustc_hash::FxHashMap::default();
    });
}

thread_local! {
    static REENTERED_IMPORTS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static SUPERS: std::cell::RefCell<Vec<(usize, usize)>> = const { std::cell::RefCell::new(Vec::new()) };
    static CLASS_NODE_CACHE: std::cell::RefCell<(u64, rustc_hash::FxHashMap<usize, SyntaxNode>)> =
        std::cell::RefCell::new((0, rustc_hash::FxHashMap::default()));
    static IMPORTS: std::cell::RefCell<Vec<(usize, usize)>> = const { std::cell::RefCell::new(Vec::new()) };
    static STATIC_TYPE_ERROR: std::cell::Cell<Option<ClassId>> = const { std::cell::Cell::new(None) };
    static PRESERVE_UNRESOLVED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static FORCE_PRESERVE_UNRESOLVED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static LENIENT_TYPE_ARGS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static ANON_MODE: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
    static RESOLVE_POS: std::cell::Cell<Option<(usize, u32)>> = const { std::cell::Cell::new(None) };
    static RESOLVE_DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static SUPERTYPE_RAW_ARGS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static SUPERTYPE_STRIP_ARGS: std::cell::Cell<Option<(u32, u32)>> =
        const { std::cell::Cell::new(None) };
    static SUPERTYPE_STATIC_SELECT: std::cell::RefCell<Option<Vec<Diagnostic>>> =
        const { std::cell::RefCell::new(None) };
    static SUPERTYPE_BASE_PASS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static ECJ_THROWS_ARGS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static ECJ_NAMING_ARGS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static ECJ_INVISIBLE_CLASS: std::cell::Cell<Option<ClassId>> = const { std::cell::Cell::new(None) };
}

pub(crate) const ANON_BYPASS: u8 = 1;
pub(crate) const ANON_FORCE: u8 = 2;

pub(crate) fn set_anon_mode(mode: u8) -> u8 {
    ANON_MODE.with(|m| m.replace(mode))
}

pub(crate) fn with_lenient_type_args<R>(f: impl FnOnce() -> R) -> R {
    LENIENT_TYPE_ARGS.with(|d| d.set(d.get() + 1));
    let r = f();
    LENIENT_TYPE_ARGS.with(|d| d.set(d.get().saturating_sub(1)));
    r
}

fn with_ecj_throws_args<R>(f: impl FnOnce() -> R) -> R {
    ECJ_THROWS_ARGS.with(|d| d.set(d.get() + 1));
    let r = f();
    ECJ_THROWS_ARGS.with(|d| d.set(d.get().saturating_sub(1)));
    r
}

struct ResolvePosGuard {
    prev: Option<(usize, u32)>,
    set: bool,
}

impl ResolvePosGuard {
    fn new(file_index: usize, pos: u32) -> Self {
        let depth = RESOLVE_DEPTH.with(|d| {
            let v = d.get();
            d.set(v + 1);
            v
        });
        if depth == 0 {
            let prev = RESOLVE_POS.with(|p| p.replace(Some((file_index, pos))));
            Self { prev, set: true }
        } else {
            Self {
                prev: None,
                set: false,
            }
        }
    }
}

impl Drop for ResolvePosGuard {
    fn drop(&mut self) {
        RESOLVE_DEPTH.with(|d| d.set(d.get().saturating_sub(1)));
        if self.set {
            RESOLVE_POS.with(|p| p.set(self.prev));
        }
    }
}

#[derive(Clone)]
pub(crate) enum AnonClaim {
    Claimed(Vec<merapi_model::SupertypeProblem>),
    Poisoned,
    PoisonedCast,
}

#[derive(Clone)]
pub(crate) struct AnonCreated {
    pub(crate) ty: Type,
    pub(crate) diamond: bool,
}

pub(crate) struct ScopedVar {
    ty: Option<ast::Type>,
    pub(crate) init: Option<ast::Expr>,
}

pub(crate) fn scoped_var_declared(
    ancestors: impl Iterator<Item = SyntaxNode>,
    child: SyntaxNode,
    name: &str,
) -> Option<ScopedVar> {
    let mut child = child;
    for anc in ancestors {
        if matches!(
            anc.kind(),
            CLASS_BODY
                | CLASS_DECL
                | INTERFACE_DECL
                | ENUM_DECL
                | RECORD_DECL
                | COMPILATION_UNIT
                | FIELD_DECL
        ) {
            break;
        }
        if anc.kind() == BLOCK {
            let mut found = None;
            for sib in anc.children() {
                if sib.kind() == child.kind() && sib.text_range() == child.text_range() {
                    break;
                }
                if let Some(decl) = ast::LocalVarDecl::cast(sib) {
                    for d in decl.declarators() {
                        if d.name().is_some_and(|t| ast::token_name(&t) == name) {
                            found = Some(ScopedVar {
                                ty: decl.ty(),
                                init: (d.dims() == 0).then(|| d.initializer()).flatten(),
                            });
                        }
                    }
                }
            }
            if found.is_some() {
                return found;
            }
        }
        if matches!(
            anc.kind(),
            METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL
        ) {
            if let Some(params) = anc.children().find_map(ast::ParameterList::cast) {
                for p in params.params() {
                    if p.name().is_some_and(|t| ast::token_name(&t) == name) {
                        return Some(ScopedVar {
                            ty: p.ty(),
                            init: None,
                        });
                    }
                }
            }
            break;
        }
        if anc.kind() == LAMBDA_EXPR
            && let Some(lambda) = ast::LambdaExpr::cast(anc.clone())
        {
            for p in lambda.parameters() {
                if p.name().is_some_and(|t| ast::token_name(&t) == name) {
                    return Some(ScopedVar {
                        ty: p.ty(),
                        init: None,
                    });
                }
            }
        }
        if anc.kind() == CATCH_CLAUSE
            && let Some(cp) = anc.children().find_map(ast::CatchParameter::cast)
            && cp.name().is_some_and(|t| ast::token_name(&t) == name)
        {
            return Some(ScopedVar {
                ty: cp.types().into_iter().next(),
                init: None,
            });
        }
        child = anc;
    }
    None
}

pub(crate) fn created_type_reusable(model: &Model, ty: &Type) -> bool {
    match ty {
        Type::Primitive(_) => true,
        Type::Class(c) => {
            !is_erroneous_class(model, c.class)
                && c.args.iter().all(|a| created_type_reusable(model, a))
                && c.outer
                    .as_ref()
                    .is_none_or(|o| created_type_reusable(model, o))
        }
        Type::Array(e) => created_type_reusable(model, e),
        Type::TypeVar(v) => model
            .type_var_info(*v)
            .is_some_and(|i| matches!(i.owner, TypeVarOwner::Class(_))),
        Type::Wildcard(w) => match &**w {
            Wildcard::Unbounded => true,
            Wildcard::Extends(b) | Wildcard::Super(b) => created_type_reusable(model, b),
        },
        _ => false,
    }
}

fn mentions_method_type_param(node: &SyntaxNode, ct: &ast::ClassType) -> bool {
    let mut tps = None;
    for anc in node.ancestors().skip(1) {
        if matches!(
            anc.kind(),
            METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL
        ) {
            tps = anc.children().find_map(ast::TypeParameters::cast);
            break;
        }
    }
    let Some(tps) = tps else {
        return false;
    };
    let names: Vec<String> = tps
        .params()
        .filter_map(|p| p.name())
        .map(|t| ast::token_name(&t).to_string())
        .collect();
    !names.is_empty()
        && ct
            .syntax()
            .descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .any(|t| t.kind() == IDENT && names.iter().any(|n| n == t.text()))
}

#[derive(Clone)]
pub struct ParsedFile {
    pub file: FileId,
    pub path: PathBuf,
    pub green: rowan::GreenNode,
    pub module: ModuleId,
}

#[derive(Clone, Copy, Debug)]
pub struct CheckOptions {
    pub major_version: u16,
    pub preview: bool,
    pub force_preview: bool,
    pub source: u32,
    pub compact_diags: bool,
    pub raw_diags: bool,
    pub formatter_simple: bool,
    pub formatter_where: bool,
    pub formatter_unique: bool,
    pub javac: u32,
    pub lints: u64,
    pub record_uses: bool,
    pub ecj: EcjChecks,
    pub exhaustive_details: bool,
    pub find: u8,
    pub warn_on_access: bool,
    pub use_before_decl_warning: bool,
    pub string_concat_inline: bool,
    pub save_parameter_names: bool,
    pub module_version: Option<Symbol>,
    pub explicit_files: usize,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct EcjChecks {
    pub active: bool,
    pub local_hiding: bool,
    pub field_hiding: bool,
    pub special_param_hiding: bool,
    pub type_hiding: bool,
    pub unlikely_collection: bool,
    pub unlikely_equals: bool,
    pub unlikely_strict: bool,
    pub override_interface: bool,
    pub super_invocation: bool,
    pub null_types: bool,
    pub deprecation: bool,
    pub deprecation_everywhere: bool,
    pub unused_type_arguments: bool,
    pub avoidable_generics_only: bool,
    pub unnecessary_type_check: bool,
    pub api_leak: bool,
    pub missing_default: bool,
    pub enum_case_despite_default: bool,
    pub boxing: bool,
    pub unqualified_field: bool,
    pub redundant_type_arguments: bool,
    pub overriding_deprecated: bool,
    pub invalid_docs: crate::ecj_doc_references::InvalidDocs,
}

impl CheckOptions {
    pub fn value_classes(&self) -> bool {
        self.preview && self.javac >= 28 && self.source >= 28
    }
}

type ConstantCell = OnceLock<(Option<Const>, usize)>;

pub struct FileData {
    pub file: FileId,
    pub path: PathBuf,
    pub green: rowan::GreenNode,
    pub module: ModuleId,
    pub package: Symbol,
    pub classes: Vec<usize>,
    pub(crate) deferred_classes: bool,
    has_local_classes: bool,
    scope: OnceLock<FileScope>,
    implicit_class: OnceLock<bool>,
}

#[derive(Default)]
pub struct FileScope {
    pub single: FxHashMap<Symbol, ClassId>,
    conflicting_single: Vec<(Symbol, ClassId)>,
    pub erroneous: Vec<Symbol>,
    pub rejected: Vec<(Symbol, Option<Diagnostic>)>,
    pub on_demand: Vec<Symbol>,
    pub static_single: Vec<(ClassId, Symbol)>,
    pub static_by_name: FxHashMap<Symbol, Vec<ClassId>>,
    pub static_single_at: Vec<Span>,
    pub static_on_demand: Vec<ClassId>,
    pub completed: Vec<ClassId>,
    pub qualifiers: Vec<ClassId>,
    pub star_order: Vec<(bool, usize)>,
    pub module_packages: Vec<(ModuleId, Symbol)>,
    pub(crate) ecj_module_packages: Vec<Vec<(Symbol, bool)>>,
    pub ecj_module_imports: Vec<Option<TextSize>>,
    pub diagnostics: Vec<Diagnostic>,
    pub unobservable_packages: Vec<Diagnostic>,
    pub uses_preview: bool,
    found: parking_lot::RwLock<FxHashMap<Symbol, (u32, ClassId)>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MethodSource {
    Declared { member: usize },
    DefaultConstructor,
    EnumValues,
    EnumValueOf,
    RecordCanonical,
    RecordToString,
    RecordHashCode,
    RecordEquals,
    RecordAccessor { component: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanonicalKind {
    Implicit,
    Compact,
    Explicit,
}

#[derive(Clone, Debug)]
pub struct RecordHeader {
    pub components: Vec<(Symbol, Type, TextSize)>,
    pub canonical: Option<(usize, CanonicalKind)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldSource {
    pub member: usize,
    pub declarator: usize,
}

pub struct Header {
    pub methods: Vec<MethodSource>,
    pub fields: Vec<FieldSource>,
    pub diagnostics: Vec<Diagnostic>,
    pub resolution_ranges: Vec<(usize, usize)>,
    pub where_pending: Vec<(usize, Vec<Type>)>,
    pub unique_pending: Vec<UniquePending>,
    pub duplicates: Vec<(usize, MethodInfo)>,
    pub throws_pending: Vec<(Type, Type, Span)>,
    pub record: Option<RecordHeader>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UniqueClash {
    Varargs,
    Erasure,
    Duplicate,
}

impl UniqueClash {
    fn key(self) -> merapi_diag::MessageKey {
        match self {
            UniqueClash::Varargs => messages::ARRAY_AND_VARARGS,
            UniqueClash::Erasure => messages::NAME_CLASH_SAME_ERASURE,
            UniqueClash::Duplicate => messages::ALREADY_DEFINED_METHOD,
        }
    }
}

pub struct PendingSig {
    pub type_params: Box<[TypeVarId]>,
    pub params: Box<[Type]>,
    pub ret: Type,
    pub varargs: bool,
}

pub struct UniquePending {
    pub diagnostic: usize,
    pub clash: UniqueClash,
    pub location: &'static str,
    pub name: Option<Symbol>,
    pub class: ClassId,
    pub sym: PendingSig,
    pub other: PendingSig,
}

pub struct Supers {
    pub superclass: Option<Type>,
    pub interfaces: Vec<Type>,
    pub diagnostics: Vec<Diagnostic>,
    pub superclass_error: bool,
    pub erroneous_superclass: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NestKind {
    Top,
    Member,
    Local,
    Anonymous,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeRef {
    pub range: TextRange,
    pub kind: merapi_syntax::SyntaxKind,
}

impl NodeRef {
    pub fn of(node: &SyntaxNode) -> NodeRef {
        NodeRef {
            range: node.text_range(),
            kind: node.kind(),
        }
    }

    pub fn find(&self, root: &SyntaxNode) -> Option<SyntaxNode> {
        let start = match root.covering_element(self.range) {
            rowan::NodeOrToken::Node(n) => n,
            rowan::NodeOrToken::Token(t) => t.parent()?,
        };
        start
            .ancestors()
            .find(|n| n.kind() == self.kind && n.text_range() == self.range)
    }
}

#[derive(Clone, Debug)]
pub struct AnonInfo {
    pub superclass: Option<Type>,
    pub interfaces: Vec<Type>,
    pub ctor_params: Vec<Type>,
    pub ctor_throws: Vec<Type>,
    pub varargs: bool,
    pub super_outer: Option<Type>,
    pub super_ctor: Option<crate::ir::MemberRef>,
    pub super_has_outer: bool,
    pub diamond: bool,
}

pub struct SourceClass {
    pub(crate) lowered: u32,
    pub id: ClassId,
    pub file: usize,
    pub node: NodeRef,
    pub simple_name: Symbol,
    pub is_interface: bool,
    pub supported: bool,
    pub kind: NestKind,
    pub outer: Option<usize>,
    pub members: Vec<usize>,
    pub enclosing_member: Option<usize>,
    pub static_ctx: bool,
    pub has_outer_this: bool,
    pub early: bool,
    anon: parking_lot::RwLock<Option<AnonInfo>>,
    permitted: OnceLock<Vec<ClassId>>,
    supers: OnceLock<Supers>,
    inherited: std::sync::atomic::AtomicBool,
    header: OnceLock<Header>,
    constants: OnceLock<Vec<ConstantCell>>,
    class_vars: OnceLock<Vec<(Symbol, TypeVarId)>>,
    syntax_path: OnceLock<Option<Vec<TextRange>>>,
    deprecation: Flags,
    absent_members: parking_lot::RwLock<FxHashSet<Symbol>>,
}

#[derive(Default)]
pub struct EcjIndirect {
    seen: FxHashSet<(FileId, ClassId)>,
    silenced: FxHashSet<ClassId>,
    diagnostics: Vec<Diagnostic>,
    first: FxHashMap<(ClassId, u64), (EcjIndirectOrder, Diagnostic)>,
    resolution_files: FxHashSet<FileId>,
    analysis_files: FxHashSet<FileId>,
}

pub type EcjTypeRefs = FxHashMap<FileId, FxHashMap<TextSize, (TextSize, Type)>>;
pub type EcjConcreteInherited = FxHashMap<ClassId, Vec<(MethodId, Type, Vec<(MethodId, Type)>)>>;
pub type EcjCallTypeArgs =
    FxHashMap<FileId, FxHashMap<TextSize, (ClassId, Symbol, Symbol, Vec<Type>)>>;

pub(crate) type EcjIndirectOrder = (u64, u8, TextSize, u8, String, TextSize);

pub(crate) const ECJ_INDIRECT_RESOLUTION: u8 = 3;
pub(crate) const ECJ_INDIRECT_ANALYSIS: u8 = 4;

pub struct Sources {
    generation: u64,
    pub files: Vec<FileData>,
    classes: OnceLock<Vec<SourceClass>>,
    by_node: OnceLock<FxHashMap<(usize, TextSize, merapi_syntax::SyntaxKind), usize>>,
    by_id: OnceLock<FxHashMap<ClassId, usize>>,
    by_name: OnceLock<FxHashMap<(ModuleId, Symbol), ClassId>>,
    pub(crate) cycles: OnceLock<crate::cycles::Cycles>,
    read_units: OnceLock<Vec<u32>>,
    dangling: OnceLock<crate::deferred::DanglingLints>,
    entered_times: OnceLock<FxHashMap<FileId, usize>>,
    entered_names: OnceLock<FxHashMap<String, usize>>,
    pub(crate) local_children: OnceLock<Vec<Vec<usize>>>,
    pub(crate) completion: OnceLock<crate::todo::Completion>,
    pub constant_reads: merapi_model::ReadCache<(usize, usize), ()>,
    pub deep_constant: std::sync::atomic::AtomicBool,
    pub(crate) ambiguous_overloads: OnceLock<FxHashMap<MethodId, Vec<MethodId>>>,
    pub switch_maps: parking_lot::Mutex<FxHashMap<usize, crate::switchmap::SwitchMaps>>,
    pub uses: parking_lot::Mutex<FxHashSet<crate::unused::Use>>,
    unresolved_names: parking_lot::Mutex<FxHashSet<ClassId>>,
    ecj_header_types: OnceLock<FxHashSet<Type>>,
    pub ecj_diags: parking_lot::Mutex<FxHashMap<(FileId, TextSize, &'static str), Diagnostic>>,
    pub ecj_capture_keys: parking_lot::Mutex<FxHashMap<(usize, u32), FxHashSet<u64>>>,
    pub ecj_indirect: parking_lot::Mutex<EcjIndirect>,
    pub ecj_type_refs: parking_lot::Mutex<EcjTypeRefs>,
    pub ecj_call_targs: parking_lot::Mutex<EcjCallTypeArgs>,
    pub ecj_concrete_inherited: parking_lot::Mutex<EcjConcreteInherited>,
    pub assertion_holders: parking_lot::Mutex<FxHashMap<usize, crate::assertions::AssertionHolder>>,
    deferred_imports: parking_lot::Mutex<FxHashSet<ClassId>>,
    deferred_imports_done: std::sync::atomic::AtomicBool,
    pub module_infos:
        parking_lot::Mutex<FxHashMap<ModuleId, Option<std::sync::Arc<merapi_model::ModuleInfo>>>>,
    pub(crate) bridges: crate::bridges::BridgeCache,
    pub(crate) ecj_cache: crate::ecj_verify::EcjCache,
    pub(crate) anon_claims: parking_lot::Mutex<FxHashMap<usize, AnonClaim>>,
    pub(crate) anon_created: parking_lot::Mutex<FxHashMap<usize, AnonCreated>>,
    pub(crate) anon_supers: parking_lot::Mutex<FxHashMap<usize, ClassId>>,
    pub(crate) anon_type_supers: parking_lot::Mutex<FxHashMap<usize, Type>>,
    pub anon_first_sites: parking_lot::Mutex<FxHashMap<ClassId, (usize, u32)>>,
    pub anon_next: FxHashMap<usize, u32>,
    pub(crate) resolved_calls: parking_lot::Mutex<crate::class_order::Calls>,
    pub probe_binary_dependencies: std::sync::atomic::AtomicBool,
    implicit_classes: bool,
    pub syms: Symtab,
    pub options: CheckOptions,
}

pub struct Entered {
    pub sources: Arc<Sources>,
    pub diagnostics: Vec<Diagnostic>,
}

struct Completer {
    sources: Arc<Sources>,
    index: usize,
}

impl SourceCompleter for Completer {
    fn complete(&self, model: &Model, class: ClassId) -> Result<ClassInfo> {
        let _own = merapi_model::OwnReads::enter(model, self.index);
        self.sources.complete_class(model, self.index, class)
    }

    fn simple_name(&self) -> Option<Symbol> {
        let class = self.sources.classes.get()?.get(self.index)?;
        (!class.simple_name.as_str().is_empty()).then_some(class.simple_name)
    }

    fn member_of(&self) -> Option<ClassId> {
        let classes = self.sources.classes.get()?;
        let class = classes.get(self.index)?;
        let outer = class.outer.filter(|_| class.kind == NestKind::Member)?;
        classes.get(outer).map(|c| c.id)
    }

    fn busy(&self) -> bool {
        self.sources.entering(self.index)
            || self
                .sources
                .classes
                .get()
                .and_then(|classes| classes.get(self.index))
                .is_some_and(|class| {
                    (class.kind == NestKind::Anonymous && class.anon.read().is_none())
                        || self.sources.importing(class.file)
                })
    }
}

pub fn span(file: FileId, start: TextSize, end: TextSize) -> Span {
    Span::new(file, TextRange::new(start, end.max(start)))
}

pub fn node_span(file: FileId, pos: TextSize, node: &SyntaxNode) -> Span {
    span(file, pos, node.text_range().end())
}

pub fn token_span(file: FileId, token: &SyntaxToken) -> Span {
    Span::new(file, token.text_range())
}

pub(crate) fn javac_type_pos(node: &SyntaxNode) -> TextSize {
    match node.kind() {
        ARRAY_TYPE => {
            let mut element = node.clone();
            while element.kind() == ARRAY_TYPE {
                match element.first_child() {
                    Some(child) => element = child,
                    None => break,
                }
            }
            let end = element.text_range().end();
            node.descendants_with_tokens()
                .filter_map(|e| e.into_token())
                .find(|t| t.kind() == L_BRACK && t.text_range().start() >= end)
                .map_or_else(|| crate::attr::start(node), |t| t.text_range().start())
        }
        CLASS_TYPE => match node
            .children_with_tokens()
            .filter(|e| !e.kind().is_trivia())
            .last()
        {
            Some(rowan::NodeOrToken::Node(args)) if args.kind() == TYPE_ARGUMENTS => {
                crate::attr::start(&args)
            }
            _ => crate::lints::type_name_pos(node),
        },
        _ => crate::attr::start(node),
    }
}

pub fn first_token(node: &SyntaxNode, kind: merapi_syntax::SyntaxKind) -> Option<SyntaxToken> {
    node.children_with_tokens()
        .filter_map(|e| e.into_token())
        .find(|t| t.kind() == kind)
}

fn is_class_file_name(name: &str) -> bool {
    let tokens = merapi_syntax::tokenize(name);
    tokens.len() == 1 && tokens.kind(0) == IDENT
}

fn is_exported_to(export: &merapi_model::ExportsInfo, module: Symbol) -> bool {
    export.to.is_empty() || export.to.contains(&module)
}

fn ecj_module_exports(model: &Model, root: ModuleId, to: Symbol) -> Vec<(Symbol, bool)> {
    let mut paths: Vec<(ModuleId, bool)> = Vec::new();
    let mut todo = vec![root];
    while let Some(m) = todo.pop() {
        match paths.iter_mut().find(|(seen, _)| *seen == m) {
            Some((_, true)) => continue,
            Some((_, repeated)) => *repeated = true,
            None => paths.push((m, false)),
        }
        let Ok(Some(info)) = model.module_info(m) else {
            continue;
        };
        let transitive = info
            .requires
            .iter()
            .filter(|r| r.flags.contains(Flags(0x0020)));
        todo.extend(transitive.filter_map(|r| model.module(r.module.as_str())));
    }
    let mut out = Vec::new();
    for (m, repeated) in paths {
        if let Ok(Some(info)) = model.module_info(m) {
            let exported = info.exports.iter().filter(|e| is_exported_to(e, to));
            out.extend(exported.map(|e| (e.package, repeated)));
        }
    }
    out
}

#[cold]
fn ecj_module_type(
    imports: &[Vec<(Symbol, bool)>],
    class_in: impl Fn(Symbol) -> Option<ClassId>,
    used: impl Fn(usize),
) -> Lookup {
    let mut found = None;
    let mut ambiguous = None;
    for (i, packages) in imports.iter().enumerate() {
        let mut first: Option<ClassId> = None;
        let mut clash = None;
        for &(package, repeated) in packages {
            if let Some(c) = class_in(package) {
                clash = clash.or(first.map(|f| (c, f)));
                clash = clash.or(repeated.then_some((c, c)));
                first = first.or(Some(c));
            }
        }
        match (clash, first, found) {
            (Some(clash), _, _) => ambiguous = ambiguous.or(Some(clash)),
            (None, Some(c), Some(prev)) if prev != c => {
                used(i);
                return Lookup::Ambiguous(c, prev);
            }
            (None, Some(c), None) => {
                used(i);
                found = Some(c);
            }
            _ => {}
        }
    }
    match (found, ambiguous) {
        (Some(c), _) => Lookup::Found(c),
        (None, Some((a, b))) => Lookup::Ambiguous(a, b),
        (None, None) => Lookup::NotFound,
    }
}

fn module_exports(model: &Model, root: ModuleId, to: Symbol) -> Vec<(ModuleId, Symbol)> {
    let mut out = Vec::new();
    let mut seen = vec![root];
    let mut todo = vec![root];
    while let Some(m) = todo.pop() {
        let Ok(Some(info)) = model.module_info(m) else {
            continue;
        };
        for e in info.exports.iter() {
            if is_exported_to(e, to) && !out.iter().any(|&(_, p)| p == e.package) {
                out.push((m, e.package));
            }
        }
        for r in info.requires.iter() {
            if r.flags.contains(Flags(0x0020))
                && let Some(dep) = model.module(r.module.as_str())
                && !seen.contains(&dep)
            {
                seen.push(dep);
                todo.push(dep);
            }
        }
    }
    out
}

pub fn not_implemented(file: FileId, node: &SyntaxNode, what: &str) -> Diagnostic {
    Diagnostic::error(diag_messages::NOT_IMPLEMENTED)
        .arg(what)
        .at(node_span(file, node.text_range().start(), node))
}

fn package_of(cu: &ast::CompilationUnit) -> String {
    cu.package()
        .and_then(|p| p.name())
        .map(|n| n.text().replace('.', "/"))
        .unwrap_or_default()
}

pub(crate) fn decl_name(decl: &ast::TypeDecl) -> Option<SyntaxToken> {
    match decl {
        ast::TypeDecl::ClassDecl(d) => d.name(),
        ast::TypeDecl::InterfaceDecl(d) => d.name(),
        ast::TypeDecl::EnumDecl(d) => d.name(),
        ast::TypeDecl::RecordDecl(d) => d.name(),
        ast::TypeDecl::AnnotationTypeDecl(d) => d.name(),
    }
}

pub fn decl_modifiers(decl: &ast::TypeDecl) -> Option<ast::Modifiers> {
    match decl {
        ast::TypeDecl::ClassDecl(d) => d.modifiers(),
        ast::TypeDecl::InterfaceDecl(d) => d.modifiers(),
        ast::TypeDecl::EnumDecl(d) => d.modifiers(),
        ast::TypeDecl::RecordDecl(d) => d.modifiers(),
        ast::TypeDecl::AnnotationTypeDecl(d) => d.modifiers(),
    }
}

fn bound_names(params: &ast::TypeParameters, out: &mut Vec<Vec<String>>) {
    for param in params.params() {
        for bound in param.bounds() {
            type_names(&bound, out);
        }
    }
}

fn decl_base_types(decl: &ast::TypeDecl) -> Vec<ast::Type> {
    let mut out = Vec::new();
    let extends = match decl {
        ast::TypeDecl::ClassDecl(d) => d.extends_clause(),
        ast::TypeDecl::InterfaceDecl(d) => d.extends_clause(),
        ast::TypeDecl::EnumDecl(d) => d.extends_clause(),
        ast::TypeDecl::RecordDecl(d) => d.extends_clause(),
        ast::TypeDecl::AnnotationTypeDecl(d) => d.extends_clause(),
    };
    if let Some(clause) = extends {
        out.extend(clause.types());
    }
    let implements = match decl {
        ast::TypeDecl::ClassDecl(d) => d.implements_clause(),
        ast::TypeDecl::InterfaceDecl(d) => d.implements_clause(),
        ast::TypeDecl::EnumDecl(d) => d.implements_clause(),
        ast::TypeDecl::RecordDecl(d) => d.implements_clause(),
        ast::TypeDecl::AnnotationTypeDecl(d) => d.implements_clause(),
    };
    if let Some(clause) = implements {
        out.extend(clause.types());
    }
    out
}

fn annotation_names(ann: &ast::Annotation, out: &mut Vec<Vec<String>>) {
    if let Some(name) = ann.name() {
        let segments = green_name_texts(name.syntax());
        if segments.len() >= 2 {
            out.push(segments);
        }
    }
}

fn type_names(ty: &ast::Type, out: &mut Vec<Vec<String>>) {
    match ty {
        ast::Type::ClassType(ct) => {
            let segments: Vec<_> = ct.qualified_name().split('.').map(str::to_owned).collect();
            if segments.len() >= 2 {
                out.push(segments);
            }
            if let Some(args) = ct.type_arguments() {
                for arg in args.args() {
                    type_names(&arg, out);
                }
            }
            for ann in ct.annotations() {
                annotation_names(&ann, out);
            }
        }
        ast::Type::ArrayType(a) => {
            if let Some(e) = a.element() {
                type_names(&e, out);
            }
        }
        ast::Type::WildcardType(w) => {
            if let Some(b) = w.bound() {
                type_names(&b, out);
            }
        }
        ast::Type::IntersectionType(i) => {
            for t in i.types() {
                type_names(&t, out);
            }
        }
        ast::Type::UnionType(u) => {
            for t in u.types() {
                type_names(&t, out);
            }
        }
        _ => {}
    }
}

fn callable_names(node: &SyntaxNode, out: &mut Vec<Vec<String>>) {
    let start = out.len();
    let params = node.children().find_map(ast::TypeParameters::cast);
    if let Some(tps) = &params {
        bound_names(tps, out);
    }
    if let Some(ty) = node.children().find_map(ast::Type::cast) {
        type_names(&ty, out);
    }
    if let Some(list) = node.children().find_map(ast::ParameterList::cast) {
        if let Some(receiver) = list.receiver()
            && let Some(ty) = receiver.syntax().children().find_map(ast::Type::cast)
        {
            type_names(&ty, out);
        }
        for p in list.params() {
            if let Some(ty) = p.ty() {
                type_names(&ty, out);
            }
        }
    }
    if let Some(clause) = node.children().find_map(ast::ThrowsClause::cast) {
        for ty in clause.types() {
            type_names(&ty, out);
        }
    }
    if let Some(params) = params {
        let mut local = out.split_off(start);
        local.retain(|name| {
            !params
                .params()
                .filter_map(|p| p.name())
                .any(|t| ast::token_name(&t) == name[0])
        });
        out.extend(local);
    }
}

pub(crate) fn is_reserved_superclass(model: &Model, class: ClassId) -> bool {
    matches!(
        model.class_name(class).as_str(),
        "java/lang/Enum" | "java/lang/Record"
    )
}

pub fn decl_keyword_pos(decl: &ast::TypeDecl) -> TextSize {
    let node = decl.syntax();
    let base = node.text_range().start();
    let green = node.green();
    let mut offset = base;
    let mut keyword = None;
    let mut at = None;
    for child in green.children() {
        if let rowan::NodeOrToken::Token(token) = child {
            let kind = merapi_syntax::SyntaxKind::from_raw(token.kind().0);
            if keyword.is_none() && matches!(kind, CLASS_KW | INTERFACE_KW | ENUM_KW | RECORD_KW) {
                keyword = Some(offset);
            }
            if at.is_none() && kind == AT {
                at = Some(offset);
            }
        }
        offset += child.text_len();
    }
    keyword.or(at).unwrap_or(base)
}

pub fn modifier_flags(mods: Option<&ast::Modifiers>) -> Flags {
    member_modifiers(mods).0
}

#[derive(Clone, Copy, Default)]
pub struct SealedModifiers {
    pub(crate) sealed: bool,
    pub(crate) non_sealed: bool,
}

pub fn member_modifiers(mods: Option<&ast::Modifiers>) -> (Flags, SealedModifiers) {
    let Some(mods) = mods else {
        return (Flags(0), SealedModifiers::default());
    };
    let green = mods.syntax().green();
    let mut flags = 0u32;
    let mut sealed = SealedModifiers::default();
    for child in green.children() {
        if let rowan::NodeOrToken::Token(token) = child {
            let kind = merapi_syntax::SyntaxKind::from_raw(token.kind().0);
            if !kind.is_reserved_keyword() && !kind.is_contextual_keyword() {
                continue;
            }
            flags |= match kind {
                PUBLIC_KW => Flags::PUBLIC.0,
                PRIVATE_KW => Flags::PRIVATE.0,
                PROTECTED_KW => Flags::PROTECTED.0,
                STATIC_KW => Flags::STATIC.0,
                FINAL_KW => Flags::FINAL.0,
                ABSTRACT_KW => Flags::ABSTRACT.0,
                NATIVE_KW => Flags::NATIVE.0,
                SYNCHRONIZED_KW => Flags::SYNCHRONIZED.0,
                TRANSIENT_KW => Flags::TRANSIENT.0,
                VOLATILE_KW => Flags::VOLATILE.0,
                DEFAULT_KW => Flags::DEFAULT.0,
                STRICTFP_KW => Flags::STRICT.0,
                VALUE_KW => Flags::VALUE_CLASS.0,
                SEALED_KW => {
                    sealed.sealed = true;
                    0
                }
                NON_SEALED_KW => {
                    sealed.non_sealed = true;
                    0
                }
                _ => 0,
            };
        }
    }
    (Flags(flags), sealed)
}

const PERMITS_ACCESS_SINCE: u32 = 24;
const PERMITS_SORTED_SINCE: u32 = 21;
const PERMITS_ACCESS_SOURCE: u32 = 19;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ModTarget {
    AnnotationElement,
    TopClass {
        enumeration: bool,
        record: bool,
    },
    MemberClass {
        enumeration: bool,
        record: bool,
        static_ok: bool,
    },
    Field {
        iface: bool,
    },
    Ctor,
    Method {
        iface: bool,
        record: bool,
        value: bool,
    },
    LocalClass {
        enumeration: bool,
        record: bool,
    },
}

const FLAG_NAMES: [(u32, &str); 15] = [
    (Flags::PUBLIC.0, "public"),
    (Flags::PRIVATE.0, "private"),
    (Flags::PROTECTED.0, "protected"),
    (Flags::STATIC.0, "static"),
    (Flags::FINAL.0, "final"),
    (Flags::SYNCHRONIZED.0, "synchronized"),
    (Flags::VOLATILE.0, "volatile"),
    (Flags::TRANSIENT.0, "transient"),
    (Flags::NATIVE.0, "native"),
    (Flags::INTERFACE.0, "interface"),
    (Flags::ABSTRACT.0, "abstract"),
    (Flags::STRICT.0, "strictfp"),
    (Flags::ANNOTATION.0, "annotation"),
    (Flags::DEFAULT.0, "default"),
    (Flags::VALUE_CLASS.0, "value"),
];

pub(crate) fn flag_set(flags: u32) -> String {
    FLAG_NAMES
        .iter()
        .filter(|(f, _)| flags & f != 0)
        .map(|(_, n)| *n)
        .collect::<Vec<_>>()
        .join(",")
}

fn first_flag(flags: u32) -> &'static str {
    FLAG_NAMES
        .iter()
        .find(|(f, _)| flags & f != 0)
        .map(|(_, n)| *n)
        .unwrap_or("")
}

pub fn value_modifier_error(decl: &ast::TypeDecl, at: Span) -> Option<Diagnostic> {
    let mods = decl_modifiers(decl)?;
    if !mods.has(VALUE_KW) {
        return None;
    }
    match decl {
        ast::TypeDecl::EnumDecl(_) => Some(
            Diagnostic::error(messages::MOD_NOT_ALLOWED_HERE)
                .arg("value")
                .at(at),
        ),
        ast::TypeDecl::InterfaceDecl(_) => Some(
            Diagnostic::error(messages::ILLEGAL_COMBINATION_OF_MODIFIERS)
                .arg("value")
                .arg("interface")
                .at(at),
        ),
        ast::TypeDecl::AnnotationTypeDecl(_) => Some(
            Diagnostic::error(messages::ILLEGAL_COMBINATION_OF_MODIFIERS)
                .arg("value")
                .arg("annotation")
                .at(at),
        ),
        _ => None,
    }
}

pub fn value_sealed_error(mods: Option<&ast::Modifiers>, at: Span) -> Option<Diagnostic> {
    let mods = mods?;
    (mods.has(VALUE_KW)
        && !mods.has(ABSTRACT_KW)
        && (mods.has(SEALED_KW) || mods.has(NON_SEALED_KW)))
    .then(|| Diagnostic::error(messages::NON_ABSTRACT_VALUE_CLASS_SEALED).at(at))
}

pub fn strictfp_warning(flags: Flags, at: Span) -> Option<Diagnostic> {
    flags.contains(Flags::STRICT).then(|| {
        Diagnostic::warning(messages::STRICTFP)
            .lint("strictfp")
            .at(at)
    })
}

pub fn strictfp_warnings(
    ecj: bool,
    source: u32,
    mods: Option<&ast::Modifiers>,
    flags: Flags,
    at: Span,
) -> Vec<Diagnostic> {
    if !ecj {
        return strictfp_warning(flags, at).into_iter().collect();
    }
    if source < 17 {
        return Vec::new();
    }
    mods.into_iter()
        .flat_map(|m| m.syntax().children_with_tokens())
        .filter_map(|e| e.into_token())
        .filter(|t| t.kind() == STRICTFP_KW)
        .map(|t| Diagnostic::warning(messages::STRICTFP).at(token_span(at.file, &t)))
        .collect()
}

const ECJ_TYPE_MODIFIERS: u32 = Flags::PUBLIC.0
    | Flags::PROTECTED.0
    | Flags::PRIVATE.0
    | Flags::STATIC.0
    | Flags::FINAL.0
    | Flags::SYNCHRONIZED.0
    | Flags::VOLATILE.0
    | Flags::TRANSIENT.0
    | Flags::NATIVE.0
    | Flags::ABSTRACT.0
    | Flags::STRICT.0;

#[inline]
pub fn check_modifiers(
    target: ModTarget,
    flags: Flags,
    modifiers: SealedModifiers,
    at: Span,
) -> Option<Diagnostic> {
    match modifiers.sealed || modifiers.non_sealed {
        true => check_sealed_modifiers(target, flags, modifiers, at),
        false => check_flags(target, flags, at),
    }
}

#[cold]
fn check_sealed_modifiers(
    target: ModTarget,
    flags: Flags,
    modifiers: SealedModifiers,
    at: Span,
) -> Option<Diagnostic> {
    let SealedModifiers { sealed, non_sealed } = modifiers;
    let found = check_flags(target, flags, at);
    let allowed = matches!(
        target,
        ModTarget::TopClass {
            enumeration: false,
            ..
        } | ModTarget::MemberClass {
            enumeration: false,
            ..
        }
    );
    if !allowed {
        let mut names: Vec<String> = found
            .filter(|d| d.key == messages::MOD_NOT_ALLOWED_HERE)
            .and_then(|d| d.args.first().cloned())
            .into_iter()
            .collect();
        names.extend(sealed.then(|| "sealed".to_string()));
        names.extend(non_sealed.then(|| "non-sealed".to_string()));
        return Some(
            Diagnostic::error(messages::MOD_NOT_ALLOWED_HERE)
                .arg(names.join(","))
                .at(at),
        );
    }
    if found.is_some() {
        return found;
    }
    if flags.contains(Flags::FINAL) {
        return Some(
            Diagnostic::error(messages::ILLEGAL_COMBINATION_OF_MODIFIERS)
                .arg("final")
                .arg(if sealed { "sealed" } else { "non-sealed" })
                .at(at),
        );
    }
    let other = if non_sealed {
        "non-sealed"
    } else if flags.contains(Flags::ANNOTATION) {
        "annotation"
    } else {
        return None;
    };
    sealed.then(|| {
        Diagnostic::error(messages::ILLEGAL_COMBINATION_OF_MODIFIERS)
            .arg("sealed")
            .arg(other)
            .at(at)
    })
}

pub fn check_flags(target: ModTarget, flags: Flags, at: Span) -> Option<Diagnostic> {
    let access = Flags::PUBLIC.0 | Flags::PRIVATE.0 | Flags::PROTECTED.0;
    let f = flags.0;
    let mask = match target {
        ModTarget::TopClass {
            enumeration,
            record,
        } => {
            let mut mask = Flags::PUBLIC.0
                | Flags::FINAL.0
                | Flags::ABSTRACT.0
                | Flags::STRICT.0
                | Flags::INTERFACE.0
                | Flags::VALUE_CLASS.0;
            if enumeration {
                mask &= !(Flags::ABSTRACT.0 | Flags::FINAL.0 | Flags::VALUE_CLASS.0);
            }
            if record {
                mask &= !Flags::ABSTRACT.0;
            }
            mask
        }
        ModTarget::MemberClass {
            enumeration,
            record,
            static_ok,
        } => {
            let mut mask = access
                | if static_ok { Flags::STATIC.0 } else { 0 }
                | Flags::FINAL.0
                | Flags::ABSTRACT.0
                | Flags::STRICT.0
                | Flags::INTERFACE.0
                | Flags::VALUE_CLASS.0;
            if enumeration {
                mask &= !(Flags::ABSTRACT.0 | Flags::FINAL.0 | Flags::VALUE_CLASS.0);
            }
            if record {
                mask &= !Flags::ABSTRACT.0;
            }
            mask
        }
        ModTarget::Field { iface: false } => {
            access | Flags::FINAL.0 | Flags::STATIC.0 | Flags::VOLATILE.0 | Flags::TRANSIENT.0
        }
        ModTarget::Field { iface: true } => Flags::FINAL.0 | Flags::STATIC.0 | Flags::PUBLIC.0,
        ModTarget::Ctor => access,
        ModTarget::LocalClass {
            enumeration,
            record,
        } => {
            let mut mask = Flags::STATIC.0
                | Flags::FINAL.0
                | Flags::ABSTRACT.0
                | Flags::STRICT.0
                | Flags::INTERFACE.0
                | Flags::VALUE_CLASS.0;
            if enumeration {
                mask &= !(Flags::ABSTRACT.0 | Flags::FINAL.0);
            }
            if record {
                mask &= !Flags::ABSTRACT.0;
            }
            mask
        }
        ModTarget::Method {
            iface: false,
            record,
            value,
        } => {
            let synchronized = if value && f & Flags::STATIC.0 == 0 {
                0
            } else {
                Flags::SYNCHRONIZED.0
            };
            access
                | Flags::ABSTRACT.0
                | Flags::STATIC.0
                | if record { 0 } else { Flags::NATIVE.0 }
                | synchronized
                | Flags::FINAL.0
                | Flags::STRICT.0
        }
        ModTarget::AnnotationElement => Flags::ABSTRACT.0 | Flags::PUBLIC.0,
        ModTarget::Method { iface: true, .. } => {
            if f & (Flags::DEFAULT.0 | Flags::STATIC.0 | Flags::PRIVATE.0) != 0 {
                Flags::ABSTRACT.0
                    | Flags::PRIVATE.0
                    | Flags::STATIC.0
                    | Flags::PUBLIC.0
                    | Flags::STRICT.0
                    | Flags::DEFAULT.0
            } else {
                Flags::ABSTRACT.0 | Flags::PUBLIC.0
            }
        }
    };
    let illegal = f & !mask & !Flags::ANNOTATION.0;
    if illegal != 0 {
        return Some(
            Diagnostic::error(messages::MOD_NOT_ALLOWED_HERE)
                .arg(flag_set(illegal))
                .at(at),
        );
    }
    let combined = Flags::ABSTRACT.0
        | Flags::DEFAULT.0
        | Flags::INTERFACE.0
        | Flags::VOLATILE.0
        | Flags::STRICT.0
        | Flags::VALUE_CLASS.0;
    if f & combined == 0 && (f & access).count_ones() < 2 {
        return None;
    }
    let disjoint: [(u32, u32); 8] = [
        (
            Flags::ABSTRACT.0,
            Flags::PRIVATE.0 | Flags::STATIC.0 | Flags::DEFAULT.0,
        ),
        (Flags::STATIC.0 | Flags::PRIVATE.0, Flags::DEFAULT.0),
        (
            Flags::ABSTRACT.0 | Flags::INTERFACE.0,
            Flags::FINAL.0 | Flags::NATIVE.0 | Flags::SYNCHRONIZED.0,
        ),
        (Flags::PUBLIC.0, Flags::PRIVATE.0 | Flags::PROTECTED.0),
        (Flags::PRIVATE.0, Flags::PUBLIC.0 | Flags::PROTECTED.0),
        (Flags::FINAL.0, Flags::VOLATILE.0),
        (Flags::VALUE_CLASS.0, Flags::ANNOTATION.0),
        (Flags::VALUE_CLASS.0, Flags::INTERFACE.0),
    ];
    for (i, (a, b)) in disjoint.iter().enumerate() {
        if i == 0
            && matches!(
                target,
                ModTarget::TopClass { .. }
                    | ModTarget::MemberClass { .. }
                    | ModTarget::LocalClass { .. }
            )
        {
            continue;
        }
        if f & a != 0 && f & b != 0 {
            return Some(
                Diagnostic::error(messages::ILLEGAL_COMBINATION_OF_MODIFIERS)
                    .arg(first_flag(f & a))
                    .arg(first_flag(f & b))
                    .at(at),
            );
        }
    }
    if !matches!(
        target,
        ModTarget::TopClass { .. } | ModTarget::MemberClass { .. } | ModTarget::LocalClass { .. }
    ) && f & (Flags::ABSTRACT.0 | Flags::NATIVE.0) != 0
        && f & Flags::STRICT.0 != 0
    {
        return Some(
            Diagnostic::error(messages::ILLEGAL_COMBINATION_OF_MODIFIERS)
                .arg(first_flag(f & (Flags::ABSTRACT.0 | Flags::NATIVE.0)))
                .arg("strictfp")
                .at(at),
        );
    }
    None
}

pub(crate) fn ecj_method_replacement(iface: bool, element: bool, raw: Flags) -> bool {
    if element {
        return false;
    }
    if iface {
        return true;
    }
    let f = raw.0;
    let abstract_bad = f & Flags::ABSTRACT.0 != 0
        && (f
            & (Flags::PRIVATE.0
                | Flags::STATIC.0
                | Flags::FINAL.0
                | Flags::SYNCHRONIZED.0
                | Flags::NATIVE.0
                | Flags::STRICT.0
                | Flags::TRANSIENT.0
                | Flags::VOLATILE.0
                | Flags::DEFAULT.0
                | Flags::INTERFACE.0)
            != 0
            || {
                let access = f & (Flags::PUBLIC.0 | Flags::PRIVATE.0 | Flags::PROTECTED.0);
                access.count_ones() > 1
            });
    let native_strict = f & Flags::NATIVE.0 != 0 && f & Flags::STRICT.0 != 0;
    abstract_bad || native_strict
}

pub(crate) fn ecj_ctor_replacement(is_enum: bool, raw: Flags) -> bool {
    if is_enum {
        return raw.0 & !Flags::PRIVATE.0 != 0;
    }
    let access = raw.0 & (Flags::PUBLIC.0 | Flags::PRIVATE.0 | Flags::PROTECTED.0);
    raw.0 & !(Flags::PUBLIC.0 | Flags::PRIVATE.0 | Flags::PROTECTED.0) != 0
        || access.count_ones() > 1
}

struct Pending {
    internal: String,
    span: Span,
    name_span: Span,
    duplicate: bool,
    diag_at: usize,
}

#[derive(Clone, Copy)]
struct SeenClass {
    kind_name: &'static str,
    simple: Symbol,
    member_owner: Option<Symbol>,
}

#[derive(Clone, Copy)]
struct PackageInfoMeta {
    annotated: bool,
    warning: Span,
    annotation: Option<Span>,
}

#[derive(Clone, Copy)]
struct PackageInfoState {
    annotated: bool,
    index: usize,
}

#[derive(Clone, Copy)]
pub(crate) struct Place {
    encl: usize,
    encl_name: Symbol,
    member: Option<usize>,
    static_ctx: bool,
}

struct Discover<'a> {
    object: ClassId,
    file_index: usize,
    file: FileId,
    classes: Vec<SourceClass>,
    pending: Vec<Pending>,
    base: usize,
    seen: FxHashMap<(ModuleId, Symbol), SeenClass>,
    reserved: &'a FxHashSet<(ModuleId, Symbol)>,
    module: ModuleId,
    counters: FxHashMap<(Symbol, Symbol), u32>,
    diagnostics: &'a mut Vec<Diagnostic>,
    local_static_errors: Vec<Span>,
    early: bool,
    value_classes: bool,
    late_super: bool,
    source: u32,
    lowered: Vec<usize>,
    ecj: bool,
    defers_lints: bool,
    raw: bool,
    deferred: bool,
    order: Option<crate::class_order::Order>,
}

pub(crate) fn type_kind_name(kind: merapi_syntax::SyntaxKind) -> &'static str {
    match kind {
        INTERFACE_DECL => "interface",
        ENUM_DECL => "enum",
        RECORD_DECL => "record",
        _ => "class",
    }
}

pub(crate) fn guarded<R>(f: impl FnOnce() -> R) -> R {
    stacker::maybe_grow(RED_ZONE, STACK_SEGMENT, f)
}

fn declares_class(node: &rowan::GreenNodeData) -> bool {
    node.children().any(|child| match child {
        rowan::NodeOrToken::Node(n) => {
            let kind = merapi_syntax::SyntaxKind::from_raw(n.kind().0);
            class_decl_kind(kind) || kind == CLASS_BODY || guarded(|| declares_class(n))
        }
        rowan::NodeOrToken::Token(_) => false,
    })
}

pub fn class_decl_kind(kind: merapi_syntax::SyntaxKind) -> bool {
    matches!(
        kind,
        CLASS_DECL | INTERFACE_DECL | ENUM_DECL | RECORD_DECL | ANNOTATION_TYPE_DECL
    )
}

fn decl_name_of(node: &SyntaxNode) -> Option<SyntaxToken> {
    ast::TypeDecl::cast(node.clone()).and_then(|d| decl_name(&d))
}

pub fn declared_static(node: &SyntaxNode) -> bool {
    implicitly_static(node.kind())
        || ast::has_modifier(node, STATIC_KW)
        || class_decl_kind(node.kind())
            && node
                .parent()
                .and_then(|b| b.parent())
                .is_some_and(|c| matches!(c.kind(), INTERFACE_DECL | ANNOTATION_TYPE_DECL))
}

pub fn implicitly_static(kind: merapi_syntax::SyntaxKind) -> bool {
    matches!(
        kind,
        INTERFACE_DECL | ENUM_DECL | RECORD_DECL | ANNOTATION_TYPE_DECL
    )
}

impl Discover<'_> {
    fn javac_full_name(&self, k: usize) -> String {
        let class = &self.classes[k];
        match class.kind {
            NestKind::Local => class.simple_name.to_string(),
            NestKind::Anonymous => String::new(),
            NestKind::Member => {
                let prefix = class
                    .outer
                    .and_then(|o| o.checked_sub(self.base))
                    .filter(|&o| o < k)
                    .map(|o| self.javac_full_name(o))
                    .unwrap_or_default();
                if prefix.is_empty() {
                    class.simple_name.to_string()
                } else {
                    format!("{prefix}.{}", class.simple_name)
                }
            }
            NestKind::Top => self.pending[k].internal.replace('/', "."),
        }
    }

    fn javac_inner_name(&self, k: usize) -> String {
        if self.raw {
            return self.javac_symbol_name(k);
        }
        let class = &self.classes[k];
        if class.kind == NestKind::Anonymous {
            let name = self.pending[k].internal.replace('/', ".");
            return format!("<anonymous {name}>");
        }
        let outer = class.outer.and_then(|o| o.checked_sub(self.base));
        match outer.filter(|_| class.has_outer_this) {
            Some(o) => format!("{}.{}", self.javac_inner_name(o), class.simple_name),
            None => class.simple_name.to_string(),
        }
    }

    fn javac_symbol_name(&self, k: usize) -> String {
        if self.classes[k].kind == NestKind::Anonymous {
            format!(
                "compiler.misc.anonymous.class: {}",
                self.pending[k].internal.replace('/', ".")
            )
        } else {
            self.javac_full_name(k)
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn class(
        &mut self,
        node: &SyntaxNode,
        kind: NestKind,
        outer: Option<usize>,
        internal: String,
        simple: String,
        static_ctx: bool,
        enclosing_member: Option<usize>,
        outer_is_interface: bool,
    ) -> usize {
        let decl = ast::TypeDecl::cast(node.clone());
        let mods = decl.as_ref().and_then(decl_modifiers);
        let (flags, sealed) = member_modifiers(mods.as_ref());
        let pos = match &decl {
            Some(d) => decl_keyword_pos(d),
            None => node.text_range().start(),
        };
        let decl_span = node_span(self.file, pos, node);
        let is_interface = matches!(
            node.kind(),
            INTERFACE_DECL | ANNOTATION_TYPE_DECL | PACKAGE_DECL | MODULE_DECL
        );
        if kind == NestKind::Member && decl.is_some() {
            let mut checked = flags.0;
            if is_interface {
                checked |= Flags::INTERFACE.0;
            }
            if node.kind() == ANNOTATION_TYPE_DECL {
                checked |= Flags::ANNOTATION.0;
            }
            if outer_is_interface {
                checked |= Flags::PUBLIC.0 | Flags::STATIC.0;
            }
            let in_inner = self.source < 16
                && outer
                    .and_then(|o| o.checked_sub(self.base))
                    .and_then(|o| self.classes.get(o))
                    .is_some_and(|c| match c.kind {
                        NestKind::Top => false,
                        NestKind::Member => c.has_outer_this,
                        NestKind::Local | NestKind::Anonymous => true,
                    })
                && !outer_is_interface;
            if in_inner && matches!(node.kind(), ENUM_DECL | RECORD_DECL) {
                if !self.ecj && self.inside_local(outer) {
                    self.local_static_errors.push(decl_span);
                } else {
                    self.diagnostics.push(
                        Diagnostic::error(
                            messages::STATIC_DECLARATION_NOT_ALLOWED_IN_INNER_CLASSES,
                        )
                        .at(decl_span),
                    );
                }
            }
            let target = ModTarget::MemberClass {
                enumeration: node.kind() == ENUM_DECL,
                record: node.kind() == RECORD_DECL,
                static_ok: !in_inner,
            };
            if self.ecj || !self.defers_lints {
                self.diagnostics.extend(strictfp_warnings(
                    self.ecj,
                    self.source,
                    mods.as_ref(),
                    flags,
                    decl_span,
                ));
            }
            self.diagnostics
                .extend(value_sealed_error(mods.as_ref(), decl_span));
            if !self.ecj {
                self.diagnostics
                    .extend(check_modifiers(target, Flags(checked), sealed, decl_span));
            } else {
                let explicit_static = flags.contains(Flags::STATIC);
                let rest = checked & !ECJ_TYPE_MODIFIERS;
                if in_inner
                    && explicit_static
                    && node.kind() == CLASS_DECL
                    && let Some(name) = decl.as_ref().and_then(decl_name)
                {
                    self.diagnostics.push(
                        Diagnostic::error(messages::ECJ_ILLEGAL_STATIC_MEMBER_TYPE)
                            .arg(ast::token_name(&name).to_string())
                            .at(Span::new(self.file, name.text_range())),
                    );
                }
                self.diagnostics
                    .extend(check_flags(target, Flags(rest), decl_span));
            }
        }
        if kind == NestKind::Local
            && let Some(d) = &decl
        {
            self.diagnostics.extend(value_modifier_error(d, decl_span));
        }
        let early = self.early && matches!(kind, NestKind::Local | NestKind::Anonymous);
        let early_outer = !early
            || outer
                .and_then(|o| o.checked_sub(self.base))
                .and_then(|o| self.classes.get(o))
                .is_some_and(|c| c.has_outer_this);
        let has_outer_this = match kind {
            NestKind::Top => false,
            NestKind::Member => {
                !flags.contains(Flags::STATIC)
                    && !implicitly_static(node.kind())
                    && !outer_is_interface
            }
            NestKind::Local => !static_ctx && !implicitly_static(node.kind()) && early_outer,
            NestKind::Anonymous => !static_ctx && early_outer,
        };
        let in_static_ctx = match kind {
            NestKind::Local => static_ctx || implicitly_static(node.kind()),
            NestKind::Anonymous => static_ctx,
            NestKind::Top | NestKind::Member => !has_outer_this,
        };
        let local_annotation = node.kind() == ANNOTATION_TYPE_DECL
            && (kind == NestKind::Local || self.inside_local(outer));
        if local_annotation && kind != NestKind::Local {
            if self.ecj {
                if let Some(name) =
                    ast::TypeDecl::cast(node.clone()).and_then(|d| crate::enter::decl_name(&d))
                {
                    self.diagnostics.push(
                        Diagnostic::error(messages::ECJ_ANNOTATION_IN_INNER_TYPE)
                            .arg(ast::token_name(&name).to_string())
                            .at(Span::new(self.file, name.text_range())),
                    );
                }
            } else {
                self.diagnostics.push(
                    Diagnostic::error(messages::ANNOTATION_DECL_NOT_ALLOWED_HERE).at(decl_span),
                );
            }
        }
        let supported = !local_annotation
            && matches!(
                node.kind(),
                CLASS_DECL
                    | INTERFACE_DECL
                    | CLASS_BODY
                    | ENUM_DECL
                    | RECORD_DECL
                    | ANNOTATION_TYPE_DECL
                    | PACKAGE_DECL
                    | MODULE_DECL
                    | COMPILATION_UNIT
            );
        let index = self.base + self.classes.len();
        let key = Symbol::intern(&internal);
        let kind_name = type_kind_name(node.kind());
        let simple_symbol = Symbol::intern(&simple);
        let member_owner = if kind == NestKind::Member {
            outer
                .and_then(|o| o.checked_sub(self.base))
                .and_then(|o| self.pending.get(o))
                .map(|p| Symbol::intern(&p.internal))
        } else {
            None
        };
        let reserved = !self.ecj
            && !self.reserved.is_empty()
            && self.reserved.contains(&(self.module, key))
            && (matches!(kind, NestKind::Local | NestKind::Anonymous) || self.inside_local(outer));
        let existing = if reserved {
            None
        } else {
            match self.seen.entry((self.module, key)) {
                std::collections::hash_map::Entry::Occupied(e) => Some(*e.get()),
                std::collections::hash_map::Entry::Vacant(e) => {
                    e.insert(SeenClass {
                        kind_name,
                        simple: simple_symbol,
                        member_owner,
                    });
                    None
                }
            }
        };
        let existing = if !self.ecj && node.kind() == PACKAGE_DECL {
            None
        } else {
            existing
        };
        let duplicate = reserved || existing.is_some();
        self.classes.push(SourceClass {
            id: self.object,
            file: self.file_index,
            node: NodeRef::of(node),
            simple_name: simple_symbol,
            is_interface,
            supported: supported && !duplicate,
            kind,
            outer,
            members: Vec::new(),
            enclosing_member,
            static_ctx: in_static_ctx,
            has_outer_this,
            early,
            anon: parking_lot::RwLock::new(None),
            permitted: OnceLock::new(),
            supers: OnceLock::new(),
            inherited: Default::default(),
            header: OnceLock::new(),
            constants: OnceLock::new(),
            class_vars: OnceLock::new(),
            syntax_path: OnceLock::new(),
            deprecation: Flags(decl_deprecation(node, mods.as_ref(), self.ecj)),
            absent_members: Default::default(),
            lowered: 0,
        });
        self.lowered.push(index);
        let name_span = decl
            .as_ref()
            .and_then(decl_name)
            .filter(|_| self.ecj)
            .map_or(decl_span, |t| Span::new(self.file, t.text_range()));
        self.pending.push(Pending {
            internal: internal.clone(),
            span: decl_span,
            name_span,
            duplicate,
            diag_at: self.diagnostics.len(),
        });
        if let Some(existing) = existing {
            let outer = outer
                .filter(|_| kind == NestKind::Member)
                .and_then(|o| o.checked_sub(self.base))
                .filter(|&o| o < self.classes.len() && o < self.pending.len());
            let same_binary = !self.ecj
                && kind == NestKind::Member
                && (existing.simple != simple_symbol || existing.member_owner != member_owner);
            let d = if same_binary {
                Diagnostic::error(messages::SAME_BINARY_NAME)
                    .arg(existing.simple.as_str())
                    .arg(simple.as_str())
            } else {
                match outer {
                    Some(o) => {
                        let current = self.classes.len() - 1;
                        Diagnostic::error(messages::DUPLICATE_NESTED_TYPE)
                            .arg(existing.kind_name)
                            .arg(if self.ecj {
                                simple.clone()
                            } else {
                                let name = self.classes[current].simple_name;
                                let same = |c: &SourceClass| {
                                    c.kind == NestKind::Member
                                        && c.simple_name == name
                                        && c.outer == self.classes[current].outer
                                };
                                let first = self.classes.iter().position(same);
                                self.javac_inner_name(first.unwrap_or(current))
                            })
                            .arg(type_kind_name(self.classes[o].node.kind))
                            .arg(self.javac_inner_name(o))
                    }
                    None => Diagnostic::error(messages::DUPLICATE_CLASS).arg(if self.ecj {
                        simple.clone()
                    } else {
                        internal.replace(['/', '$'], ".")
                    }),
                }
            };
            self.diagnostics.push(d.at(name_span));
        } else if reserved {
            self.diagnostics.push(
                Diagnostic::error(messages::DUPLICATE_CLASS)
                    .arg(internal.replace(['/', '$'], "."))
                    .at(name_span),
            );
        }
        if !self.ecj && !duplicate && kind == NestKind::Member {
            let current = self.classes.len() - 1;
            let name = self.classes[current].simple_name;
            let mut enclosing = outer.and_then(|o| o.checked_sub(self.base));
            let mut clash = None;
            while let Some(o) = enclosing {
                let c = &self.classes[o];
                if matches!(c.kind, NestKind::Local | NestKind::Anonymous) {
                    clash = None;
                    break;
                }
                if clash.is_none() && c.simple_name == name && c.node.kind != COMPILATION_UNIT {
                    clash = Some(o);
                }
                enclosing = c.outer.and_then(|o| o.checked_sub(self.base));
            }
            if let Some(o) = clash {
                let owner = self.classes[o].outer.and_then(|o| o.checked_sub(self.base));
                let (kind, location) = match owner {
                    Some(k) => (
                        type_kind_name(self.classes[k].node.kind),
                        self.javac_inner_name(k),
                    ),
                    None => {
                        let full = self.javac_symbol_name(o);
                        let package = full.rsplit_once('.').map(|(p, _)| p.to_string());
                        let unnamed = || "unnamed package".to_string();
                        ("package", package.unwrap_or_else(unnamed))
                    }
                };
                self.diagnostics.push(
                    Diagnostic::error(messages::DUPLICATE_NESTED_TYPE)
                        .arg(type_kind_name(self.classes[o].node.kind))
                        .arg(self.javac_inner_name(o))
                        .arg(kind)
                        .arg(location)
                        .at(name_span),
                );
            }
        }
        let body = if matches!(node.kind(), CLASS_BODY | COMPILATION_UNIT) {
            Some(node.clone())
        } else {
            node.children()
                .find(|c| matches!(c.kind(), CLASS_BODY | ENUM_BODY))
        };
        let Some(body) = body else {
            return index;
        };
        let saved_early = std::mem::replace(&mut self.early, false);
        let late = self.value_classes
            && (node.kind() == RECORD_DECL
                || decl
                    .as_ref()
                    .and_then(decl_modifiers)
                    .is_some_and(|m| m.has(VALUE_KW)));
        let saved_late = std::mem::replace(&mut self.late_super, late);
        guarded(|| self.walk_members(&body, index, &internal, is_interface));
        self.late_super = saved_late;
        self.early = saved_early;
        index
    }

    fn walk_members(
        &mut self,
        body: &SyntaxNode,
        index: usize,
        internal: &str,
        is_interface: bool,
    ) {
        let internal = internal.to_string();
        let mut member_index = 0usize;
        for child in body.children() {
            if child.kind() == ENUM_CONSTANT {
                if self.order.is_some() {
                    let place = Place {
                        encl: index,
                        encl_name: Symbol::intern(&internal),
                        member: None,
                        static_ctx: true,
                    };
                    self.ordered(&child, place, None);
                    continue;
                }
                self.creation(&child, index, &internal, None, true);
                continue;
            }
            let Some(member) = ast::Member::cast(child.clone()) else {
                continue;
            };
            let this_member = member_index;
            member_index += 1;
            if class_decl_kind(child.kind()) {
                let Some(name) = decl_name_of(&child) else {
                    continue;
                };
                let simple = ast::token_name(&name).to_string();
                let member_internal = format!("{internal}${simple}");
                let child_index = self.class(
                    &child,
                    NestKind::Member,
                    Some(index),
                    member_internal,
                    simple,
                    false,
                    None,
                    is_interface,
                );
                self.classes[index - self.base].members.push(child_index);
                continue;
            }
            let member_static = match &member {
                ast::Member::FieldDecl(f) => {
                    is_interface || f.modifiers().is_some_and(|m| m.has(STATIC_KW))
                }
                ast::Member::MethodDecl(m) => m.modifiers().is_some_and(|m| m.has(STATIC_KW)),
                ast::Member::Initializer(i) => i.is_static(),
                _ => false,
            };
            if let ast::Member::ConstructorDecl(c) = &member {
                self.constructor(c, index, &internal, this_member);
                continue;
            }
            let early_init = self.late_super
                && !member_static
                && matches!(
                    member,
                    ast::Member::FieldDecl(_) | ast::Member::CompactConstructorDecl(_)
                );
            let saved_early = std::mem::replace(&mut self.early, early_init);
            self.code(&child, index, &internal, Some(this_member), member_static);
            self.early = saved_early;
        }
    }

    fn constructor(
        &mut self,
        c: &ast::ConstructorDecl,
        index: usize,
        internal: &str,
        member: usize,
    ) {
        let body = c.syntax().children().find(|n| n.kind() == BLOCK);
        let prologue_end = body.as_ref().and_then(|b| {
            b.children().position(|n| {
                matches!(
                    ast::Stmt::cast(n),
                    Some(ast::Stmt::ExprStmt(es)) if matches!(
                        es.expr(),
                        Some(ast::Expr::MethodCall(mc)) if mc.is_constructor_invocation()
                    )
                )
            })
        });
        for child in c.syntax().children() {
            if Some(&child) != body.as_ref() {
                self.code_node(&child, index, internal, Some(member), false);
                continue;
            }
            for (i, stmt) in child.children().enumerate() {
                self.early = match prologue_end {
                    Some(end) => i <= end,
                    None => self.late_super,
                };
                self.code_node(&stmt, index, internal, Some(member), false);
            }
            self.early = false;
        }
    }

    fn inside_local(&self, mut outer: Option<usize>) -> bool {
        while let Some(o) = outer {
            let Some(c) = o.checked_sub(self.base).and_then(|i| self.classes.get(i)) else {
                return false;
            };
            if matches!(c.kind, NestKind::Local | NestKind::Anonymous) {
                return true;
            }
            outer = c.outer;
        }
        false
    }

    fn local_name(&mut self, encl: &str, name: &str) -> String {
        let key = (Symbol::intern(encl), Symbol::intern(name));
        let mut i = self.counters.get(&key).copied().unwrap_or(1);
        loop {
            let candidate = format!("{encl}${i}{name}");
            let probe = (self.module, Symbol::intern(&candidate));
            if !self.seen.contains_key(&probe) && !self.reserved.contains(&probe) {
                self.counters.insert(key, i + 1);
                return candidate;
            }
            i += 1;
        }
    }

    fn code(
        &mut self,
        node: &SyntaxNode,
        encl: usize,
        encl_name: &str,
        member: Option<usize>,
        static_ctx: bool,
    ) {
        for child in node.children() {
            self.code_node(&child, encl, encl_name, member, static_ctx);
        }
    }

    fn code_node(
        &mut self,
        child: &SyntaxNode,
        encl: usize,
        encl_name: &str,
        member: Option<usize>,
        static_ctx: bool,
    ) {
        guarded(|| {
            let child = child.clone();
            let kind = child.kind();
            if !class_decl_kind(kind) && !declares_class(&child.green()) {
                return;
            }
            if self.order.is_some() && !class_decl_kind(kind) {
                let place = Place {
                    encl,
                    encl_name: Symbol::intern(encl_name),
                    member,
                    static_ctx,
                };
                self.ordered(&child, place, None);
                return;
            }
            if class_decl_kind(kind) {
                let Some(name) = decl_name_of(&child) else {
                    return;
                };
                let simple = ast::token_name(&name).to_string();
                let internal = self.local_name(encl_name, &simple);
                self.class(
                    &child,
                    NestKind::Local,
                    Some(encl),
                    internal,
                    simple,
                    static_ctx,
                    member,
                    false,
                );
                return;
            }
            if matches!(kind, METHOD_CALL | NEW_EXPR) {
                self.creation(&child, encl, encl_name, member, static_ctx);
                return;
            }
            self.code(&child, encl, encl_name, member, static_ctx);
        })
    }

    fn creation(
        &mut self,
        node: &SyntaxNode,
        encl: usize,
        encl_name: &str,
        member: Option<usize>,
        static_ctx: bool,
    ) {
        let diamond = node.kind() == NEW_EXPR && is_diamond(node);
        let anonymous = node.children().any(|c| c.kind() == CLASS_BODY);
        let mut parts: Vec<(Attribution, Lowering, SyntaxNode)> = Vec::new();
        for child in node.children() {
            match child.kind() {
                ARG_LIST if !self.ecj => {
                    let parts_of = |arg: SyntaxNode| {
                        let attribution = match is_deferred_arg(&arg) {
                            true if diamond => Attribution::DiamondDeferred,
                            true => Attribution::Deferred,
                            false => Attribution::Argument,
                        };
                        (attribution, Lowering::Argument, arg)
                    };
                    parts.extend(child.children().map(parts_of));
                }
                CLASS_BODY => parts.push((Attribution::Body, Lowering::Body, child)),
                _ if node.kind() == METHOD_CALL && !self.ecj => {
                    parts.push((Attribution::Receiver, Lowering::Rest, child));
                }
                _ => {
                    let lowering = match anonymous {
                        true => Lowering::Outer,
                        false => Lowering::Rest,
                    };
                    parts.push((Attribution::Outer, lowering, child));
                }
            }
        }
        if !self.ecj {
            parts.sort_by_key(|(attribution, ..)| *attribution);
            self.deferred |= parts.iter().any(|(attribution, _, part)| {
                matches!(
                    attribution,
                    Attribution::Deferred | Attribution::DiamondDeferred
                ) && declares_class(&part.green())
            });
        }
        let from = self.lowered.len();
        let mut visited: Vec<(Lowering, u32, Vec<usize>)> = Vec::with_capacity(parts.len());
        for (_, lowering, part) in parts {
            let start = part.text_range().start().into();
            if lowering == Lowering::Body {
                let internal = self.local_name(encl_name, "");
                self.class(
                    &part,
                    NestKind::Anonymous,
                    Some(encl),
                    internal,
                    String::new(),
                    static_ctx,
                    member,
                    false,
                );
            } else {
                self.code_node(&part, encl, encl_name, member, static_ctx);
            }
            let mark = visited
                .iter()
                .map(|(.., classes)| classes.len())
                .sum::<usize>();
            let classes = self.lowered[from + mark..].to_vec();
            if !classes.is_empty() {
                visited.push((lowering, start, classes));
            }
        }
        if !self.ecj && visited.len() > 1 {
            visited.sort_by_key(|(lowering, start, _)| (*lowering, *start));
            self.lowered.truncate(from);
            let classes = visited.into_iter().flat_map(|(.., classes)| classes);
            self.lowered.extend(classes);
        }
    }
}

const SYNTHETIC_CLASSES: usize = 16;

impl Sources {
    pub(crate) fn renumber(
        &self,
        model: &Model,
        file_index: usize,
        calls: FxHashMap<TextRange, crate::class_order::Call>,
    ) -> crate::class_order::Names {
        let mut names = crate::class_order::Names::default();
        let file = &self.files[file_index];
        let name = |c: &SourceClass| model.class_name(c.id);
        let mut reserved = FxHashSet::default();
        for (i, c) in self.classes().iter().enumerate() {
            let module = self.files[c.file].module;
            let explicit = || {
                !matches!(c.kind, NestKind::Local | NestKind::Anonymous) && !self.inside_local(i)
            };
            if module == file.module && (c.file != file_index || explicit()) {
                reserved.insert((module, name(c)));
            }
        }
        let mut diagnostics = Vec::new();
        let mut discover = Discover {
            object: model.object_class(),
            file_index,
            file: file.file,
            classes: Vec::new(),
            pending: Vec::new(),
            base: 0,
            seen: FxHashMap::default(),
            reserved: &reserved,
            module: file.module,
            counters: FxHashMap::default(),
            diagnostics: &mut diagnostics,
            local_static_errors: Vec::new(),
            early: false,
            value_classes: false,
            late_super: false,
            source: self.options.source,
            lowered: Vec::new(),
            ecj: false,
            defers_lints: true,
            raw: false,
            deferred: false,
            order: Some(crate::class_order::Order {
                calls,
                ..Default::default()
            }),
        };
        for &top in &file.classes {
            let class = &self.classes()[top];
            let Some(node) = self.class_node(top).filter(|_| class.supported) else {
                continue;
            };
            let internal = name(class).as_str().to_string();
            let simple = class.simple_name.to_string();
            discover.class(
                &node,
                NestKind::Top,
                None,
                internal,
                simple,
                true,
                None,
                false,
            );
        }
        let mut found = Vec::new();
        for (class, pending) in discover.classes.iter().zip(&discover.pending) {
            let key = (file_index, class.node.range.start(), class.node.kind);
            let Some(old) = self.by_node.get().and_then(|nodes| nodes.get(&key)) else {
                return names;
            };
            let old = name(&self.classes()[*old]);
            found.push((old, Symbol::intern(&pending.internal)));
        }
        let own = self.classes().iter().filter(|c| c.file == file_index);
        if own.count() != found.len() {
            return names;
        }
        let made: FxHashSet<Symbol> = found.iter().map(|(_, new)| *new).collect();
        let entered: FxHashSet<Symbol> = found.iter().map(|(old, _)| *old).collect();
        for &top in &file.classes {
            let outer = name(&self.classes()[top]);
            let key = (outer, Symbol::intern(""));
            let next = discover.counters.get(&key).copied().unwrap_or(1);
            let before = self.anon_next.get(&top).copied().unwrap_or(next);
            let free = |from: u32, used: &FxHashSet<Symbol>| {
                let numbered = (from..).map(|n| Symbol::intern(&format!("{outer}${n}")));
                let free = numbered.filter(|name| {
                    !used.contains(name) && !reserved.contains(&(file.module, *name))
                });
                free.take(SYNTHETIC_CLASSES).collect::<Vec<_>>()
            };
            if next != before {
                found.extend(free(before, &entered).into_iter().zip(free(next, &made)));
            }
        }
        names.extend(found.into_iter().filter(|(old, new)| old != new));
        names
    }
}

impl Discover<'_> {
    fn declare(&mut self, node: &SyntaxNode, place: Place) {
        let encl_name = place.encl_name.as_str();
        let (kind, simple) = match class_decl_kind(node.kind()) {
            true => match decl_name_of(node) {
                Some(name) => (NestKind::Local, ast::token_name(&name).to_string()),
                None => return,
            },
            false => (NestKind::Anonymous, String::new()),
        };
        let internal = self.local_name(encl_name, &simple);
        let Some(order) = self.order.as_mut().filter(|order| !order.repeated) else {
            return;
        };
        let results = std::mem::take(&mut order.results);
        self.class(
            node,
            kind,
            Some(place.encl),
            internal,
            simple,
            place.static_ctx,
            place.member,
            false,
        );
        if let Some(order) = &mut self.order {
            order.results = results;
        }
    }

    fn ordered(&mut self, node: &SyntaxNode, place: Place, context: Option<usize>) {
        guarded(|| self.ordered_inner(node, place, context));
    }

    fn ordered_inner(&mut self, node: &SyntaxNode, place: Place, context: Option<usize>) {
        if class_decl_kind(node.kind()) {
            return self.declare(node, place);
        }
        if !declares_class(&node.green()) {
            return;
        }
        let Some(results) = self.order.as_ref().map(|order| order.results) else {
            return;
        };
        let results_in = |discover: &mut Self, results| {
            if let Some(order) = &mut discover.order {
                order.results = results;
            }
        };
        match node.kind() {
            METHOD_CALL | NEW_EXPR | ENUM_CONSTANT => self.ordered_creation(node, place, context),
            PAREN_EXPR => {
                for child in node.children() {
                    self.ordered(&child, place, context);
                }
            }
            CONDITIONAL_EXPR => {
                for (i, child) in node.children().enumerate() {
                    self.ordered(&child, place, context.filter(|_| i > 0));
                }
            }
            LAMBDA_EXPR => {
                results_in(self, [context, None]);
                for child in node.children() {
                    let result = context.filter(|_| child.kind() != BLOCK);
                    self.ordered(&child, place, result);
                }
                results_in(self, results);
            }
            SWITCH_EXPR => {
                results_in(self, [results[0], context]);
                for child in node.children() {
                    self.ordered(&child, place, None);
                }
                results_in(self, results);
            }
            SWITCH_RULE => {
                for child in node.children() {
                    if child.kind() == EXPR_STMT {
                        for value in child.children() {
                            self.ordered(&value, place, results[1]);
                        }
                    } else {
                        self.ordered(&child, place, None);
                    }
                }
            }
            RETURN_STMT | YIELD_STMT => {
                let result = results[usize::from(node.kind() == YIELD_STMT)];
                for child in node.children() {
                    self.ordered(&child, place, result);
                }
            }
            _ => {
                for child in node.children() {
                    self.ordered(&child, place, None);
                }
            }
        }
    }

    fn ordered_creation(&mut self, node: &SyntaxNode, place: Place, context: Option<usize>) {
        let diamond = node.kind() == NEW_EXPR && is_diamond(node);
        let mut deferred = Vec::new();
        let mut body = None;
        let mut rest = Vec::new();
        for child in node.children() {
            match child.kind() {
                ARG_LIST => {
                    for (i, arg) in child.children().enumerate() {
                        match is_deferred_arg(&arg) {
                            true => deferred.push((i, arg)),
                            false => self.ordered(&arg, place, None),
                        }
                    }
                }
                CLASS_BODY => body = Some(child),
                _ => rest.push(child),
            }
            if node.kind() != METHOD_CALL {
                for child in rest.drain(..) {
                    self.ordered(&child, place, None);
                }
            }
        }
        for child in rest {
            self.ordered(&child, place, None);
        }
        let call = self
            .order
            .as_ref()
            .and_then(|order| order.calls.get(&node.text_range()).cloned())
            .unwrap_or_default();
        if !diamond {
            if let Some(body) = &body {
                self.declare(body, place);
            }
            self.ordered_arguments(&deferred, &call, place, context);
            return;
        }
        self.ordered_arguments(&deferred, &call, place, context);
        let Some(body) = body else {
            return;
        };
        let repeated = self.order.as_ref().is_some_and(|order| order.repeated);
        if repeated {
            return;
        }
        match (context, &mut self.order) {
            (Some(context), Some(order)) => {
                let listener = crate::class_order::Listener::Class {
                    body,
                    arguments: deferred.into_iter().map(|(_, arg)| arg).collect(),
                    place,
                    early: self.early,
                };
                order.contexts[context]
                    .listeners
                    .push((order.formal.clone(), listener));
            }
            _ => {
                let arguments: Vec<SyntaxNode> = deferred.into_iter().map(|(_, a)| a).collect();
                self.declare_inferred(&body, &arguments, place);
            }
        }
    }

    fn declare_inferred(&mut self, body: &SyntaxNode, arguments: &[SyntaxNode], place: Place) {
        self.declare(body, place);
        if let Some(order) = &mut self.order {
            order.repeated = true;
        }
        for argument in arguments {
            self.ordered(argument, place, None);
        }
        if let Some(order) = &mut self.order {
            order.repeated = false;
        }
    }

    fn ordered_arguments(
        &mut self,
        arguments: &[(usize, SyntaxNode)],
        call: &crate::class_order::Call,
        place: Place,
        outer: Option<usize>,
    ) {
        let Some(order) = self.order.as_mut().filter(|_| call.generic) else {
            for (_, argument) in arguments {
                self.ordered(argument, place, None);
            }
            return;
        };
        let context = order.contexts.len();
        order.contexts.push(Default::default());
        let formal = std::mem::take(&mut order.formal);
        for (i, argument) in arguments {
            let parameter = call.parameter(*i);
            let stuck = parameter.map_or(&[][..], |p| p.stuck_on(argument));
            let Some(order) = &mut self.order else {
                return;
            };
            if stuck.is_empty() {
                order.formal = parameter.map(|p| p.linked(argument)).unwrap_or_default();
                self.ordered(argument, place, Some(context));
            } else {
                order.contexts[context]
                    .stuck
                    .push(crate::class_order::Stuck {
                        argument: argument.clone(),
                        variables: stuck.to_vec(),
                        formal: parameter.map(|p| p.linked(argument)).unwrap_or_default(),
                        place,
                        early: self.early,
                    });
            }
        }
        if let Some(order) = &mut self.order {
            order.formal = formal;
        }
        match outer.filter(|_| !call.returned.is_empty()) {
            Some(outer) => {
                if let Some(order) = &mut self.order {
                    let stuck = std::mem::take(&mut order.contexts[context].stuck);
                    let links = std::mem::take(&mut order.contexts[context].links);
                    let listener = crate::class_order::Listener::Context(context);
                    let formal = order.formal.clone();
                    let outer = &mut order.contexts[outer];
                    outer.links.push((formal.clone(), call.returned.clone()));
                    outer.links.extend(links);
                    outer.listeners.push((formal, listener));
                    outer.stuck.extend(stuck);
                }
            }
            None => {
                self.unstick(context);
                self.infer(context, None);
            }
        }
    }

    fn unstick(&mut self, context: usize) {
        let mut solved = Vec::new();
        while let Some(order) = &mut self.order {
            let stuck = &mut order.contexts[context].stuck;
            let Some(first) = stuck.first() else {
                return;
            };
            solved.extend(first.variables.iter().copied());
            order.contexts[context].solve(&mut solved);
            let stuck = &mut order.contexts[context].stuck;
            let ready =
                |s: &crate::class_order::Stuck| s.variables.iter().all(|v| solved.contains(v));
            let (now, later): (Vec<_>, Vec<_>) = std::mem::take(stuck).into_iter().partition(ready);
            *stuck = later;
            self.infer(context, Some(&solved));
            for s in now {
                let early = std::mem::replace(&mut self.early, s.early);
                if let Some(order) = &mut self.order {
                    order.formal = s.formal;
                    order.formal.retain(|v| !solved.contains(v));
                }
                self.ordered(&s.argument, s.place, Some(context));
                self.early = early;
            }
        }
    }

    fn infer(&mut self, context: usize, solved: Option<&[merapi_model::TypeVarId]>) {
        let Some(order) = &mut self.order else {
            return;
        };
        let known = |formal: &[merapi_model::TypeVarId]| {
            solved.is_none_or(|solved| formal.iter().any(|v| solved.contains(v)))
        };
        let listeners = std::mem::take(&mut order.contexts[context].listeners);
        let (now, later): (Vec<_>, Vec<_>) =
            listeners.into_iter().partition(|(formal, _)| known(formal));
        order.contexts[context].listeners = later;
        for (_, listener) in now {
            match listener {
                crate::class_order::Listener::Context(inner) => self.infer(inner, None),
                crate::class_order::Listener::Class {
                    body,
                    arguments,
                    place,
                    early,
                } => {
                    let early = std::mem::replace(&mut self.early, early);
                    self.declare_inferred(&body, &arguments, place);
                    self.early = early;
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Attribution {
    Outer,
    Argument,
    Receiver,
    DiamondDeferred,
    Body,
    Deferred,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Lowering {
    Outer,
    Argument,
    Rest,
    Body,
}

pub(crate) fn is_diamond(creation: &SyntaxNode) -> bool {
    ast::NewExpr::cast(creation.clone())
        .and_then(|n| n.ty()?.type_arguments())
        .is_some_and(|args| args.is_diamond())
}

pub(crate) fn is_deferred_arg(arg: &SyntaxNode) -> bool {
    match arg.kind() {
        LAMBDA_EXPR | METHOD_REF | PAREN_EXPR | CONDITIONAL_EXPR | SWITCH_EXPR => true,
        METHOD_CALL => !arg.children().any(|c| c.kind() == TYPE_ARGUMENTS),
        NEW_EXPR => is_diamond(arg),
        _ => false,
    }
}

pub fn enter(model: &Model, units: Vec<ParsedFile>, options: CheckOptions) -> Entered {
    let mut diagnostics = Vec::new();
    let mut files = Vec::new();
    let mut classes: Vec<SourceClass> = Vec::new();
    let mut seen_global: FxHashMap<(ModuleId, Symbol), SeenClass> = FxHashMap::default();
    let mut pending: Vec<Pending> = Vec::new();
    let mut anon_next: FxHashMap<usize, u32> = FxHashMap::default();
    struct FileEnter {
        local_static_errors: Vec<Span>,
        classes: Vec<SourceClass>,
        pending: Vec<Pending>,
        diagnostics: Vec<Diagnostic>,
        anon_local: Vec<(usize, u32)>,
        file_classes: Vec<usize>,
        package: String,
        deferred: bool,
        package_info: Option<PackageInfoMeta>,
    }
    let discover_file = |file_index: usize,
                         unit: &ParsedFile,
                         seen: FxHashMap<(ModuleId, Symbol), SeenClass>,
                         reserved: &FxHashSet<(ModuleId, Symbol)>|
     -> FileEnter {
        let root = ast::CompilationUnit::cast_root(SyntaxNode::new_root(unit.green.clone()));
        let package = package_of(&root);
        let mut file_classes = Vec::new();
        let mut local_diags: Vec<Diagnostic> = Vec::new();
        let mut discover = Discover {
            object: model.object_class(),
            file_index,
            file: unit.file,
            classes: Vec::new(),
            pending: Vec::new(),
            base: 0,
            seen,
            reserved,
            module: unit.module,
            counters: FxHashMap::default(),
            diagnostics: &mut local_diags,
            local_static_errors: Vec::new(),
            early: false,
            value_classes: options.value_classes(),
            late_super: false,
            source: options.source,
            lowered: Vec::new(),
            ecj: options.ecj.active,
            defers_lints: options.defers_lints(),
            raw: options.raw_diags,
            deferred: false,
            order: None,
        };
        let is_package_info = unit
            .path
            .file_name()
            .is_some_and(|n| n == "package-info.java");
        let package_info = if is_package_info {
            root.package().map(|pd| {
                let warning = pd
                    .name()
                    .map(|n| node_span(unit.file, n.syntax().text_range().start(), n.syntax()))
                    .unwrap_or_else(|| {
                        node_span(unit.file, pd.syntax().text_range().start(), pd.syntax())
                    });
                let annotation = pd
                    .modifiers()
                    .and_then(|m| m.annotations().next())
                    .map(|a| node_span(unit.file, a.syntax().text_range().start(), a.syntax()));
                PackageInfoMeta {
                    annotated: annotation.is_some(),
                    warning,
                    annotation,
                }
            })
        } else {
            None
        };
        if let Some(pd) = root.package() {
            if is_package_info {
                let internal = format!("{package}/package-info");
                let index = discover.class(
                    pd.syntax(),
                    NestKind::Top,
                    None,
                    internal,
                    "package-info".to_string(),
                    true,
                    None,
                    false,
                );
                file_classes.push(index);
            } else if let Some(a) = pd.modifiers().and_then(|m| m.annotations().next()) {
                discover.diagnostics.push(
                    Diagnostic::error(messages::PKG_ANNOTATIONS_SB_IN_PACKAGE_INFO_JAVA).at(
                        node_span(unit.file, a.syntax().text_range().start(), a.syntax()),
                    ),
                );
            }
        }
        let module_decl = root.module().filter(|_| {
            unit.path
                .file_name()
                .is_some_and(|n| n == "module-info.java")
        });
        if let Some(pd) = root.package()
            && !options.ecj.active
        {
            let start = pd
                .syntax()
                .children_with_tokens()
                .find(|e| e.kind() == PACKAGE_KW)
                .map_or(pd.syntax().text_range().start(), |t| t.text_range().start());
            let at = node_span(unit.file, start, pd.syntax());
            if module_decl.is_some() {
                discover
                    .diagnostics
                    .push(Diagnostic::error(messages::NO_PKG_IN_MODULE_INFO).at(at));
            } else if let Some(other) = model.package_in_dependency(unit.module, &package) {
                discover.diagnostics.push(
                    Diagnostic::error(messages::PACKAGE_IN_OTHER_MODULE)
                        .arg(model.module_name(other).to_string())
                        .at(at),
                );
            }
        }
        if let Some(md) = module_decl {
            let index = discover.class(
                md.syntax(),
                NestKind::Top,
                None,
                "module-info".to_string(),
                "module-info".to_string(),
                true,
                None,
                false,
            );
            file_classes.push(index);
        }
        let implicit_created = root.is_implicitly_declared_class()
            && !(options.ecj.active && crate::features::implicit_broken(root.syntax()));
        if options.ecj.active
            && unit.module != merapi_model::ModuleId::UNNAMED
            && root.package().is_none()
            && root.module().is_none()
            && (implicit_created
                || !root.is_implicitly_declared_class()
                    && (root.imports().next().is_some() || root.type_decls().next().is_some()))
        {
            discover.diagnostics.push(
                Diagnostic::error(crate::ecj_messages::UNNAMED_PACKAGE_IN_NAMED_MODULE)
                    .arg(model.module_name(unit.module).to_string())
                    .at(Span::new(
                        unit.file,
                        TextRange::new(TextSize::new(0), TextSize::new(1)),
                    )),
            );
        }
        if implicit_created {
            let stem = unit
                .path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            if let Some(p) = root.package() {
                let pos = p.syntax().text_range().start();
                discover.diagnostics.push(
                    Diagnostic::error(if options.javac == 21 {
                        messages::UNNAMED_CLASS_PACKAGE
                    } else {
                        messages::IMPLICIT_CLASS_PACKAGE
                    })
                    .at(node_span(unit.file, pos, p.syntax())),
                );
            }
            if !options.ecj.active && !is_class_file_name(&stem) {
                let pos = root
                    .members()
                    .next()
                    .map(|m| crate::attr::start(m.syntax()))
                    .unwrap_or_default();
                discover.diagnostics.push(
                    Diagnostic::error(messages::BAD_FILE_NAME)
                        .arg(stem.clone())
                        .at(Span::new(unit.file, TextRange::empty(pos))),
                );
            }
            let index = discover.class(
                root.syntax(),
                NestKind::Top,
                None,
                stem.clone(),
                stem,
                true,
                None,
                false,
            );
            file_classes.push(index);
        }
        for decl in root.type_decls() {
            if implicit_created {
                break;
            }
            let Some(name) = decl_name(&decl) else {
                continue;
            };
            let simple = ast::token_name(&name).to_string();
            let internal = if package.is_empty() {
                simple.clone()
            } else {
                format!("{package}/{simple}")
            };
            let pos = decl_keyword_pos(&decl);
            let decl_span = node_span(unit.file, pos, decl.syntax());
            let mods = decl_modifiers(&decl);
            let (flags, sealed) = member_modifiers(mods.as_ref());
            let checked = match decl {
                ast::TypeDecl::InterfaceDecl(_) => Flags(flags.0 | Flags::INTERFACE.0),
                ast::TypeDecl::AnnotationTypeDecl(_) => {
                    Flags(flags.0 | Flags::INTERFACE.0 | Flags::ANNOTATION.0)
                }
                _ => flags,
            };
            if !options.defers_lints() {
                discover.diagnostics.extend(strictfp_warnings(
                    options.ecj.active,
                    options.source,
                    mods.as_ref(),
                    flags,
                    decl_span,
                ));
            }
            discover
                .diagnostics
                .extend(value_sealed_error(mods.as_ref(), decl_span));
            let target = ModTarget::TopClass {
                enumeration: matches!(decl, ast::TypeDecl::EnumDecl(_)),
                record: matches!(decl, ast::TypeDecl::RecordDecl(_)),
            };
            if !options.ecj.active {
                discover
                    .diagnostics
                    .extend(check_modifiers(target, checked, sealed, decl_span));
            } else {
                discover.diagnostics.extend(check_flags(
                    target,
                    Flags(checked.0 & !ECJ_TYPE_MODIFIERS),
                    decl_span,
                ));
            }
            if flags.contains(Flags::PUBLIC) {
                let stem = unit
                    .path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if stem != simple {
                    let kind = match decl {
                        ast::TypeDecl::InterfaceDecl(_) => "interface",
                        ast::TypeDecl::AnnotationTypeDecl(_) if !options.ecj.active => "interface",
                        ast::TypeDecl::EnumDecl(_) => "enum",
                        ast::TypeDecl::RecordDecl(_) if options.ecj.active => "record",
                        _ => "class",
                    };
                    discover.diagnostics.push(
                        Diagnostic::error(messages::CLASS_PUBLIC_IN_FILE)
                            .arg(kind)
                            .arg(simple.clone())
                            .at(match decl_name(&decl) {
                                Some(name) if options.ecj.active => token_span(unit.file, &name),
                                _ => decl_span,
                            }),
                    );
                }
            }
            let index = discover.class(
                decl.syntax(),
                NestKind::Top,
                None,
                internal,
                simple,
                true,
                None,
                false,
            );
            file_classes.push(index);
        }
        for (rank, &index) in discover.lowered.iter().enumerate() {
            discover.classes[index - discover.base].lowered = rank as u32;
        }
        let mut anon_local: Vec<(usize, u32)> = Vec::new();
        for &top in &file_classes {
            let name = Symbol::intern(&discover.pending[top - discover.base].internal);
            let next = discover
                .counters
                .get(&(name, Symbol::intern("")))
                .copied()
                .unwrap_or(1);
            anon_local.push((top, next));
        }
        let deferred = discover.deferred;
        let classes_local = std::mem::take(&mut discover.classes);
        let pending_local = std::mem::take(&mut discover.pending);
        FileEnter {
            local_static_errors: discover.local_static_errors,
            classes: classes_local,
            pending: pending_local,
            diagnostics: local_diags,
            anon_local,
            file_classes,
            package,
            deferred,
            package_info,
        }
    };
    let no_reserved = FxHashSet::default();
    let results: Vec<FileEnter> = {
        use rayon::prelude::*;
        units
            .par_iter()
            .enumerate()
            .map(|(file_index, unit)| {
                discover_file(file_index, unit, FxHashMap::default(), &no_reserved)
            })
            .collect()
    };
    let local_derived = |classes: &[SourceClass], index: usize| {
        let mut current = Some(index);
        while let Some(i) = current {
            if matches!(classes[i].kind, NestKind::Local | NestKind::Anonymous) {
                return true;
            }
            current = classes[i].outer;
        }
        false
    };
    let mut explicit: FxHashSet<(ModuleId, Symbol)> = FxHashSet::default();
    if !options.ecj.active {
        for (unit, result) in units.iter().zip(&results) {
            for (i, p) in result.pending.iter().enumerate() {
                if !local_derived(&result.classes, i) {
                    explicit.insert((unit.module, Symbol::intern(&p.internal)));
                }
            }
        }
    }
    let mut package_info_seen: FxHashMap<(ModuleId, Symbol), PackageInfoState> =
        FxHashMap::default();
    let mut local_static_errors = Vec::new();
    for ((file_index, unit), mut result) in units.into_iter().enumerate().zip(results) {
        if result
            .pending
            .iter()
            .enumerate()
            .filter(|(i, _)| options.ecj.active || result.classes[*i].node.kind != PACKAGE_DECL)
            .any(|(i, p)| {
                let key = (unit.module, Symbol::intern(&p.internal));
                seen_global.contains_key(&key)
                    || (explicit.contains(&key) && local_derived(&result.classes, i))
            })
        {
            let seen = seen_global.clone();
            result = discover_file(file_index, &unit, seen, &explicit);
        }
        let FileEnter {
            local_static_errors: local_errors,
            classes: mut classes_local,
            pending: mut pending_local,
            diagnostics: local_diags,
            anon_local,
            mut file_classes,
            package,
            deferred,
            package_info,
        } = result;
        local_static_errors.extend(local_errors);
        let base = classes.len();
        let diag_base = diagnostics.len();
        let mut dup_diags: Vec<(usize, Diagnostic)> = Vec::new();
        for local_i in 0..pending_local.len() {
            if pending_local[local_i].duplicate {
                continue;
            }
            let key = (
                unit.module,
                Symbol::intern(&pending_local[local_i].internal),
            );
            let package_decl =
                !options.ecj.active && classes_local[local_i].node.kind == PACKAGE_DECL;
            let class = &classes_local[local_i];
            let member_owner = if class.kind == NestKind::Member {
                class
                    .outer
                    .and_then(|o| pending_local.get(o))
                    .map(|p| Symbol::intern(&p.internal))
            } else {
                None
            };
            let new_class = SeenClass {
                kind_name: type_kind_name(class.node.kind),
                simple: class.simple_name,
                member_owner,
            };
            if let std::collections::hash_map::Entry::Vacant(entry) = seen_global.entry(key) {
                entry.insert(new_class);
                if package_decl {
                    package_info_seen.insert(
                        key,
                        PackageInfoState {
                            annotated: package_info.is_some_and(|m| m.annotated),
                            index: base + local_i,
                        },
                    );
                }
                continue;
            }
            if package_decl {
                let meta = package_info;
                let shown = pending_local[local_i]
                    .internal
                    .strip_suffix("/package-info")
                    .unwrap_or("")
                    .replace('/', ".");
                let diag_at = pending_local[local_i].diag_at;
                let current_index = base + local_i;
                let previous = package_info_seen.get(&key).copied();
                let prev_annotated = previous.is_some_and(|p| p.annotated);
                let current_annotated = meta.is_some_and(|m| m.annotated);
                if let Some(meta) = meta {
                    dup_diags.push((
                        diag_at,
                        Diagnostic::warning(messages::WARN_PKG_INFO_ALREADY_SEEN)
                            .arg(shown.clone())
                            .at(meta.warning),
                    ));
                }
                if prev_annotated
                    && current_annotated
                    && let Some(meta) = meta
                {
                    if let Some(at) = meta.annotation {
                        dup_diags.push((
                            diag_at,
                            Diagnostic::error(messages::ALREADY_ANNOTATED)
                                .arg("package")
                                .arg(shown)
                                .at(at),
                        ));
                    }
                    pending_local[local_i].duplicate = true;
                    classes_local[local_i].supported = false;
                } else if !prev_annotated && current_annotated {
                    if let Some(prev) = previous {
                        pending[prev.index].duplicate = true;
                        classes[prev.index].supported = false;
                    }
                    package_info_seen.insert(
                        key,
                        PackageInfoState {
                            annotated: true,
                            index: current_index,
                        },
                    );
                } else {
                    pending_local[local_i].duplicate = true;
                    classes_local[local_i].supported = false;
                    let state = package_info_seen.entry(key).or_insert(PackageInfoState {
                        annotated: current_annotated,
                        index: current_index,
                    });
                    state.annotated |= current_annotated;
                }
                continue;
            }
            let p = &mut pending_local[local_i];
            p.duplicate = true;
            classes_local[local_i].supported = false;
            dup_diags.push((
                p.diag_at,
                Diagnostic::error(messages::DUPLICATE_CLASS)
                    .arg(if options.ecj.active {
                        classes_local[local_i].simple_name.to_string()
                    } else {
                        p.internal.replace(['/', '$'], ".")
                    })
                    .at(p.name_span),
            ));
        }
        diagnostics.extend(local_diags);
        for (shift, (at, diag)) in dup_diags.into_iter().enumerate() {
            diagnostics.insert(diag_base + at + shift, diag);
        }
        for c in classes_local.iter_mut() {
            if let Some(outer) = &mut c.outer {
                *outer += base;
            }
            for m in &mut c.members {
                *m += base;
            }
        }
        for top in &mut file_classes {
            *top += base;
        }
        for (idx, next) in anon_local {
            anon_next.insert(idx + base, next);
        }
        let has_local_classes = classes_local.iter().any(|c| c.kind == NestKind::Local);
        classes.append(&mut classes_local);
        pending.append(&mut pending_local);
        files.push(FileData {
            file: unit.file,
            path: unit.path,
            green: unit.green,
            module: unit.module,
            package: Symbol::intern(&package),
            classes: file_classes,
            deferred_classes: deferred,
            has_local_classes,
            scope: OnceLock::new(),
            implicit_class: OnceLock::new(),
        });
    }
    for at in local_static_errors {
        diagnostics.push(
            Diagnostic::error(messages::STATIC_DECLARATION_NOT_ALLOWED_IN_INNER_CLASSES).at(at),
        );
    }
    let implicit = |c: &SourceClass| c.kind == NestKind::Top && c.node.kind == COMPILATION_UNIT;
    let implicit_classes = classes.iter().any(implicit);
    let java_base = model.module("java.base");
    let java_base_declared = java_base.is_some_and(|base| {
        files.iter().any(|f| {
            if f.module != base {
                return false;
            }
            let root = ast::CompilationUnit::cast_root(SyntaxNode::new_root(f.green.clone()));
            crate::modules::module_info_from_syntax(&root)
                .is_some_and(|info| info.name.as_str() == "java.base")
        })
    });
    let source_object = if java_base_declared {
        pending.iter().zip(&classes).find_map(|(p, c)| {
            let module = files[c.file].module;
            (p.internal.as_str() == "java/lang/Object"
                && model.module_name(module).as_str() == "java.base")
                .then(|| model.enter_class(module, &p.internal))
        })
    } else {
        None
    };
    let sources = Arc::new(Sources {
        implicit_classes,
        generation: SOURCES_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1,
        files,
        classes: OnceLock::new(),
        by_node: OnceLock::new(),
        by_id: OnceLock::new(),
        by_name: OnceLock::new(),
        cycles: OnceLock::new(),
        read_units: OnceLock::new(),
        dangling: OnceLock::new(),
        entered_times: OnceLock::new(),
        entered_names: OnceLock::new(),
        local_children: OnceLock::new(),
        completion: OnceLock::new(),
        switch_maps: parking_lot::Mutex::new(FxHashMap::default()),
        uses: parking_lot::Mutex::new(FxHashSet::default()),
        unresolved_names: parking_lot::Mutex::new(FxHashSet::default()),
        ecj_header_types: OnceLock::new(),
        ecj_diags: parking_lot::Mutex::new(FxHashMap::default()),
        ecj_capture_keys: parking_lot::Mutex::new(FxHashMap::default()),
        ecj_indirect: parking_lot::Mutex::new(EcjIndirect::default()),
        ecj_type_refs: parking_lot::Mutex::new(FxHashMap::default()),
        ecj_call_targs: parking_lot::Mutex::new(FxHashMap::default()),
        ecj_concrete_inherited: parking_lot::Mutex::new(FxHashMap::default()),
        assertion_holders: parking_lot::Mutex::new(FxHashMap::default()),
        deferred_imports: parking_lot::Mutex::new(FxHashSet::default()),
        deferred_imports_done: std::sync::atomic::AtomicBool::new(false),
        module_infos: parking_lot::Mutex::new(FxHashMap::default()),
        constant_reads: Default::default(),
        deep_constant: Default::default(),
        ambiguous_overloads: OnceLock::new(),
        bridges: crate::bridges::BridgeCache::default(),
        ecj_cache: crate::ecj_verify::EcjCache::default(),
        anon_claims: parking_lot::Mutex::new(FxHashMap::default()),
        anon_created: parking_lot::Mutex::new(FxHashMap::default()),
        anon_supers: parking_lot::Mutex::new(FxHashMap::default()),
        anon_type_supers: parking_lot::Mutex::new(FxHashMap::default()),
        anon_first_sites: parking_lot::Mutex::new(FxHashMap::default()),
        anon_next,
        resolved_calls: Default::default(),
        probe_binary_dependencies: std::sync::atomic::AtomicBool::new(false),
        syms: {
            let mut syms = Symtab::new(model, options.raw_diags, options.javac);
            if let Some(object) = source_object {
                syms.object = object;
            }
            syms.ecj = options.ecj.active;
            syms.where_clauses = options.formatter_where;
            syms.names = !options.ecj.active
                && (!options.raw_diags
                    || options.formatter_simple
                    || options.formatter_where
                    || options.formatter_unique);
            syms
        },
        options,
    });
    let mut kept = Vec::with_capacity(classes.len());
    for (index, (p, mut class)) in pending.into_iter().zip(classes).enumerate() {
        let module = sources.files[class.file].module;
        class.id = model.object_class();
        if p.duplicate {
            kept.push(class);
            continue;
        }
        let completer = Completer {
            sources: sources.clone(),
            index,
        };
        match model.define_class(
            module,
            &p.internal,
            ClassSource::Source(Arc::new(completer)),
        ) {
            Ok(id) => {
                class.id = id;
            }
            Err(_) => {
                diagnostics.push(
                    Diagnostic::error(messages::DUPLICATE_CLASS)
                        .arg(p.internal.replace(['/', '$'], "."))
                        .at(p.span),
                );
                class.supported = false;
            }
        }
        kept.push(class);
    }
    let mut by_node = FxHashMap::default();
    for (i, c) in kept.iter().enumerate() {
        by_node.insert((c.file, c.node.range.start(), c.node.kind), i);
    }
    let _ = sources.by_node.set(by_node);
    let by_id = kept
        .iter()
        .enumerate()
        .filter(|(_, c)| c.supported || c.id != model.object_class())
        .map(|(i, c)| (c.id, i))
        .collect();
    let _ = sources.by_id.set(by_id);
    let _ = sources.classes.set(kept);
    let mut by_name = FxHashMap::default();
    for c in sources.classes().iter().filter(|c| c.kind == NestKind::Top) {
        let file = &sources.files[c.file];
        let full = if file.package.as_str().is_empty() {
            c.simple_name
        } else {
            Symbol::intern(&format!("{}/{}", file.package, c.simple_name))
        };
        let key = (file.module, full);
        if options.ecj.active || !c.supported {
            by_name.entry(key).or_insert(c.id);
        } else {
            by_name.insert(key, c.id);
        }
    }
    let _ = sources.by_name.set(by_name);
    let _ = sources.cycles.set(sources.compute_cycles(model));
    Entered {
        sources,
        diagnostics,
    }
}

impl Sources {
    pub fn classes(&self) -> &[SourceClass] {
        self.classes.get().map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn ecj_warn(&self, d: Diagnostic) {
        if let Some(label) = &d.primary {
            let key = (label.span.file, label.span.range.start(), d.key.code);
            self.ecj_diags.lock().entry(key).or_insert(d);
        }
    }

    pub fn ecj_indirect_report(&self, missing: ClassId, d: Diagnostic) {
        let Some(label) = &d.primary else {
            return;
        };
        let mut state = self.ecj_indirect.lock();
        if state.seen.insert((label.span.file, missing)) {
            state.diagnostics.push(d);
        }
    }

    pub(crate) fn ecj_indirect_report_once(&self, missing: ClassId, d: Diagnostic) {
        let Some(label) = &d.primary else {
            return;
        };
        let mut state = self.ecj_indirect.lock();
        if !state.silenced.contains(&missing) && !state.seen.iter().any(|&(_, c)| c == missing) {
            state.seen.insert((label.span.file, missing));
            state.diagnostics.push(d);
        }
    }

    pub(crate) fn ecj_indirect_silence(&self, missing: ClassId) {
        self.ecj_indirect.lock().silenced.insert(missing);
    }

    pub(crate) fn ecj_indirect_first(
        &self,
        missing: ClassId,
        order: EcjIndirectOrder,
        d: Diagnostic,
    ) {
        let mut state = self.ecj_indirect.lock();
        let key = (missing, order.0);
        match state.first.get(&key) {
            Some((o, _)) if *o <= order => {}
            _ => {
                state.first.insert(key, (order, d));
            }
        }
    }

    pub fn take_ecj_diags(&self) -> Vec<Diagnostic> {
        let mut out: Vec<(_, Diagnostic)> = self.ecj_diags.lock().drain().collect();
        out.sort_by_key(|(k, _)| *k);
        let mut diagnostics: Vec<Diagnostic> = out.into_iter().map(|(_, d)| d).collect();
        let mut state = self.ecj_indirect.lock();
        diagnostics.extend(std::mem::take(&mut state.diagnostics));
        let mut reported: FxHashSet<ClassId> = state.seen.iter().map(|&(_, c)| c).collect();
        reported.extend(state.silenced.iter().copied());
        let mut candidates: Vec<(ClassId, EcjIndirectOrder, Diagnostic)> = state
            .first
            .drain()
            .filter(|((c, _), _)| !reported.contains(c))
            .map(|((c, _), (order, d))| (c, order, d))
            .collect();
        candidates.sort_by(|(_, a, x), (_, b, y)| a.cmp(b).then_with(|| x.args.cmp(&y.args)));
        let mut taken = FxHashSet::default();
        let mut aborted = FxHashSet::default();
        let mut first = Vec::new();
        for (missing, order, d) in candidates {
            if order.1 == ECJ_INDIRECT_ANALYSIS && aborted.contains(&order.0) {
                continue;
            }
            if !taken.insert(missing) {
                continue;
            }
            if let Some(label) = &d.primary {
                match order.1 {
                    ECJ_INDIRECT_RESOLUTION => {
                        aborted.insert(order.0);
                        state.resolution_files.insert(label.span.file);
                    }
                    ECJ_INDIRECT_ANALYSIS => {
                        state.analysis_files.insert(label.span.file);
                    }
                    _ => {}
                }
            }
            first.push(d);
        }
        diagnostics.extend(first.into_iter().filter(|d| d.primary.is_some()));
        diagnostics
    }

    pub fn hierarchy_missing(&self, model: &Model, class: ClassId) -> Vec<ClassId> {
        if hierarchy_complete(model, class) {
            return Vec::new();
        }
        let found = model.probe(|| javac_method_lookup_missing(model, class));
        if found.is_empty() {
            model.mark_hierarchy_complete(class);
        }
        found
    }

    pub fn ecj_indirect_files(&self) -> (FxHashSet<FileId>, FxHashSet<FileId>) {
        let state = self.ecj_indirect.lock();
        (state.resolution_files.clone(), state.analysis_files.clone())
    }

    pub fn record_use(&self, what: crate::unused::Used, file: FileId, pos: TextSize) {
        if self.options.record_uses {
            self.uses
                .lock()
                .insert(crate::unused::Use { what, file, pos });
        }
    }

    pub fn class_index(&self, id: ClassId) -> Option<usize> {
        self.by_id.get()?.get(&id).copied()
    }

    pub fn class_at(&self, file: usize, node: &SyntaxNode) -> Option<usize> {
        self.by_node
            .get()?
            .get(&(file, node.text_range().start(), node.kind()))
            .copied()
    }

    pub fn class_node(&self, index: usize) -> Option<SyntaxNode> {
        let class = &self.classes()[index];
        let cached = CLASS_NODE_CACHE.with(|cache| {
            let cache = cache.borrow();
            if cache.0 == self.generation {
                cache.1.get(&index).cloned()
            } else {
                None
            }
        });
        if let Some(node) = cached
            && node.kind() == class.node.kind
            && node.text_range() == class.node.range
        {
            return Some(node);
        }
        let result = (|| {
            let root = self.root(class.file).syntax().clone();
            let path = class.syntax_path.get_or_init(|| {
                let found = class.node.find(&root)?;
                let mut ranges = Vec::new();
                let mut current = found;
                while current != root {
                    ranges.push(current.text_range());
                    current = current.parent()?;
                }
                ranges.reverse();
                Some(ranges)
            });
            let path = path.as_ref()?;
            let mut cursor = root.clone();
            for range in path {
                let Some(next) = cursor
                    .child_or_token_at_range(*range)
                    .and_then(|element| element.into_node())
                else {
                    return class.node.find(&root);
                };
                if next.text_range() != *range {
                    return class.node.find(&root);
                }
                cursor = next;
            }
            if cursor.kind() != class.node.kind || cursor.text_range() != class.node.range {
                return class.node.find(&root);
            }
            Some(cursor)
        })();
        if let Some(node) = &result {
            CLASS_NODE_CACHE.with(|cache| {
                let mut cache = cache.borrow_mut();
                if cache.0 != self.generation || cache.1.len() >= 4096 {
                    cache.0 = self.generation;
                    cache.1.clear();
                }
                cache.1.insert(index, node.clone());
            });
        }
        result
    }

    pub fn set_read_units(&self, units: Vec<u32>) {
        let _ = self.read_units.set(units);
    }

    pub fn set_dangling(&self, lints: crate::deferred::DanglingLints) {
        let _ = self.dangling.set(lints);
    }

    pub fn set_entered_times(&self, times: FxHashMap<FileId, usize>) {
        let _ = self.entered_times.set(times);
    }

    fn entered_names(&self, model: &Model) -> &FxHashMap<String, usize> {
        self.entered_names.get_or_init(|| {
            let times = self.entered_times.get();
            let tops = self.classes().iter().filter(|c| c.kind == NestKind::Top);
            tops.filter_map(|c| {
                let times = times?.get(&self.files[c.file].file)?;
                Some((model.class_name(c.id).as_str().replace('/', "."), *times))
            })
            .collect()
        })
    }

    pub(crate) fn repeat_entered(
        &self,
        cx: &crate::attr::ClassCx<'_>,
        lints: &mut Vec<Diagnostic>,
    ) {
        let times = self.entered_times.get().and_then(|t| t.get(&cx.file));
        let Some(&times) = times else { return };
        let kind = self.classes()[cx.index].kind;
        let local = matches!(kind, NestKind::Local | NestKind::Anonymous);
        if lints.is_empty() || local || self.inside_local(cx.index) {
            return;
        }
        let names = self.entered_names(cx.model);
        let once: Vec<_> = std::mem::take(lints)
            .into_iter()
            .map(|d| {
                let known = d.args.iter().filter_map(|arg| names.get(arg)).min();
                (times - known.map_or(times, |&known| known.min(times)), d)
            })
            .collect();
        for round in 0..times {
            let seen = once.iter().filter(|(first, _)| *first <= round);
            lints.extend(seen.map(|(_, d)| d.clone()));
        }
    }

    pub(crate) fn has_dangling(&self) -> bool {
        self.dangling.get().is_some_and(|lints| !lints.is_empty())
    }

    pub(crate) fn dangling_at(&self, file: FileId, at: TextSize) -> Vec<Diagnostic> {
        self.dangling
            .get()
            .and_then(|lints| lints.get(&(file, at)))
            .cloned()
            .unwrap_or_default()
    }

    pub fn read_unit(&self, index: usize) -> usize {
        self.read_units
            .get()
            .and_then(|u| u.get(index))
            .map_or(index, |&u| u as usize)
    }

    pub fn local_enter_unit(&self, model: &Model, index: usize) -> merapi_model::ReadUnit {
        let class = &self.classes()[index];
        let file = self.files[class.file].file;
        let (unit, pos) = self.class_node(index).map_or((index, 0u32), |node| {
            let unit = node
                .ancestors()
                .skip(1)
                .find_map(|anc| self.class_at(class.file, &anc).filter(|&u| u != index))
                .unwrap_or(index);
            (unit, u32::from(node.text_range().start()).saturating_sub(1))
        });
        let unit = self.read_unit(unit);
        merapi_model::ReadUnit::enter_at(model, (((unit + 1) as u64) << 32) | u64::from(pos), file)
    }

    pub(crate) fn record_ecj_capture(&self, file: usize, pos: u32, keys: &[u64]) {
        if keys.is_empty() {
            return;
        }
        self.ecj_capture_keys
            .lock()
            .entry((file, pos))
            .or_default()
            .extend(keys.iter().copied());
    }

    pub(crate) fn ecj_capture_base(&self, file: usize, start: u32) -> u32 {
        let keys = self.ecj_capture_keys.lock();
        let mut base = 1u32;
        for ((f, pos), ks) in keys.iter() {
            if *f == file && *pos < start {
                base = base.saturating_add(ks.len() as u32);
            }
        }
        base
    }

    pub fn root(&self, file: usize) -> ast::CompilationUnit {
        ast::CompilationUnit::cast_root(SyntaxNode::new_root(self.files[file].green.clone()))
    }

    pub fn reread_duplicates(&self, file: usize) -> Vec<Diagnostic> {
        let data = &self.files[file];
        let root = self.root(file);
        if root.is_implicitly_declared_class() {
            return Vec::new();
        }
        let package = data.package.as_str();
        root.type_decls()
            .filter_map(|decl| {
                let name = decl_name(&decl)?;
                let simple = ast::token_name(&name);
                let shown = if package.is_empty() {
                    simple.to_string()
                } else {
                    format!("{}.{simple}", package.replace('/', "."))
                };
                Some(
                    Diagnostic::error(messages::DUPLICATE_CLASS)
                        .arg(shown)
                        .at(node_span(data.file, decl_keyword_pos(&decl), decl.syntax())),
                )
            })
            .collect()
    }

    pub fn find(&self, model: &Model, file: usize, internal: &str) -> Option<ClassId> {
        let found = model.find_class(self.files[file].module, internal)?;
        let hidden = self.implicit_classes && self.hides_implicit_class(found, file);
        (!hidden).then_some(found)
    }

    #[cold]
    fn hides_implicit_class(&self, class: ClassId, file: usize) -> bool {
        self.class_index(class).is_some_and(|i| {
            let class = &self.classes()[i];
            class.node.kind == COMPILATION_UNIT && (!self.options.ecj.active || class.file == file)
        })
    }

    pub fn class_visible(
        &self,
        model: &Model,
        class: ClassId,
        from_module: ModuleId,
        from_package: Symbol,
    ) -> bool {
        if model.class_package(class) == model.lookup_package(from_module, from_package.as_str()) {
            return true;
        }
        if let Some(i) = self.class_index(class) {
            let c = &self.classes()[i];
            if c.kind == NestKind::Member && c.outer.is_some_and(|o| self.classes()[o].is_interface)
            {
                return true;
            }
            return self
                .decl(i)
                .and_then(|d| d.syntax().children().find_map(ast::Modifiers::cast))
                .is_some_and(|m| m.has(PUBLIC_KW));
        }
        model
            .complete(class)
            .map(|i| i.flags.contains(Flags::PUBLIC))
            .unwrap_or(true)
    }

    pub fn decl(&self, index: usize) -> Option<ast::TypeDecl> {
        ast::TypeDecl::cast(self.class_node(index)?)
    }

    pub fn decl_type_params(&self, index: usize) -> Option<ast::TypeParameters> {
        match self.decl(index)? {
            ast::TypeDecl::ClassDecl(d) => d.type_parameters(),
            ast::TypeDecl::InterfaceDecl(d) => d.type_parameters(),
            ast::TypeDecl::RecordDecl(d) => d.type_parameters(),
            ast::TypeDecl::AnnotationTypeDecl(d) => d.type_parameters(),
            ast::TypeDecl::EnumDecl(d) if self.options.ecj.active => d.type_parameters(),
            _ => None,
        }
    }

    pub fn class_vars(&self, index: usize) -> &[(Symbol, TypeVarId)] {
        let class = &self.classes()[index];
        class.class_vars.get_or_init(|| {
            let Some(tps) = self.decl_type_params(index) else {
                return Vec::new();
            };
            tps.params()
                .enumerate()
                .map(|(i, p)| {
                    let name = p
                        .name()
                        .map(|t| Symbol::intern(&ast::token_name(&t)))
                        .unwrap_or_else(|| Symbol::intern("?"));
                    (
                        name,
                        TypeVarId {
                            class: class.id,
                            index: i as u32,
                        },
                    )
                })
                .collect()
        })
    }

    pub(crate) fn class_deprecation(&self, model: &Model, class: ClassId) -> Flags {
        match self.class_index(class) {
            Some(i) => self.classes()[i].deprecation,
            None => model.complete(class).map(|i| i.flags).unwrap_or_default(),
        }
    }

    pub(crate) fn declaration_annotations(&self, model: &Model, index: usize) -> Vec<ClassId> {
        let modifiers = self.decl(index).and_then(|d| decl_modifiers(&d));
        let mut annotations = modifiers.iter().flat_map(|m| m.annotations()).peekable();
        if annotations.peek().is_none() {
            return Vec::new();
        }
        let scope = self.type_scope(model, index);
        annotations
            .filter_map(|a| {
                let segments = green_name_texts(a.name()?.syntax());
                scope.resolve_dotted(&segments, a.syntax())
            })
            .collect()
    }

    pub(crate) fn explicit_permits(&self, model: &Model, index: usize) -> Vec<ClassId> {
        if self.permits_clause(index).is_none() {
            return Vec::new();
        }
        self.compute_permitted(model, index).0
    }

    pub fn functional_interface_annotation(
        &self,
        model: &Model,
        index: usize,
    ) -> Option<ast::Annotation> {
        let decl = self.decl(index)?;
        let scope = self.type_scope(model, index);
        decl_modifiers(&decl)?.annotations().find(|a| {
            a.name().is_some_and(|n| {
                let text = n.text().to_string();
                let found = if text.contains('.') {
                    self.find(model, scope.file_index, &text.replace('.', "/"))
                } else {
                    match scope.find_type(&text) {
                        Lookup::Found(c) => Some(c),
                        _ => None,
                    }
                };
                found.is_some_and(|c| {
                    model.class_name(c).as_str() == "java/lang/FunctionalInterface"
                })
            })
        })
    }

    pub fn type_scope<'a>(&'a self, model: &'a Model, index: usize) -> TypeScope<'a> {
        let class = &self.classes()[index];
        TypeScope {
            model,
            sources: self,
            file_index: class.file,
            class: Some(class.id),
            vars: self
                .class_vars(index)
                .iter()
                .map(|(n, v)| (*n, *v, true))
                .collect(),
            static_ctx: false,
            header: false,
            hidden_body: None,
        }
    }

    pub fn body(&self, index: usize) -> Option<ast::ClassBody> {
        let node = self.class_node(index)?;
        if let Some(b) = ast::ClassBody::cast(node.clone()) {
            return Some(b);
        }
        match ast::TypeDecl::cast(node)? {
            ast::TypeDecl::ClassDecl(d) => d.body(),
            ast::TypeDecl::InterfaceDecl(d) => d.body(),
            ast::TypeDecl::RecordDecl(d) => d.body(),
            ast::TypeDecl::AnnotationTypeDecl(d) => d.body(),
            ast::TypeDecl::EnumDecl(_) => None,
        }
    }

    pub fn members(&self, index: usize) -> Vec<ast::Member> {
        if let Some(cu) = self.class_node(index).and_then(ast::CompilationUnit::cast) {
            return cu.members().collect();
        }
        if let Some(ast::TypeDecl::EnumDecl(e)) = self.decl(index) {
            return e.body().map(|b| b.members().collect()).unwrap_or_default();
        }
        self.body(index)
            .map(|b| b.members().collect())
            .unwrap_or_default()
    }

    pub(crate) fn member(&self, index: usize, member: usize) -> Option<ast::Member> {
        if let Some(cu) = self.class_node(index).and_then(ast::CompilationUnit::cast) {
            return cu.members().nth(member);
        }
        if let Some(ast::TypeDecl::EnumDecl(e)) = self.decl(index) {
            return e.body()?.members().nth(member);
        }
        self.body(index)?.members().nth(member)
    }

    pub fn enum_constants(&self, index: usize) -> Vec<ast::EnumConstant> {
        match self.decl(index) {
            Some(ast::TypeDecl::EnumDecl(e)) => e
                .body()
                .map(|b| b.constants().collect())
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    pub fn permitted(&self, model: &Model, index: usize) -> Vec<ClassId> {
        if self.is_enum(index) && self.options.major_version >= 61 {
            return self
                .enum_constants(index)
                .iter()
                .filter_map(|c| c.body())
                .filter_map(|b| self.class_at(self.classes()[index].file, b.syntax()))
                .map(|i| self.classes()[i].id)
                .collect();
        }
        if !self.is_sealed(index) {
            return Vec::new();
        }
        let class = &self.classes()[index];
        if let Some(cached) = class.permitted.get() {
            return cached.clone();
        }
        let (out, complete) = self.compute_permitted(model, index);
        if complete && !merapi_model::speculation_aborted() {
            let _ = class.permitted.set(out.clone());
        }
        out
    }

    pub fn is_sealed(&self, index: usize) -> bool {
        self.decl(index)
            .as_ref()
            .and_then(decl_modifiers)
            .is_some_and(|m| m.has(SEALED_KW))
    }

    pub fn is_non_sealed(&self, index: usize) -> bool {
        self.decl(index)
            .as_ref()
            .and_then(decl_modifiers)
            .is_some_and(|m| m.has(NON_SEALED_KW))
    }

    pub fn permits_clause(&self, index: usize) -> Option<ast::PermitsClause> {
        match self.decl(index)? {
            ast::TypeDecl::ClassDecl(d) => d.permits_clause(),
            ast::TypeDecl::InterfaceDecl(d) => d.permits_clause(),
            _ => None,
        }
    }

    pub(crate) fn permits_outside(&self) -> bool {
        !self.options.ecj.active
            && (self.options.javac < PERMITS_ACCESS_SINCE
                || self.options.source < PERMITS_ACCESS_SOURCE)
    }

    fn compute_permitted(&self, model: &Model, index: usize) -> (Vec<ClassId>, bool) {
        let class = &self.classes()[index];
        if let Some(clause) = self.permits_clause(index) {
            let mut scope = self.type_scope(model, index);
            scope.header = self.permits_outside();
            let out = clause
                .types()
                .filter_map(|t| scope.resolve_type(&t, &mut Vec::new()).class_id())
                .collect();
            return (out, true);
        }
        let mut out = Vec::new();
        let mut complete = true;
        for (j, other) in self.classes().iter().enumerate() {
            if j == index
                || other.file != class.file
                || !other.supported
                || !matches!(other.kind, NestKind::Top | NestKind::Member)
                    && !self.permits_local_enum(index, j)
            {
                continue;
            }
            if self.entering(j) {
                complete = false;
                let scope = self.type_scope(model, j);
                let j_file = other.file;
                let names_class = crate::cycles::supertype_nodes(self, j)
                    .iter()
                    .filter_map(crate::cycles::class_type)
                    .any(|ct| {
                        let mut segments = Vec::new();
                        let mut current = Some(ct.clone());
                        while let Some(c) = current {
                            if let Some(n) = crate::cycles::class_type_name(&c) {
                                segments.push(n);
                            }
                            current = c.qualifier();
                        }
                        segments.reverse();
                        match segments.as_slice() {
                            [single] => matches!(
                                scope.lookup_type(single, ct.syntax()),
                                Lookup::Found(c) if c == class.id
                            ),
                            [] => false,
                            [first, rest @ ..] => {
                                let members = |c: ClassId, names: &[String]| {
                                    names
                                        .iter()
                                        .try_fold(c, |cur, n| self.find_member_type(model, cur, n))
                                };
                                let resolved = match scope.lookup_type(first, ct.syntax()) {
                                    Lookup::Found(c) => members(c, rest),
                                    _ => (1..=rest.len()).find_map(|i| {
                                        let internal = std::iter::once(first.as_str())
                                            .chain(rest[..i].iter().map(String::as_str))
                                            .collect::<Vec<_>>()
                                            .join("/");
                                        self.find(model, j_file, &internal)
                                            .and_then(|c| members(c, &rest[i..]))
                                    }),
                                };
                                resolved == Some(class.id)
                            }
                        }
                    });
                if names_class {
                    out.push(other.id);
                }
                continue;
            }
            let s = self.supers(model, j);
            if s.superclass
                .iter()
                .chain(s.interfaces.iter())
                .any(|t| t.class_id() == Some(class.id))
            {
                out.push(other.id);
            }
        }
        if !self.options.ecj.active && self.options.javac < PERMITS_SORTED_SINCE {
            out.sort_by_key(|&c| {
                let local = |i: usize| self.classes()[i].kind == NestKind::Local;
                self.class_index(c).is_some_and(local)
            });
        }
        (out, complete)
    }

    fn permits_local_enum(&self, sealed: usize, local: usize) -> bool {
        let class = &self.classes()[local];
        !self.options.ecj.active
            && class.node.kind == ENUM_DECL
            && class.kind == NestKind::Local
            && self.top_start(local) <= self.top_start(sealed)
    }

    fn top_start(&self, mut index: usize) -> TextSize {
        while let Some(outer) = self.classes()[index].outer {
            index = outer;
        }
        self.classes()[index].node.range.start()
    }

    pub(crate) fn enters_after(&self, sealed: usize, permitted: ClassId) -> bool {
        let start = |i: usize| self.classes()[i].node.range.start();
        self.class_index(permitted)
            .is_some_and(|i| self.classes()[i].kind == NestKind::Local && start(i) > start(sealed))
    }

    pub fn is_enum(&self, index: usize) -> bool {
        self.classes()[index].node.kind == ENUM_DECL
    }

    pub fn specialized_enum(&self, index: usize) -> bool {
        self.enum_constants(index)
            .iter()
            .any(|c| c.body().is_some())
    }

    pub fn scope_if_resolved(&self, file: usize) -> Option<&FileScope> {
        self.files[file].scope.get()
    }

    fn has_implicit_class(&self, file: usize, root: &SyntaxNode) -> bool {
        *self.files[file]
            .implicit_class
            .get_or_init(|| is_class_level(root))
    }

    #[inline(never)]
    fn importing(&self, file: usize) -> bool {
        self.files[file].scope.get().is_none()
            && IMPORTS.with(|s| s.borrow().contains(&self.supers_key(file)))
    }

    pub fn scope(&self, model: &Model, file: usize) -> &FileScope {
        static IMPORTING: std::sync::LazyLock<FileScope> =
            std::sync::LazyLock::new(FileScope::default);
        if let Some(scope) = self.files[file].scope.get() {
            return scope;
        }
        if self.importing(file) {
            REENTERED_IMPORTS.with(|r| r.set(r.get().wrapping_add(1)));
            return &IMPORTING;
        }
        self.files[file].scope.get_or_init(|| {
            IMPORTS.with(|s| s.borrow_mut().push(self.supers_key(file)));
            let out = self.resolve_imports(model, file);
            IMPORTS.with(|s| {
                s.borrow_mut().pop();
            });
            out
        })
    }

    fn complete_import(
        &self,
        model: &Model,
        scope: &mut FileScope,
        class: ClassId,
        simple: Option<&str>,
    ) {
        let itself = simple.is_none();
        let nested = || {
            let name = model.class_name(class).as_str().as_bytes();
            let before = name.len().checked_sub(simple.map_or(0, str::len) + 1);
            before.is_some_and(|i| name[i] == b'$')
        };
        if itself || self.options.source <= 8 || nested() {
            scope.qualifiers.push(class);
        }
        let Some(mut index) = self.class_index(class) else {
            return;
        };
        let from = scope.completed.len();
        if itself {
            scope.completed.push(class);
        }
        while let Some(outer) = self.classes()[index].outer {
            scope.completed.push(self.classes()[outer].id);
            index = outer;
        }
        scope.completed[from..].reverse();
    }

    fn resolve_imports(&self, model: &Model, file_index: usize) -> FileScope {
        let file = &self.files[file_index];
        let fid = file.file;
        let types = Types::new(model, &self.syms);
        let mut scope = FileScope::default();
        for &index in &file.classes {
            let class = &self.classes()[index];
            if class.node.kind == COMPILATION_UNIT {
                continue;
            }
            scope.single.insert(class.simple_name, class.id);
        }
        scope.on_demand.push(Symbol::intern("java/lang"));
        scope.star_order.push((false, 0));
        if self.options.preview
            && crate::features::Feature::StringTemplates.preview_in(self.options.javac)
            && let Some(template) = model.find("java/lang/StringTemplate")
        {
            let str_name = Symbol::intern("STR");
            scope.static_single.push((template, str_name));
            scope
                .static_by_name
                .entry(str_name)
                .or_default()
                .push(template);
            scope
                .static_single_at
                .push(span(fid, TextSize::from(0), TextSize::from(0)));
        }
        let root = self.root(file_index);
        if root.is_implicitly_declared_class()
            && self.options.javac >= 23
            && let Some(base) = model.module("java.base")
        {
            let to = model.module_name(file.module);
            match self.options.ecj.active {
                true => {
                    let packages = ecj_module_exports(model, base, to);
                    scope.ecj_module_packages.push(packages);
                    scope.ecj_module_imports.push(None);
                }
                false => scope.module_packages = module_exports(model, base, to),
            }
        }
        if let Some(pkg) = root.package()
            && root.module().is_none()
        {
            let mut name = file.package.as_str();
            while let Some((owner, _)) = name.rsplit_once('/') {
                let found = self
                    .class_named(file.module, name)
                    .or_else(|| model.find(name));
                let ecj = self.options.ecj.active;
                let exists = found.is_some_and(|c| {
                    !ecj || model.class_module(c) != file.module
                        || self
                            .class_index(c)
                            .is_none_or(|i| self.classes()[i].file < file_index)
                });
                if exists {
                    let at = match pkg.name().filter(|_| ecj) {
                        Some(n) => Span::new(fid, n.syntax().text_range()),
                        None => {
                            let pos = pkg
                                .syntax()
                                .children_with_tokens()
                                .find(|e| e.kind() == PACKAGE_KW)
                                .map_or_else(
                                    || crate::attr::start(pkg.syntax()),
                                    |e| e.text_range().start(),
                                );
                            span(fid, pos, pos)
                        }
                    };
                    let shown = if ecj { file.package.as_str() } else { name };
                    scope.diagnostics.push(
                        Diagnostic::error(messages::PKG_CLASHES_WITH_CLASS_OF_SAME_NAME)
                            .arg(shown.replace('/', "."))
                            .at(at),
                    );
                }
                name = owner;
            }
        }
        let clash_packages: Vec<Symbol> = if self.options.ecj.active {
            model
                .visible_package_clash_sets(file.module)
                .into_iter()
                .map(|(package, _)| package)
                .collect()
        } else {
            Vec::new()
        };
        let mut imported: Vec<(bool, ClassId, Symbol, Span, ast::ImportDecl)> = Vec::new();
        let mut empty_packages = Vec::new();
        for import in root.imports() {
            let Some(name) = import.name() else {
                continue;
            };
            let texts = green_name_texts(name.syntax());
            if import.is_module() {
                let mname = texts.join(".");
                let reads = |m: ModuleId| m == file.module || model.reads(file.module).contains(&m);
                match model.module(&mname) {
                    Some(m)
                        if self.options.ecj.active
                            && (file.module == ModuleId::UNNAMED || reads(m)) =>
                    {
                        let to = model.module_name(file.module);
                        let packages = ecj_module_exports(model, m, to);
                        scope.ecj_module_packages.push(packages);
                        let start = name.syntax().text_range().start();
                        scope.ecj_module_imports.push(Some(start));
                    }
                    Some(m) => {
                        let to = model.module_name(file.module);
                        if !reads(m) {
                            let at = import.syntax().text_range().start();
                            let at = Span::new(fid, TextRange::empty(at));
                            scope
                                .diagnostics
                                .push(match file.module == ModuleId::UNNAMED {
                                    true => Diagnostic::error(
                                        messages::IMPORT_MODULE_NOT_READ_BY_UNNAMED,
                                    )
                                    .arg(mname)
                                    .at(at),
                                    false => Diagnostic::error(messages::IMPORT_MODULE_NOT_READ)
                                        .arg(to.to_string())
                                        .arg(mname)
                                        .at(at),
                                });
                        }
                        if self.options.ecj.active {
                            continue;
                        }
                        for (owner, p) in module_exports(model, m, to) {
                            if !scope.module_packages.iter().any(|&(_, q)| q == p) {
                                scope.module_packages.push((owner, p));
                            }
                        }
                    }
                    None => {
                        let at = match self.options.ecj.active {
                            true => name.syntax().text_range(),
                            false => TextRange::empty(import.syntax().text_range().start()),
                        };
                        scope.diagnostics.push(
                            Diagnostic::error(messages::IMPORTED_MODULE_NOT_FOUND)
                                .arg(mname)
                                .at(span(fid, at.start(), at.end())),
                        );
                    }
                }
                continue;
            }
            let dots: Vec<TextSize> = {
                let green = import.syntax().green();
                let mut out = Vec::new();
                green_token_positions(
                    &green,
                    import.syntax().text_range().start(),
                    DOT as u16,
                    &mut out,
                );
                out
            };
            let dot_pos = |i: usize| -> TextSize {
                dots.get(i)
                    .copied()
                    .unwrap_or_else(|| import.syntax().text_range().start())
            };
            let import_end = import.syntax().text_range().end();
            let package_at = |segments: usize| -> Span {
                let start = if segments >= 2 {
                    dot_pos(segments - 2)
                } else {
                    name.syntax().text_range().start()
                };
                span(fid, start, import_end)
            };
            let first_type_segment = 1;
            let first_class = |n: usize| {
                (first_type_segment..n).find_map(|i| {
                    let internal = texts[..=i].join("/");
                    self.find(model, file_index, &internal)
                        .or_else(|| self.class_named(file.module, &internal))
                        .map(|c| (i, c))
                })
            };
            let javac = !self.options.ecj.active;
            let cyclic = |site: ClassId, c: ClassId| {
                javac
                    && self.outer_class(model, c) != Some(site)
                    && self.class_index(c).is_some_and(|i| {
                        let key = self.supers_key(self.classes()[i].file);
                        IMPORTS.with(|s| s.borrow().contains(&key))
                    })
            };
            let dotted_from =
                |n: usize,
                 first: Option<(usize, ClassId)>|
                 -> std::result::Result<ClassId, Option<(ClassId, usize)>> {
                    let (i, mut cur) = first.ok_or(None)?;
                    for (j, t) in texts.iter().enumerate().take(n).skip(i + 1) {
                        match self.find_member_type(model, cur, t) {
                            Some(m) if !cyclic(cur, m) => cur = m,
                            _ => return Err(Some((cur, j))),
                        }
                    }
                    Ok(cur)
                };
            let dotted = |n: usize| dotted_from(n, first_class(n));
            let ecj_missing = |j: usize| {
                let end = green_name_range(name.syntax(), j).map_or(import_end, |r| r.end());
                Diagnostic::error(messages::IMPORT_CANT_RESOLVE)
                    .arg(texts[j].clone())
                    .arg(String::new())
                    .arg(texts[..=j].join("."))
                    .at(span(fid, name.syntax().text_range().start(), end))
            };
            let importable = |c: ClassId| {
                self.import_accessible(model, c, file.package, file.module)
                    || is_bad_class_file(model, c)
            };
            let hidden = |i: usize, c: ClassId| {
                !self.class_visible(model, c, file.module, file.package)
                    || self.flat_import_name(model, c, &texts[i])
            };
            let import_problem = |n: usize, first: Option<(usize, ClassId)>| -> ImportProblem {
                let Some((i, mut cur)) = first else {
                    return ImportProblem::None;
                };
                if !javac {
                    let package = model.package_name(model.class_package(cur));
                    if clash_packages.contains(&package) {
                        return ImportProblem::None;
                    }
                    let invisible = |j: usize| {
                        let end =
                            green_name_range(name.syntax(), j).map_or(import_end, |r| r.end());
                        let d = Diagnostic::error(messages::CLASS_NOT_PUBLIC)
                            .arg(texts[..=j].join("."))
                            .arg(texts[..j].join("."))
                            .at(span(fid, name.syntax().text_range().start(), end));
                        ImportProblem::Error(j, Box::new(d))
                    };
                    if self.flat_import_name(model, cur, &texts[i]) {
                        return ImportProblem::Error(i, Box::new(ecj_missing(i)));
                    }
                    if !self.class_visible(model, cur, file.module, file.package) {
                        return invisible(i);
                    }
                    for (j, t) in texts.iter().enumerate().take(n).skip(i + 1) {
                        match self.direct_member_type(model, cur, Symbol::intern(t)) {
                            None => return ImportProblem::Error(j, Box::new(ecj_missing(j))),
                            Some(c) if !importable(c) => return invisible(j),
                            Some(c) => cur = c,
                        }
                    }
                    return ImportProblem::None;
                }
                if hidden(i, cur) {
                    return ImportProblem::Hidden(i);
                }
                for (j, t) in texts.iter().enumerate().take(n).skip(i + 1) {
                    let at = span(fid, dot_pos(j - 1), import_end);
                    let name = Symbol::intern(t);
                    match self.checked_member_type(model, cur, name, true, &importable) {
                        MemberType::NotFound => return ImportProblem::None,
                        MemberType::Ambiguous(a, b) => {
                            return ImportProblem::Error(
                                j,
                                Box::new(self.type_ambiguity_error(model, t, a, b, at)),
                            );
                        }
                        MemberType::Found(c) if cyclic(cur, c) => return ImportProblem::None,
                        MemberType::Found(c) if !importable(c) => {
                            return match self.nested_import_access(model, c, at) {
                                Some(d) => ImportProblem::Error(j, Box::new(d)),
                                None => ImportProblem::None,
                            };
                        }
                        MemberType::Found(c) => cur = c,
                    }
                }
                ImportProblem::None
            };
            let ecj_not_found = |n: usize| -> Diagnostic {
                let mut known = 0;
                while known < n {
                    let prefix = texts[..=known].join("/");
                    let nested = format!("{prefix}/");
                    if model.package_prefix_exists(file.module, &prefix)
                        || self.files.iter().any(|f| {
                            f.module == file.module
                                && (f.package.as_str() == prefix
                                    || f.package.as_str().starts_with(&nested))
                        })
                    {
                        known += 1;
                    } else {
                        break;
                    }
                }
                let shown = match dotted(n) {
                    Err(Some((_, j))) => j + 1,
                    _ => (known + 1).min(n),
                };
                let end =
                    green_name_range(name.syntax(), shown - 1).map_or(import_end, |r| r.end());
                Diagnostic::error(messages::IMPORT_CANT_RESOLVE)
                    .arg(texts[shown - 1].clone())
                    .arg(String::new())
                    .arg(texts[..shown].join("."))
                    .at(span(fid, name.syntax().text_range().start(), end))
            };
            if import.is_on_demand() && !import.is_static() {
                let package = texts.join("/");
                let first = first_class(texts.len());
                let mut class = dotted_from(texts.len(), first);
                match import_problem(texts.len(), first) {
                    ImportProblem::Error(_, d) => {
                        scope.diagnostics.push(*d);
                        continue;
                    }
                    ImportProblem::Hidden(_) => class = Err(None),
                    ImportProblem::None => {}
                }
                if javac && let Err(Some((owner, j))) = class {
                    scope.diagnostics.push(
                        Diagnostic::error(messages::IMPORT_CANT_RESOLVE)
                            .arg(texts[j].clone())
                            .arg(self.location(model, owner))
                            .arg(texts.join("."))
                            .at(span(fid, dot_pos(j - 1), import_end)),
                    );
                    continue;
                }
                if let Ok(c) = class {
                    self.complete_import(model, &mut scope, c, None);
                    let canonical = self.canonical_name(model, c);
                    if javac && !is_bad_class_file(model, c) && canonical != texts.join(".") {
                        scope.diagnostics.push(
                            Diagnostic::error(messages::IMPORT_REQUIRES_CANONICAL)
                                .arg(if self.syms.names {
                                    types.class_display(c)
                                } else {
                                    canonical
                                })
                                .at(package_at(texts.len())),
                        );
                    }
                    if clash_packages.contains(&model.package_name(model.class_package(c))) {
                        continue;
                    }
                    let sym = model.class_name(c);
                    if !scope.on_demand.contains(&sym) {
                        scope.star_order.push((false, scope.on_demand.len()));
                        scope.on_demand.push(sym);
                    }
                    continue;
                }
                let pid = model.lookup_package(file.module, &package);
                let has_sources = self
                    .files
                    .iter()
                    .any(|f| f.package.as_str() == package && f.module == file.module);
                if !model.package_exists(pid) && !has_sources {
                    if !self.options.ecj.active && self.options.source <= 8 {
                        empty_packages.push((package, package_at(texts.len())));
                        continue;
                    }
                    let ecj_site = self
                        .options
                        .ecj
                        .active
                        .then(|| crate::modules::PackageSite {
                            kind: crate::modules::PackageSiteKind::OnDemand,
                            full: texts.join("."),
                            ranges: green_name_ranges(name.syntax()),
                            file: fid,
                            west: None,
                            east: None,
                        });
                    let invisible = crate::modules::invisible_package(
                        model,
                        file.module,
                        &package,
                        package_at(texts.len()),
                        true,
                        ecj_site,
                    );
                    let diagnostic = match invisible {
                        Some(d) => Some(d),
                        None if self.options.ecj.active => {
                            let nested = format!("{package}/");
                            let user = model.user_package_prefix_exists(&package)
                                || self.files.iter().any(|f| {
                                    f.module == file.module
                                        && f.package.as_str().starts_with(&nested)
                                });
                            if user {
                                None
                            } else if model.package_prefix_exists(file.module, &package) {
                                (self.options.source >= 9).then(|| {
                                    Diagnostic::error(messages::PACKAGE_NOT_VISIBLE_NOT_EXPORTED)
                                        .arg(texts.join("."))
                                        .arg(String::new())
                                        .at(span(
                                            fid,
                                            name.syntax().text_range().start(),
                                            green_name_range(
                                                name.syntax(),
                                                texts.len().saturating_sub(1),
                                            )
                                            .map_or(import_end, |r| r.end()),
                                        ))
                                })
                            } else {
                                Some(ecj_not_found(texts.len()))
                            }
                        }
                        None => Some(
                            Diagnostic::error(messages::PACKAGE_DOES_NOT_EXIST)
                                .arg(texts.join("."))
                                .at(match self.options.javac {
                                    17..21 if !self.options.ecj.active => {
                                        span(fid, import.syntax().text_range().start(), import_end)
                                    }
                                    _ => package_at(texts.len()),
                                }),
                        ),
                    };
                    if let Some(d) = diagnostic {
                        if self.options.ecj.active || d.key != messages::PACKAGE_DOES_NOT_EXIST {
                            scope.diagnostics.push(d);
                        } else {
                            scope.unobservable_packages.push(d);
                        }
                        continue;
                    }
                }
                if clash_packages.contains(&Symbol::intern(&package)) {
                    continue;
                }
                let sym = Symbol::intern(&package);
                if !scope.on_demand.contains(&sym) {
                    scope.star_order.push((false, scope.on_demand.len()));
                    scope.on_demand.push(sym);
                }
                continue;
            }
            if texts.len() == 1 && self.options.ecj.active && !import.is_on_demand() {
                scope.diagnostics.push(
                    Diagnostic::error(messages::IMPORT_CANT_RESOLVE)
                        .arg(texts[0].clone())
                        .arg(String::new())
                        .arg(texts[0].clone())
                        .at(span(
                            fid,
                            name.syntax().text_range().start(),
                            name.syntax().text_range().end(),
                        )),
                );
                continue;
            }
            let class_segments = if import.is_static() && !import.is_on_demand() {
                texts.len().saturating_sub(1)
            } else {
                texts.len()
            };
            if class_segments == 0 {
                continue;
            }
            let first = first_class(class_segments);
            let resolved = dotted_from(class_segments, first);
            let last_at = || span(fid, dot_pos(class_segments - 2), import_end);
            let nested = first.filter(|&(i, _)| i + 1 < class_segments || texts[i].contains('$'));
            let problem = match import_problem(class_segments, nested) {
                ImportProblem::Hidden(i) if i + 1 < class_segments && self.options.source <= 8 => {
                    Some((
                        0,
                        Diagnostic::error(messages::PACKAGE_DOES_NOT_EXIST)
                            .arg(texts[..class_segments - 1].join("."))
                            .at(last_at()),
                    ))
                }
                ImportProblem::Hidden(i) if i + 1 < class_segments => resolved
                    .ok()
                    .and_then(|c| self.nested_import_access(model, c, last_at()))
                    .map(|d| (class_segments - 1, d)),
                ImportProblem::Hidden(i) => resolved
                    .ok()
                    .filter(|&c| self.flat_import_name(model, c, &texts[i]))
                    .map(|c| {
                        let hidden = (!importable(c))
                            .then(|| self.nested_import_access(model, c, last_at()))
                            .flatten();
                        let missing = || {
                            Diagnostic::error(messages::IMPORT_CANT_RESOLVE)
                                .arg(texts[i].clone())
                                .arg(format!("package {}", texts[..i].join(".")))
                                .arg(texts.join("."))
                                .at(last_at())
                        };
                        match hidden {
                            Some(d) => (i, d),
                            None => (0, missing()),
                        }
                    }),
                ImportProblem::Error(j, d) => Some((j, *d)),
                ImportProblem::None => None,
            };
            if let Some((segment, d)) = problem {
                scope.diagnostics.push(d.clone());
                if !javac {
                    continue;
                }
                if !import.is_static() {
                    let name = Symbol::intern(&texts[class_segments - 1]);
                    if segment + 1 == class_segments {
                        let repeats = d.key != messages::REF_AMBIGUOUS
                            && d.key != messages::NOT_DEF_ACCESS_CLASS_INTF;
                        scope.rejected.push((name, repeats.then_some(d)));
                    } else {
                        scope.erroneous.push(name);
                    }
                } else if !import.is_on_demand() {
                    scope.diagnostics.push(
                        Diagnostic::error(messages::STATIC_IMPORT_ONLY_CLASSES).at(span(
                            fid,
                            import.syntax().text_range().start(),
                            import_end,
                        )),
                    );
                }
                continue;
            }
            let found = match resolved {
                Ok(c) => Some(c),
                Err(Some((owner, j))) => {
                    let (shown, at) = if self.options.ecj.active {
                        let end = name
                            .syntax()
                            .descendants_with_tokens()
                            .filter_map(|e| e.into_token())
                            .filter(|t| t.kind() == IDENT)
                            .nth(j)
                            .map_or(import_end, |t| t.text_range().end());
                        (
                            texts[..=j].join("."),
                            span(fid, name.syntax().text_range().start(), end),
                        )
                    } else {
                        (texts.join("."), span(fid, dot_pos(j - 1), import_end))
                    };
                    scope.diagnostics.push(
                        Diagnostic::error(messages::IMPORT_CANT_RESOLVE)
                            .arg(texts[j].clone())
                            .arg(self.location(model, owner))
                            .arg(shown)
                            .at(at),
                    );
                    if !self.options.ecj.active && import.is_static() && !import.is_on_demand() {
                        scope.diagnostics.push(
                            Diagnostic::error(messages::STATIC_IMPORT_ONLY_CLASSES).at(span(
                                fid,
                                import.syntax().text_range().start(),
                                import_end,
                            )),
                        );
                    }
                    if !self.options.ecj.active && !import.is_static() {
                        scope
                            .erroneous
                            .push(Symbol::intern(&texts[class_segments - 1]));
                    }
                    continue;
                }
                Err(None) => None,
            };
            if self.options.ecj.active
                && let Some(class) = found
                && clash_packages.contains(&model.package_name(model.class_package(class)))
            {
                continue;
            }
            if let Some(class) = found
                && class_segments >= 2
                && !self.class_visible(model, class, file.module, file.package)
            {
                let (from, to) = if self.options.ecj.active {
                    (
                        name.syntax().text_range().start(),
                        dots.get(class_segments - 1)
                            .copied()
                            .unwrap_or_else(|| name.syntax().text_range().end()),
                    )
                } else {
                    (dot_pos(class_segments - 2), import_end)
                };
                if !self.options.ecj.active && import.is_static() && !import.is_on_demand() {
                    let start = import.syntax().text_range().start();
                    let only = Diagnostic::error(messages::STATIC_IMPORT_ONLY_CLASSES)
                        .at(span(fid, start, import_end));
                    let access = self
                        .nested_import_access(model, class, span(fid, from, to))
                        .unwrap_or_else(|| {
                            Diagnostic::error(messages::CLASS_NOT_PUBLIC)
                                .arg(if self.syms.raw {
                                    texts[..class_segments].join(".")
                                } else {
                                    texts[class_segments - 1].clone()
                                })
                                .arg(texts[..class_segments - 1].join("."))
                                .at(span(fid, from, to))
                        });
                    scope.diagnostics.push(access);
                    scope.diagnostics.push(only);
                    continue;
                }
                if !self.options.ecj.active
                    && let Some(d) = self.nested_import_access(model, class, span(fid, from, to))
                {
                    scope.diagnostics.push(d);
                    continue;
                }
                scope.diagnostics.push(
                    Diagnostic::error(messages::CLASS_NOT_PUBLIC)
                        .arg(if self.syms.raw || self.options.ecj.active {
                            texts[..class_segments].join(".")
                        } else {
                            texts[class_segments - 1].clone()
                        })
                        .arg(texts[..class_segments - 1].join("."))
                        .at(span(fid, from, to)),
                );
                continue;
            }
            let Some(class) = found else {
                if self.options.ecj.active && class_segments < 2 {
                    scope.diagnostics.push(ecj_not_found(class_segments));
                    continue;
                }
                if class_segments < 2 {
                    scope.diagnostics.push(
                        Diagnostic::error(messages::CANT_RESOLVE_TYPE_NO_LOCATION)
                            .arg(texts[0].clone())
                            .at(span(fid, name.syntax().text_range().start(), import_end)),
                    );
                    if !import.is_on_demand() {
                        let start = import.syntax().text_range().start();
                        scope.diagnostics.push(
                            Diagnostic::error(messages::STATIC_IMPORT_ONLY_CLASSES)
                                .at(span(fid, start, import_end)),
                        );
                    }
                    continue;
                }
                let package = texts[..class_segments - 1].join("/");
                let pid = model.lookup_package(file.module, &package);
                let has_sources = self
                    .files
                    .iter()
                    .any(|f| f.package.as_str() == package && f.module == file.module);
                let at = span(fid, dot_pos(class_segments - 2), import_end);
                let ecj_site = self
                    .options
                    .ecj
                    .active
                    .then(|| crate::modules::PackageSite {
                        kind: crate::modules::PackageSiteKind::SingleImport,
                        full: texts[..class_segments].join("."),
                        ranges: green_name_ranges(name.syntax())[..class_segments].to_vec(),
                        file: fid,
                        west: None,
                        east: None,
                    });
                if class_segments >= 2
                    && !self.options.ecj.active
                    && model.has_bad_source_name(&texts[..class_segments].join("/"))
                    && let Some(d) = bad_class_file(
                        model,
                        model.enter_class(file.module, &texts[..class_segments].join("/")),
                        at,
                    )
                {
                    scope.diagnostics.push(d);
                    if import.is_static() {
                        if !import.is_on_demand() {
                            scope.diagnostics.push(
                                Diagnostic::error(messages::STATIC_IMPORT_ONLY_CLASSES).at(span(
                                    fid,
                                    import.syntax().text_range().start(),
                                    import_end,
                                )),
                            );
                        }
                    } else if self.options.javac >= 27 {
                        scope
                            .single
                            .entry(Symbol::intern(&texts[class_segments - 1]))
                            .or_insert(
                                model.enter_class(file.module, &texts[..class_segments].join("/")),
                            );
                    }
                    continue;
                }
                let mut invisible_hit = false;
                if class_segments >= 2
                    && let Some(d) = crate::modules::invisible_package(
                        model,
                        file.module,
                        &package,
                        package_at(class_segments - 1),
                        true,
                        ecj_site,
                    )
                {
                    scope.diagnostics.push(d);
                    invisible_hit = true;
                    if !import.is_static()
                        && !self.options.ecj.active
                        && let Some(hidden) =
                            model.find_in_any_module(&texts[..class_segments].join("/"))
                    {
                        scope
                            .single
                            .entry(Symbol::intern(&texts[class_segments - 1]))
                            .or_insert(hidden);
                    }
                } else if self.options.ecj.active {
                    scope.diagnostics.push(ecj_not_found(class_segments));
                    continue;
                } else if class_segments >= 2
                    && !model.package_exists(pid)
                    && !has_sources
                    && !self.encloses_package(&package)
                {
                    scope.diagnostics.push(
                        Diagnostic::error(messages::PACKAGE_DOES_NOT_EXIST)
                            .arg(texts[..class_segments - 1].join("."))
                            .at(at),
                    );
                } else {
                    scope.diagnostics.push(
                        Diagnostic::error(messages::IMPORT_CANT_RESOLVE)
                            .arg(texts[class_segments - 1].clone())
                            .arg(format!("package {}", texts[..class_segments - 1].join(".")))
                            .arg(texts.join("."))
                            .at(at),
                    );
                }
                if !import.is_static() && !(invisible_hit && self.options.ecj.active) {
                    scope
                        .erroneous
                        .push(Symbol::intern(&texts[class_segments - 1]));
                }
                if !self.options.ecj.active && import.is_static() && !import.is_on_demand() {
                    scope.diagnostics.push(
                        Diagnostic::error(messages::STATIC_IMPORT_ONLY_CLASSES).at(span(
                            fid,
                            import.syntax().text_range().start(),
                            import_end,
                        )),
                    );
                }
                continue;
            };
            let simple = (!import.is_static()).then(|| texts[class_segments - 1].as_str());
            self.complete_import(model, &mut scope, class, simple);
            if !self.options.ecj.active && !import.is_static() && !import.is_on_demand() {
                if matches!(model.source(class), ClassSource::Source(_)) {
                    self.deferred_imports.lock().insert(class);
                } else {
                    let _ = model.complete(class);
                }
            }
            let restricted = match texts[class_segments - 1].as_str() {
                "yield" => self.options.source >= 14,
                "var" => self.options.source >= 10,
                _ => false,
            };
            if !restricted
                && class_segments >= 2
                && texts[class_segments - 1] == "yield"
                && !self.options.ecj.active
            {
                scope.diagnostics.push(
                    Diagnostic::warning(messages::ILLEGAL_REF_TO_RESTRICTED_TYPE_WARN)
                        .arg("yield")
                        .at(span(fid, dot_pos(class_segments - 2), import_end)),
                );
            }
            if restricted && class_segments >= 2 {
                scope.diagnostics.push(
                    Diagnostic::error(messages::ILLEGAL_REF_TO_RESTRICTED_TYPE)
                        .arg(texts[class_segments - 1].clone())
                        .at(span(fid, dot_pos(class_segments - 2), import_end)),
                );
                if !import.is_static() {
                    scope
                        .erroneous
                        .push(Symbol::intern(&texts[class_segments - 1]));
                }
                continue;
            }
            if self.options.ecj.active
                && class_segments >= 2
                && !import.is_static()
                && texts[class_segments - 1].contains('$')
                && model
                    .class_name(class)
                    .as_str()
                    .rsplit('/')
                    .next()
                    .is_some_and(|flat| flat == texts[class_segments - 1])
                && model
                    .complete(class)
                    .is_ok_and(|i| !matches!(i.nesting, merapi_model::Nesting::TopLevel))
            {
                let end = name
                    .syntax()
                    .descendants_with_tokens()
                    .filter_map(|e| e.into_token())
                    .filter(|t| t.kind() == IDENT)
                    .nth(class_segments - 1)
                    .map_or(import_end, |t| t.text_range().end());
                scope.diagnostics.push(
                    Diagnostic::error(messages::IMPORT_CANT_RESOLVE)
                        .arg(texts[class_segments - 1].clone())
                        .arg(self.location(model, class))
                        .arg(texts[..class_segments].join("."))
                        .at(span(fid, name.syntax().text_range().start(), end)),
                );
                continue;
            }
            if !self.options.ecj.active
                && class_segments >= 2
                && matches!(model.source(class), ClassSource::Missing)
                && member_owner(model, class).is_some()
            {
                let at = span(fid, dot_pos(class_segments - 2), import_end);
                scope.diagnostics.push(missing_class_file(model, class, at));
                if !import.is_static() {
                    scope
                        .erroneous
                        .push(Symbol::intern(&texts[class_segments - 1]));
                }
                continue;
            }
            if class_segments >= 2
                && (self.options.ecj.active || !is_bad_class_file(model, class))
                && !matches!(model.source(class), ClassSource::Missing)
            {
                let canonical = self.canonical_name(model, class);
                if canonical != texts[..class_segments].join(".") {
                    scope.diagnostics.push(
                        Diagnostic::error(messages::IMPORT_REQUIRES_CANONICAL)
                            .arg(if self.syms.names {
                                types.class_display(class)
                            } else {
                                canonical
                            })
                            .at(span(fid, dot_pos(class_segments - 2), import_end)),
                    );
                }
            }
            if class_segments >= 2 && crate::lint::is_proprietary(model, class) {
                scope.diagnostics.push(crate::lint::proprietary_warning(
                    &if self.syms.raw {
                        texts[..class_segments].join(".")
                    } else {
                        texts[class_segments - 1].clone()
                    },
                    span(fid, dot_pos(class_segments - 2), import_end),
                ));
            }
            let mut chain: Vec<(ClassId, usize)> = Vec::new();
            let mut current = Some(class);
            let mut segment = class_segments;
            while let Some(c) = current
                && segment >= 2
            {
                chain.push((c, segment - 1));
                current = if self.class_index(c).is_some() {
                    None
                } else {
                    match model.complete(c).map(|i| i.nesting) {
                        Ok(Nesting::Member { outer }) => Some(outer),
                        _ => None,
                    }
                };
                segment -= 1;
            }
            for (c, seg) in chain.into_iter().rev() {
                let Some(flags) = (self.class_index(c).is_none())
                    .then(|| model.complete(c).ok().map(|i| i.flags))
                    .flatten()
                else {
                    continue;
                };
                if self.options.ecj.active
                    || !flags.contains(Flags::PREVIEW_API)
                    || crate::modules::participates_in_preview(model, c, file.module)
                {
                    continue;
                }
                let at = span(fid, dot_pos(seg - 1), import_end);
                let simple = if self.syms.raw {
                    texts[..=seg].join(".")
                } else {
                    texts[seg].clone()
                };
                let last = seg == class_segments - 1;
                if flags.contains(Flags::PREVIEW_REFLECTIVE) {
                    if import.is_static() || !last {
                        scope.diagnostics.push(
                            Diagnostic::warning(messages::IS_PREVIEW_REFLECTIVE)
                                .arg(simple)
                                .lint("preview")
                                .at(at),
                        );
                    }
                } else if !self.options.preview {
                    scope
                        .diagnostics
                        .push(Diagnostic::error(messages::IS_PREVIEW).arg(simple).at(at));
                } else {
                    scope.uses_preview = true;
                    if import.is_static() || !last {
                        scope.diagnostics.push(
                            Diagnostic::warning(messages::IS_PREVIEW_WARN)
                                .arg(simple)
                                .lint("preview")
                                .at(at),
                        );
                    }
                }
            }
            if (import.is_static() || !import.is_on_demand())
                && class_segments >= 2
                && let Some(d) = bad_class_file(
                    model,
                    class,
                    span(fid, dot_pos(class_segments - 2), import_end),
                )
            {
                scope.diagnostics.push(d);
                if import.is_static() && !import.is_on_demand() {
                    let start = import.syntax().text_range().start();
                    scope.diagnostics.push(
                        Diagnostic::error(messages::STATIC_IMPORT_ONLY_CLASSES)
                            .at(span(fid, start, import_end)),
                    );
                }
                if import.is_static() || self.options.javac < 27 {
                    continue;
                }
            }
            if import.is_static() {
                let start = import.syntax().text_range().start();
                let import_at = span(fid, start, import_end);
                if import.is_on_demand() {
                    if !self.options.ecj.active
                        && let Ok(info) = model.complete(class)
                    {
                        for &member_class in &info.member_classes {
                            if !(is_bad_class_file(model, member_class)
                                || matches!(model.source(member_class), ClassSource::Missing))
                            {
                                continue;
                            }
                            let simple = model
                                .class_name(member_class)
                                .as_str()
                                .rsplit('$')
                                .next()
                                .map(Symbol::intern)
                                .unwrap_or(Symbol::intern(""));
                            if !self.field_uses_type(file_index, simple.as_str()) {
                                if is_bad_class_file(model, member_class) {
                                    if let Some(d) = bad_class_file(model, member_class, import_at)
                                    {
                                        scope.diagnostics.push(d);
                                    }
                                } else {
                                    scope.diagnostics.push(missing_class_file(
                                        model,
                                        member_class,
                                        import_at,
                                    ));
                                }
                                scope.erroneous.push(simple);
                            }
                        }
                    }
                    if !self.options.ecj.active && is_binary_class(model, class) {
                        scope.diagnostics.extend(missing_lookup_access(
                            model,
                            &imported_supertypes_missing(model, class),
                            import_at,
                        ));
                    }
                    scope.star_order.push((true, scope.static_on_demand.len()));
                    scope.static_on_demand.push(class);
                } else {
                    let member = Symbol::intern(&texts[texts.len() - 1]);
                    scope.static_single.push((class, member));
                    scope.static_by_name.entry(member).or_default().push(class);
                    scope.static_single_at.push(import_at);
                    let static_type = |c: ClassId| {
                        self.static_member_type(model, c)
                            && self.import_accessible(model, c, file.package, file.module)
                    };
                    let member_type =
                        self.checked_member_type(model, class, member, true, &static_type);
                    if let MemberType::Found(t) = member_type
                        && !static_type(t)
                        && (is_bad_class_file(model, t)
                            || matches!(model.source(t), ClassSource::Missing))
                    {
                        if !self.options.ecj.active
                            && self.field_uses_type(file_index, member.as_str())
                        {
                            imported.push((true, t, member, import_at, import.clone()));
                        } else if !self.options.ecj.active {
                            if is_bad_class_file(model, t) {
                                if let Some(d) = bad_class_file(model, t, import_at) {
                                    scope.diagnostics.push(d);
                                }
                            } else {
                                scope
                                    .diagnostics
                                    .push(missing_class_file(model, t, import_at));
                            }
                            scope.erroneous.push(member);
                        }
                    } else {
                        let types = match member_type {
                            MemberType::NotFound => [None, None],
                            MemberType::Found(t) => [Some(t).filter(|&t| static_type(t)), None],
                            MemberType::Ambiguous(a, b) => [Some(a), Some(b)],
                        };
                        for t in types.into_iter().flatten() {
                            imported.push((true, t, member, import_at, import.clone()));
                        }
                    }
                }
            } else {
                let simple = Symbol::intern(&texts[texts.len() - 1]);
                scope.single.entry(simple).or_insert(class);
                let start = import.syntax().text_range().start();
                imported.push((
                    false,
                    class,
                    simple,
                    span(fid, start, import_end),
                    import.clone(),
                ));
            }
        }
        let mut ordinary: Vec<(Symbol, ClassId)> = Vec::new();
        let mut statics: Vec<(Symbol, ClassId)> = Vec::new();
        for (is_static, class, simple, at, import) in imported {
            let clash = |list: &[(Symbol, ClassId)]| {
                list.iter()
                    .find(|(n, c)| *n == simple && *c != class)
                    .map(|(_, c)| *c)
            };
            let shown = |c: ClassId| match self.class_index(c) {
                Some(i) if self.syms.raw || self.options.ecj.active => self.source_class_name(i),
                _ => types.class_display(c),
            };
            let written = || {
                let tokens = import.syntax().descendants_with_tokens();
                let names = tokens.filter_map(|e| e.into_token());
                let names: Vec<_> = names.filter(|t| t.kind() == IDENT).collect();
                let range = names.first()?.text_range();
                let range = range.cover(names.last()?.text_range());
                let names: Vec<_> = names.iter().map(|t| t.text()).collect();
                let written = (names.join("."), Span::new(at.file, range));
                self.options.ecj.active.then_some(written)
            };
            if let Some(c) = clash(&ordinary) {
                if !is_static && !self.options.ecj.active {
                    scope.conflicting_single.push((simple, class));
                }
                let (shown, at) = written().unwrap_or_else(|| (shown(c), at));
                scope.diagnostics.push(
                    Diagnostic::error(messages::ALREADY_DEFINED_SINGLE_IMPORT)
                        .arg(shown)
                        .at(at),
                );
            } else if let Some(c) = (!is_static).then(|| clash(&statics)).flatten() {
                let (shown, at) = written().unwrap_or_else(|| (shown(c), at));
                scope.diagnostics.push(
                    Diagnostic::error(messages::ALREADY_DEFINED_STATIC_SINGLE_IMPORT)
                        .arg(shown)
                        .at(at),
                );
            } else if let Some(&own) = file.classes.iter().find(|&&i| {
                self.classes()[i].simple_name == simple && self.classes()[i].id != class
            }) {
                let (shown, at) = written().unwrap_or_else(|| (self.source_class_name(own), at));
                scope.diagnostics.push(
                    Diagnostic::error(messages::ALREADY_DEFINED_THIS_UNIT)
                        .arg(shown)
                        .at(at),
                );
            }
            if is_static {
                statics.push((simple, class));
            } else {
                ordinary.push((simple, class));
            }
        }
        let package = file.package.as_str();
        if !package.is_empty() {
            for &i in &file.classes {
                let class = &self.classes()[i];
                if class.kind != NestKind::Top {
                    continue;
                }
                let full = format!("{package}/{}", class.simple_name);
                let prefix = format!("{full}/");
                let exported = |f: &FileData| {
                    f.package.as_str() == full
                        && model.reads(file.module).contains(&f.module)
                        && model.exports(f.module, f.package, file.module)
                };
                let ecj = self.options.ecj.active;
                let package_exists = if ecj {
                    let in_sources = self.files.iter().any(|f| {
                        f.module == file.module
                            && (f.package.as_str() == full
                                || f.package.as_str().starts_with(&prefix))
                    });
                    !in_sources && model.package_exists(model.lookup_package(file.module, &full))
                } else {
                    model.module_package_exists(file.module, &full)
                };
                let exists = self.files.iter().enumerate().any(|(k, f)| {
                    if f.module == file.module {
                        (!ecj || k < file_index)
                            && (f.package.as_str() == full
                                || f.package.as_str().starts_with(&prefix))
                    } else {
                        exported(f)
                    }
                }) || package_exists;
                if exists {
                    let ecj_name = self
                        .class_node(i)
                        .and_then(|n| crate::check::ecj_type_name_range(&n))
                        .filter(|_| self.options.ecj.active);
                    let (shown, at) = match ecj_name {
                        Some(r) => (class.simple_name.to_string(), Span::new(fid, r)),
                        None => {
                            let pos = self.class_pos(i);
                            (self.class_symbol(model, class.id), span(fid, pos, pos))
                        }
                    };
                    scope.diagnostics.push(
                        Diagnostic::error(messages::CLASH_WITH_PKG_OF_SAME_NAME)
                            .arg(self.kind_name(model, class.id))
                            .arg(shown)
                            .at(at),
                    );
                }
            }
        }
        let enter_time_names: Vec<Vec<String>> = if empty_packages.is_empty() {
            Vec::new()
        } else {
            self.enter_time_qualified_names(file_index, &scope)
        };
        for (package, at) in empty_packages {
            let prefix = format!("{package}/");
            let child = |name: Symbol| name.as_str().starts_with(&prefix);
            let observable = self.files.iter().any(|f| child(f.package))
                || scope.on_demand.iter().copied().any(child)
                || scope
                    .single
                    .values()
                    .chain(&scope.static_on_demand)
                    .chain(scope.static_single.iter().map(|(class, _)| class))
                    .any(|&class| child(model.package_name(model.class_package(class))))
                || enter_time_names.iter().any(|segments| {
                    self.name_passes_through(model, file.module, &package, segments)
                });
            if !observable {
                scope.unobservable_packages.push(
                    Diagnostic::error(messages::PACKAGE_DOES_NOT_EXIST)
                        .arg(package.replace('/', "."))
                        .at(at),
                );
            }
        }
        scope
    }

    fn class_named(&self, module: ModuleId, internal: &str) -> Option<ClassId> {
        self.by_name
            .get()?
            .get(&(module, Symbol::intern(internal)))
            .copied()
    }

    fn enter_time_qualified_names(&self, file_index: usize, scope: &FileScope) -> Vec<Vec<String>> {
        let Some(&index) = self.files[file_index]
            .classes
            .iter()
            .find(|&&i| self.classes()[i].kind == NestKind::Top)
        else {
            return Vec::new();
        };
        let Some(decl) = self.decl(index) else {
            return Vec::new();
        };
        let mut names = Vec::new();
        if let Some(mods) = decl_modifiers(&decl) {
            for ann in mods.annotations() {
                annotation_names(&ann, &mut names);
            }
        }
        if let Some(tps) = self.decl_type_params(index) {
            bound_names(&tps, &mut names);
        }
        for ty in decl_base_types(&decl) {
            type_names(&ty, &mut names);
        }
        let mut member_names = Vec::new();
        for member in self.members(index) {
            match member {
                ast::Member::FieldDecl(f) => {
                    if let Some(ty) = f.ty() {
                        type_names(&ty, &mut member_names);
                    }
                }
                ast::Member::MethodDecl(m) => callable_names(m.syntax(), &mut member_names),
                ast::Member::ConstructorDecl(c) => callable_names(c.syntax(), &mut member_names),
                _ => {}
            }
        }
        names.extend(member_names.into_iter().filter(|name| {
            self.member_classes_named(index, Symbol::intern(&name[0]))
                .is_none()
        }));
        names.retain(|name| {
            let Some(first) = name.first() else {
                return false;
            };
            let first = Symbol::intern(first);
            !scope.single.contains_key(&first)
                && !self.class_vars(index).iter().any(|&(n, _)| n == first)
                && !self.files[file_index].classes.iter().any(|&i| {
                    self.classes()[i].kind == NestKind::Top
                        && self.classes()[i].simple_name == first
                })
        });
        names
    }

    fn name_passes_through(
        &self,
        model: &Model,
        module: ModuleId,
        package: &str,
        segments: &[String],
    ) -> bool {
        let depth = package.split('/').count();
        if segments.len() <= depth || segments[..depth].join("/") != package {
            return false;
        }
        for i in 1..depth {
            let path = segments[..i].join("/");
            if self.class_resolvable(model, module, &path)
                || !self.package_reachable(model, module, &path)
            {
                return false;
            }
        }
        let path = segments[..=depth].join("/");
        self.class_resolvable(model, module, &path) || self.package_reachable(model, module, &path)
    }

    fn class_resolvable(&self, model: &Model, module: ModuleId, internal: &str) -> bool {
        model.find_class(module, internal).is_some() || self.class_named(module, internal).is_some()
    }

    pub(crate) fn package_reachable(&self, model: &Model, module: ModuleId, path: &str) -> bool {
        model.package_exists(model.lookup_package(module, path))
            || model.package_prefix_exists(module, path)
    }

    pub fn javac_missing_outer(
        &self,
        model: &Model,
        c: ClassId,
    ) -> Option<(Vec<merapi_model::MissingOwner>, Symbol)> {
        if self.options.ecj.active || self.class_index(c).is_some() {
            return None;
        }
        if !matches!(model.source(c), merapi_model::ClassSource::ClassPath(_)) {
            return None;
        }
        let owners = model.missing_owners(c);
        if owners.is_empty() {
            return None;
        }
        let merapi_model::Nesting::Member { outer } = model.complete(c).ok()?.nesting else {
            return None;
        };
        Some((owners, model.class_name(outer)))
    }

    pub fn site_location(&self, model: &Model, class: ClassId) -> String {
        let Some(i) = self.class_index(class) else {
            return self.location(model, class);
        };
        let c = &self.classes()[i];
        if (!self.syms.raw && IMPORTS.with(|s| s.borrow().contains(&self.supers_key(c.file))))
            || (!self.options.ecj.active && self.anonymous_or_member(i))
        {
            return self.location(model, class);
        }
        let types = Types::new(model, &self.syms);
        let kind = if c.node.kind == ANNOTATION_TYPE_DECL {
            "@interface"
        } else if c.is_interface {
            "interface"
        } else {
            "class"
        };
        let mut out = match self.generic_location_type(i) {
            Some(_) if self.syms.raw => format!("{kind} {}", self.raw_generic_location(i)),
            Some(t) => format!("{kind} {}", types.display(&t)),
            None => self.location(model, class),
        };
        if self.syms.names
            && !self.syms.raw
            && !self.options.ecj.active
            && c.kind == NestKind::Local
            && c.has_outer_this
        {
            let mut outer = c.outer;
            let mut vars: Vec<TypeVarId> = Vec::new();
            while let Some(o) = outer {
                let enclosing = &self.classes()[o];
                vars.extend(self.class_vars(o).iter().map(|(_, v)| *v));
                outer = enclosing
                    .has_outer_this
                    .then_some(enclosing.outer)
                    .flatten();
            }
            if !vars.is_empty() {
                merapi_diag::names::open_hidden(&mut out);
                for v in vars {
                    merapi_diag::names::mark_part(&mut out);
                    out.push_str(&types.display(&Type::TypeVar(v)));
                }
                merapi_diag::names::close_group(&mut out);
            }
        }
        out
    }

    fn anonymous_prefix(&self, types: &Types<'_>, outer: Option<usize>) -> Option<String> {
        let o = outer?;
        let c = &self.classes()[o];
        match c.kind {
            NestKind::Anonymous => {
                if let Some(shown) = types.anonymous_outer_display(c.id) {
                    return Some(shown);
                }
                let sup = c
                    .anon_info()
                    .and_then(|a| a.interfaces.first().cloned().or(a.superclass))
                    .or_else(|| self.anon_super(o).map(Type::class))?;
                let shown = types.display(&sup);
                Some(if self.syms.raw {
                    format!("compiler.misc.anonymous.class: {shown}")
                } else {
                    format!("<anonymous {shown}>")
                })
            }
            NestKind::Member => self
                .anonymous_prefix(types, c.outer)
                .map(|p| format!("{p}.{}", c.simple_name)),
            _ => None,
        }
    }

    fn anonymous_or_member(&self, index: usize) -> bool {
        let mut current = index;
        for _ in 0..64 {
            let c = &self.classes()[current];
            match c.kind {
                NestKind::Anonymous => return true,
                NestKind::Member => match c.outer {
                    Some(o) => current = o,
                    None => return false,
                },
                _ => return false,
            }
        }
        false
    }

    pub fn location(&self, model: &Model, class: ClassId) -> String {
        let types = Types::new(model, &self.syms);
        match self.class_index(class) {
            Some(i) => {
                let c = &self.classes()[i];
                let kind = if c.node.kind == ANNOTATION_TYPE_DECL {
                    "@interface"
                } else if c.is_interface {
                    "interface"
                } else {
                    "class"
                };
                if !self.options.ecj.active {
                    if c.kind == NestKind::Anonymous {
                        return String::new();
                    }
                    if c.kind == NestKind::Member
                        && let Some(prefix) = self.anonymous_prefix(&types, c.outer)
                    {
                        let vars: Vec<String> = self
                            .class_vars(i)
                            .iter()
                            .map(|(n, v)| {
                                if self.syms.raw {
                                    n.to_string()
                                } else {
                                    types.display(&Type::TypeVar(*v))
                                }
                            })
                            .collect();
                        if !vars.is_empty() {
                            return format!(
                                "{kind} {prefix}.{}<{}>",
                                c.simple_name,
                                vars.join(",")
                            );
                        }
                        return format!("{kind} {prefix}.{}", c.simple_name);
                    }
                }
                if self.syms.raw {
                    return format!("{kind} {}", self.source_class_name(i));
                }
                if self.syms.names
                    && !IMPORTS.with(|s| s.borrow().contains(&self.supers_key(c.file)))
                    && model.complete(c.id).is_ok()
                {
                    let mut out = format!("{kind} ");
                    merapi_diag::names::mark_class(
                        &mut out,
                        c.id.index(),
                        merapi_diag::names::Form::Display,
                    );
                    return out;
                }
                let classes = self.classes();
                let mut current = c;
                let mut name = current.simple_name.to_string();
                while current.kind == NestKind::Member
                    && current.has_outer_this
                    && let Some(o) = current.outer
                {
                    current = &classes[o];
                    name = format!("{}.{name}", current.simple_name);
                }
                format!("{kind} {name}")
            }
            None => types.location(class),
        }
    }

    fn field_uses_type(&self, file_index: usize, name: &str) -> bool {
        let root = SyntaxNode::new_root(self.files[file_index].green.clone());
        root.descendants()
            .filter(|n| n.kind() == FIELD_DECL)
            .any(|field| {
                field.children().filter_map(ast::Type::cast).any(|ty| {
                    let text = ty.syntax().text().to_string();
                    text.trim() == name
                })
            })
    }

    fn flat_import_name(&self, model: &Model, class: ClassId, name: &str) -> bool {
        name.contains('$') && match self.class_index(class) {
            Some(i) => self.classes()[i].kind != NestKind::Top,
            None => model.complete(class).is_ok_and(
                |i| matches!(i.nesting, Nesting::Member { outer } if model.complete(outer).is_ok()),
            ),
        }
    }

    fn nested_import_access(&self, model: &Model, class: ClassId, at: Span) -> Option<Diagnostic> {
        let declaring = self.outer_class(model, class)?;
        let flags = self.type_access_flags(model, class)?;
        let types = Types::new(model, &self.syms);
        let shown = |c| {
            if self.syms.raw {
                self.canonical_name(model, c)
            } else {
                types.class_display(c)
            }
        };
        let key = if flags.contains(Flags::PUBLIC) {
            messages::NOT_DEF_ACCESS_CLASS_INTF
        } else if flags.contains(Flags::PRIVATE) {
            messages::PRIVATE_ACCESS
        } else if flags.contains(Flags::PROTECTED) {
            messages::PROTECTED_ACCESS
        } else {
            messages::CLASS_NOT_PUBLIC
        };
        Some(
            Diagnostic::error(key)
                .arg(shown(class))
                .arg(shown(declaring))
                .at(at),
        )
    }

    fn raw_site(&self, model: &Model, t: &Type) -> String {
        let types = Types::new(model, &self.syms);
        match t {
            Type::Class(c) => {
                let name = types.display(&Type::class(c.class));
                let base = match &c.outer {
                    Some(o) => format!(
                        "{}.{}",
                        self.raw_site(model, o),
                        name.rsplit('.').next().unwrap_or_default()
                    ),
                    None => name,
                };
                if c.args.is_empty() {
                    return base;
                }
                let args: Vec<String> = c.args.iter().map(|a| self.raw_site(model, a)).collect();
                format!("{base}<{}>", args.join(","))
            }
            Type::TypeVar(v) => self
                .class_index(v.class)
                .and_then(|i| self.class_vars(i).iter().find(|(_, id)| id == v))
                .map_or_else(|| types.display(t), |(n, _)| n.to_string()),
            Type::Wildcard(w) => match &**w {
                merapi_model::Wildcard::Unbounded => "?".to_string(),
                merapi_model::Wildcard::Extends(b) => {
                    format!("? extends {}", self.raw_site(model, b))
                }
                merapi_model::Wildcard::Super(b) => format!("? super {}", self.raw_site(model, b)),
            },
            _ => types.display(t),
        }
    }

    fn raw_generic_location(&self, index: usize) -> String {
        let class = &self.classes()[index];
        let vars = self.class_vars(index);
        let args = if vars.is_empty() {
            String::new()
        } else {
            let names: Vec<&str> = vars.iter().map(|(n, _)| n.as_str()).collect();
            format!("<{}>", names.join(","))
        };
        match class.outer {
            Some(o) if class.kind == NestKind::Member && class.has_outer_this => {
                format!(
                    "{}.{}{args}",
                    self.raw_generic_location(o),
                    class.simple_name
                )
            }
            _ => format!("{}{args}", self.source_class_name(index)),
        }
    }

    pub(crate) fn generic_location_type(&self, index: usize) -> Option<Type> {
        let class = &self.classes()[index];
        let outer = if class.kind == NestKind::Member && class.has_outer_this {
            class.outer.and_then(|o| self.generic_location_type(o))
        } else {
            None
        };
        let args: Vec<Type> = self
            .class_vars(index)
            .iter()
            .map(|(_, v)| Type::TypeVar(*v))
            .collect();
        if args.is_empty() && outer.is_none() {
            return None;
        }
        Some(Type::parameterized(class.id, args, outer))
    }

    pub(crate) fn generic_with_outers(&self, index: usize) -> bool {
        let mut current = Some(index);
        while let Some(i) = current {
            if !self.class_vars(i).is_empty() {
                return true;
            }
            let class = &self.classes()[i];
            current = if class.has_outer_this {
                class.outer
            } else {
                None
            };
        }
        false
    }

    pub(crate) fn source_class_name(&self, index: usize) -> String {
        let classes = self.classes();
        let mut current = &classes[index];
        let mut name = current.simple_name.to_string();
        while current.kind == NestKind::Member
            && let Some(o) = current.outer
        {
            current = &classes[o];
            name = format!("{}.{name}", current.simple_name);
        }
        let package = self.files[current.file].package.as_str();
        if self.syms.raw && current.kind == NestKind::Top && !package.is_empty() {
            name = format!("{}.{name}", package.replace('/', "."));
        }
        name
    }

    pub fn class_symbol(&self, model: &Model, class: ClassId) -> String {
        match self.class_index(class) {
            Some(i) if self.syms.raw => self.source_class_name(i),
            _ => Types::new(model, &self.syms).class_symbol(class),
        }
    }

    pub fn header(&self, model: &Model, index: usize) -> Option<&Header> {
        let class = &self.classes()[index];
        let _ = model.complete(class.id);
        class.header.get()
    }

    fn supers_key(&self, index: usize) -> (usize, usize) {
        (std::ptr::from_ref(self).addr(), index)
    }

    pub fn entering(&self, index: usize) -> bool {
        let key = self.supers_key(index);
        SUPERS.with(|s| s.borrow().contains(&key))
    }

    pub fn supers(&self, model: &Model, index: usize) -> &Supers {
        static ENTERING: Supers = Supers {
            superclass: None,
            interfaces: Vec::new(),
            diagnostics: Vec::new(),
            superclass_error: false,
            erroneous_superclass: false,
        };
        let class = &self.classes()[index];
        if class.supers.get().is_none()
            && (self.entering(index)
                || (class.kind == NestKind::Anonymous && class.anon.read().is_none()))
        {
            return &ENTERING;
        }
        if let Some(supers) = class.supers.get() {
            return supers;
        }
        let reentered = REENTERED_IMPORTS.with(std::cell::Cell::get);
        SUPERS.with(|s| s.borrow_mut().push(self.supers_key(index)));
        let out = self.compute_supers(model, index);
        SUPERS.with(|s| {
            s.borrow_mut().pop();
        });
        if REENTERED_IMPORTS.with(std::cell::Cell::get) != reentered {
            return &ENTERING;
        }
        for index in self.source_supertypes(&out.superclass, &out.interfaces) {
            self.classes()[index]
                .inherited
                .store(true, std::sync::atomic::Ordering::Relaxed);
        }
        class.supers.get_or_init(|| out)
    }

    pub fn import_accessible(
        &self,
        model: &Model,
        class: ClassId,
        package: Symbol,
        module: ModuleId,
    ) -> bool {
        self.import_access(model, class, package, module)
            .unwrap_or(true)
    }

    pub fn import_access(
        &self,
        model: &Model,
        class: ClassId,
        package: Symbol,
        module: ModuleId,
    ) -> Option<bool> {
        let flags = self.type_access_flags(model, class)?;
        if flags.contains(Flags::PUBLIC) {
            return Some(true);
        }
        if flags.contains(Flags::PRIVATE) {
            return Some(false);
        }
        Some(model.class_package(class) == model.lookup_package(module, package.as_str()))
    }

    pub(crate) fn type_access_flags(&self, model: &Model, class: ClassId) -> Option<Flags> {
        Some(match self.class_index(class) {
            Some(i) => {
                let c = &self.classes()[i];
                let declared =
                    modifier_flags(self.decl(i).as_ref().and_then(decl_modifiers).as_ref());
                if c.outer.is_some_and(|o| self.classes()[o].is_interface) {
                    Flags(declared.0 | Flags::PUBLIC.0)
                } else {
                    declared
                }
            }
            None => model.complete(class).ok()?.flags,
        })
    }

    pub fn static_member_type(&self, model: &Model, class: ClassId) -> bool {
        match self.class_index(class) {
            Some(i) => {
                let c = &self.classes()[i];
                c.is_interface
                    || matches!(c.node.kind, ENUM_DECL | RECORD_DECL)
                    || c.outer.is_some_and(|o| self.classes()[o].is_interface)
                    || modifier_flags(self.decl(i).as_ref().and_then(decl_modifiers).as_ref())
                        .contains(Flags::STATIC)
            }
            None => model.complete(class).is_ok_and(|info| {
                info.flags.intersects(Flags(
                    Flags::STATIC.0 | Flags::INTERFACE.0 | Flags::ENUM.0 | Flags::RECORD.0,
                ))
            }),
        }
    }

    pub fn canonical_name(&self, model: &Model, class: ClassId) -> String {
        let mut names = Vec::new();
        let mut current = class;
        loop {
            if let Some(i) = self.class_index(current) {
                let c = &self.classes()[i];
                names.push(c.simple_name.to_string());
                match c.outer {
                    Some(o) if c.kind == NestKind::Member => current = self.classes()[o].id,
                    _ => break,
                }
                continue;
            }
            match model.complete(current) {
                Ok(info) if !info.simple_name.as_str().is_empty() => {
                    names.push(info.simple_name.to_string());
                    match info.nesting {
                        Nesting::Member { outer } => current = outer,
                        _ => break,
                    }
                }
                _ => {
                    let binary = model.class_name(current);
                    let simple = binary.as_str().rsplit('/').next().unwrap_or_default();
                    names.push(simple.to_string());
                    break;
                }
            }
        }
        names.reverse();
        let package = model
            .package_name(model.class_package(current))
            .as_str()
            .replace('/', ".");
        if package.is_empty() {
            names.join(".")
        } else {
            format!("{package}.{}", names.join("."))
        }
    }

    fn outer_of(&self, model: &Model, class: ClassId) -> Option<ClassId> {
        match self.class_index(class) {
            Some(i) => {
                let c = &self.classes()[i];
                c.outer
                    .filter(|_| c.kind == NestKind::Member)
                    .map(|o| self.classes()[o].id)
            }
            None => match model.complete(class).map(|i| i.nesting) {
                Ok(Nesting::Member { outer }) => Some(outer),
                _ => None,
            },
        }
    }

    fn kind_name(&self, model: &Model, class: ClassId) -> &'static str {
        if let Some(i) = self.class_index(class) {
            let c = &self.classes()[i];
            return match c.node.kind {
                ENUM_DECL => "enum",
                RECORD_DECL => "record",
                INTERFACE_DECL => "interface",
                _ => "class",
            };
        }
        match model.complete(class) {
            Ok(info) if info.flags.contains(Flags::ENUM) => "enum",
            Ok(info) if info.flags.contains(Flags::RECORD) => "record",
            Ok(info)
                if info.flags.contains(Flags::INTERFACE)
                    && !info.flags.contains(Flags::ANNOTATION) =>
            {
                "interface"
            }
            _ => "class",
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn static_importable(
        &self,
        model: &Model,
        origin: ClassId,
        current: ClassId,
        name: Symbol,
        package: Symbol,
        module: ModuleId,
        visited: &mut Vec<ClassId>,
    ) -> bool {
        if visited.contains(&current) || visited.len() > 256 {
            return false;
        }
        visited.push(current);
        let Ok(info) = model.complete(current) else {
            return true;
        };
        let importing = model.lookup_package(module, package.as_str());
        let member = |flags: Flags, method: bool| {
            current == origin
                || !flags.contains(Flags::PRIVATE)
                    && !(method && info.is_interface())
                    && (flags.intersects(Flags(Flags::PUBLIC.0 | Flags::PROTECTED.0))
                        || info.is_interface()
                        || model.class_package(current) == model.class_package(origin))
        };
        let accessible = |flags: Flags| {
            flags.contains(Flags::PUBLIC)
                || !flags.contains(Flags::PRIVATE) && model.class_package(current) == importing
        };
        let fields = info.fields.iter().any(|f| {
            f.name == name
                && f.flags.contains(Flags::STATIC)
                && accessible(f.flags)
                && member(f.flags, false)
        });
        let methods = info.methods.iter().any(|m| {
            m.name == name
                && m.flags.contains(Flags::STATIC)
                && accessible(m.flags)
                && member(m.flags, true)
        });
        let types = info
            .member_classes
            .iter()
            .zip(info.member_names.iter())
            .filter(|(_, n)| **n == Some(name))
            .any(|(c, _)| {
                is_bad_class_file(model, *c)
                    || matches!(model.source(*c), ClassSource::Missing)
                    || (self.static_member_type(model, *c)
                        && self.import_accessible(model, *c, package, module)
                        && (current == origin
                            || model.complete(*c).is_ok_and(|i| member(i.flags, false))))
            });
        if fields || methods || types {
            return true;
        }
        let supers: Vec<ClassId> = info.supertype_ids().collect();
        supers
            .into_iter()
            .any(|s| self.static_importable(model, origin, s, name, package, module, visited))
    }

    pub fn static_import_diagnostics(&self, model: &Model, file: usize) -> Vec<Diagnostic> {
        let scope = self.scope(model, file);
        let data = &self.files[file];
        let mut out = Vec::new();
        for ((class, name), at) in scope.static_single.iter().zip(&scope.static_single_at) {
            if self.options.ecj.active
                && !self.hierarchy_missing(model, *class).is_empty()
                && let Some((missing, referencing)) = ecj_superclass_missing(model, *class)
            {
                let types = Types::new(model, &self.syms);
                let mut d = Diagnostic::error(messages::INDIRECTLY_REFERENCED_MISSING_TYPE);
                if referencing == *class {
                    d = d
                        .arg(types.raw_class_name(missing))
                        .arg(types.raw_class_name(referencing))
                        .at(Span::new(at.file, TextRange::empty(TextSize::from(0))));
                }
                let order = (
                    (1u64 << 60) | ((file as u64) << 32),
                    ECJ_INDIRECT_RESOLUTION,
                    TextSize::from(0),
                    0,
                    String::new(),
                    TextSize::from(0),
                );
                self.ecj_indirect_first(missing, order, d);
            }
            if !self.options.ecj.active && is_binary_class(model, *class) {
                let missing = imported_supertypes_missing(model, *class);
                if let Some(d) = missing_lookup_access(model, &missing, *at) {
                    out.push(d);
                    continue;
                }
            }
            if !self.static_importable(
                model,
                *class,
                *class,
                *name,
                data.package,
                data.module,
                &mut Vec::new(),
            ) {
                out.push(
                    Diagnostic::error(messages::CANT_RESOLVE_STATIC_IMPORT)
                        .arg(name.as_str())
                        .arg(self.location(model, *class))
                        .arg(format!(
                            "{}.{}",
                            self.canonical_name(model, *class),
                            name.as_str()
                        ))
                        .at(match self.options.ecj.active {
                            true => crate::ecj_spans::imported_name(&data.green, *at),
                            false => *at,
                        }),
                );
            }
        }
        out.extend(scope.unobservable_packages.iter().cloned());
        out
    }

    pub fn static_import_valid(
        &self,
        model: &Model,
        file: usize,
        class: ClassId,
        name: Symbol,
    ) -> bool {
        let data = &self.files[file];
        self.static_importable(
            model,
            class,
            class,
            name,
            data.package,
            data.module,
            &mut Vec::new(),
        )
    }

    pub fn ambiguity_args(&self, model: &Model, name: &str, a: ClassId, b: ClassId) -> Vec<String> {
        let describe = |c: ClassId| {
            let kind = self.kind_name(model, c);
            let qualified = self.canonical_name(model, c);
            let location = match self.outer_of(model, c) {
                Some(outer) => {
                    let outer_name = self.canonical_name(model, outer);
                    let package = model
                        .package_name(model.class_package(outer))
                        .as_str()
                        .replace('/', ".");
                    if self.syms.raw {
                        return (format!("{kind} {qualified}"), outer_name);
                    }
                    outer_name
                        .strip_prefix(&format!("{package}."))
                        .unwrap_or(&outer_name)
                        .to_string()
                }
                None => model
                    .package_name(model.class_package(c))
                    .as_str()
                    .replace('/', "."),
            };
            (format!("{kind} {qualified}"), location)
        };
        let (first, first_location) = describe(a);
        let (second, second_location) = describe(b);
        vec![
            name.to_string(),
            first,
            first_location,
            second,
            second_location,
        ]
    }

    #[cold]
    pub(crate) fn encloses_package(&self, package: &str) -> bool {
        let encloses = |p: &str| {
            p.strip_prefix(package)
                .is_some_and(|rest| rest.starts_with('/'))
        };
        !self.options.ecj.active
            && (encloses("java/lang") || self.files.iter().any(|f| encloses(f.package.as_str())))
    }

    pub(crate) fn source_flags(&self, model: &Model, id: ClassId) -> (bool, bool) {
        match self.class_index(id) {
            Some(i) => {
                let c = &self.classes()[i];
                let flags = modifier_flags(self.decl(i).as_ref().and_then(decl_modifiers).as_ref());
                let enum_final = c.node.kind == ENUM_DECL && !self.specialized_enum(i)
                    || c.node.kind == RECORD_DECL && !self.options.ecj.active;
                let value_final = flags.contains(Flags::VALUE_CLASS)
                    && !flags.contains(Flags::ABSTRACT)
                    && !c.is_interface;
                (
                    c.is_interface,
                    flags.contains(Flags::FINAL) || enum_final || value_final,
                )
            }
            None => {
                let types = Types::new(model, &self.syms);
                (types.is_interface(id), types.is_final(id))
            }
        }
    }

    pub(crate) fn javac_erroneous_ref(&self, index: usize, start: merapi_span::TextSize) -> bool {
        !self.options.ecj.active
            && self
                .cycles
                .get()
                .is_some_and(|cycles| cycles.javac_erroneous_refs.contains(&(index, start)))
    }

    fn duplicate_type_param_key(&self) -> merapi_diag::MessageKey {
        match self.options.ecj.active {
            true => crate::ecj_messages::DUPLICATE_TYPE_PARAMETER,
            false => messages::ALREADY_DEFINED_METHOD,
        }
    }

    fn compute_supers(&self, model: &Model, index: usize) -> Supers {
        let class = &self.classes()[index];
        if class.kind == NestKind::Anonymous {
            let anon_owned = class.anon_info();
            let anon = anon_owned.as_ref();
            return Supers {
                superclass: anon
                    .and_then(|a| a.superclass.clone())
                    .or_else(|| Some(self.syms.object_type())),
                interfaces: anon.map(|a| a.interfaces.clone()).unwrap_or_default(),
                diagnostics: Vec::new(),
                superclass_error: false,
                erroneous_superclass: false,
            };
        }
        let file = &self.files[class.file];
        let mut diagnostics = Vec::new();
        if let Some(tps) = self.decl_type_params(index) {
            for tok in duplicate_type_params(&tps) {
                diagnostics.push(
                    Diagnostic::error(self.duplicate_type_param_key())
                        .arg("type variable")
                        .arg(ast::token_name(&tok).to_string())
                        .arg(match self.decl(index) {
                            Some(ast::TypeDecl::InterfaceDecl(_)) => "interface",
                            Some(ast::TypeDecl::RecordDecl(_)) => "record",
                            Some(ast::TypeDecl::EnumDecl(_)) => "enum",
                            _ => "class",
                        })
                        .arg(match self.options.ecj.active {
                            true => self.source_class_name(index),
                            false => self.class_symbol(model, class.id),
                        })
                        .at(token_span(file.file, &tok)),
                );
            }
        }
        let mut scope = self.type_scope(model, index);
        scope.header = true;
        let scope = scope;
        let types = Types::new(model, &self.syms);
        let mut superclass = None;
        let mut superclass_error = false;
        let mut erroneous_superclass = false;
        let mut interfaces = Vec::new();
        let mut deferred_selects: Vec<Diagnostic> = Vec::new();
        if let Some(decl) = self.decl(index) {
            let (extends, implements) = match &decl {
                ast::TypeDecl::ClassDecl(d) => (d.extends_clause(), d.implements_clause()),
                ast::TypeDecl::InterfaceDecl(d) => (d.extends_clause(), None),
                ast::TypeDecl::EnumDecl(d) => (None, d.implements_clause()),
                ast::TypeDecl::RecordDecl(d) => (None, d.implements_clause()),
                _ => (None, None),
            };
            let repeated =
                |seen: &[Type], ty: &Type, node: &SyntaxNode, d: &mut Vec<Diagnostic>| -> bool {
                    let dup = seen.iter().any(|s| s.class_id() == ty.class_id());
                    if dup {
                        let has_args = node.children().any(|c| c.kind() == TYPE_ARGUMENTS);
                        let pos = match first_token(node, DOT) {
                            Some(dot) if !has_args => dot.text_range().start(),
                            _ => crate::annotate::type_tree_pos(node),
                        };
                        d.push(
                            Diagnostic::error(messages::REPEATED_INTERFACE)
                                .at(node_span(file.file, pos, node)),
                        );
                    }
                    dup
                };
            let header_missing = std::cell::RefCell::new(Vec::new());
            let check_super = |ty: &Type,
                               tref: &ast::Type,
                               want_interface: bool,
                               d: &mut Vec<Diagnostic>|
             -> bool {
                let node = tref.syntax();
                let Some(id) = ty.class_id() else {
                    if let Type::TypeVar(_) = ty
                        && self.options.ecj.active
                    {
                        d.push(
                            Diagnostic::error(messages::ECJ_TYPE_PARAMETER_AS_SUPERTYPE)
                                .arg(node.text().to_string().trim())
                                .at(Span::new(file.file, crate::unused::trimmed_range(node))),
                        );
                    } else if let Type::TypeVar(_) | Type::Primitive(_) = ty {
                        d.push(scope.type_found_req(ty, "class", node));
                    } else if let Type::Array(_) = ty {
                        let pos = crate::annotate::type_tree_pos(node);
                        d.push(
                            scope
                                .type_found_req(ty, "class", node)
                                .at(node_span(file.file, pos, node)),
                        );
                    }
                    return false;
                };
                let pos = if self.options.ecj.active {
                    node.text_range().start()
                } else {
                    node.children_with_tokens()
                        .filter_map(|e| e.into_token())
                        .filter(|t| t.kind() == DOT)
                        .last()
                        .map_or_else(|| node.text_range().start(), |t| t.text_range().start())
                };
                if let Some((owners, completed)) = self.javac_missing_outer(model, id) {
                    d.extend(missing_outer_access(
                        &owners,
                        completed,
                        node_span(file.file, pos, node),
                    ));
                    return true;
                }
                let (is_iface, is_final) = self.source_flags(model, id);
                let cycle_ref = self.options.ecj.active
                    && self.cycles.get().is_some_and(|cycles| {
                        cycles
                            .ecj_cycle_refs
                            .contains(&(index, node.text_range().start()))
                    });
                let erroneous_ref = !self.options.ecj.active
                    && self.cycles.get().is_some_and(|cycles| {
                        cycles
                            .javac_erroneous_refs
                            .contains(&(index, node.text_range().start()))
                    });
                if want_interface && !is_iface {
                    if !cycle_ref && !erroneous_ref {
                        d.push(
                            Diagnostic::error(messages::INTERFACE_EXPECTED)
                                .arg(types.display(ty))
                                .arg(class.simple_name.as_str())
                                .at(node_span(file.file, pos, node)),
                        );
                    }
                    return false;
                }
                if !want_interface && is_iface {
                    if !cycle_ref && !erroneous_ref {
                        d.push(
                            Diagnostic::error(messages::NO_INTERFACE_EXPECTED)
                                .arg(types.display(ty))
                                .arg(class.simple_name.as_str())
                                .at(node_span(file.file, pos, node)),
                        );
                    }
                    return false;
                }
                if self.options.ecj.active
                    && !want_interface
                    && !cycle_ref
                    && let Some(i) = self.class_index(id)
                    && self.classes()[i].node.kind == RECORD_DECL
                {
                    d.push(
                        Diagnostic::error(messages::ECJ_CANNOT_EXTEND_RECORD)
                            .arg(types.display(ty))
                            .arg(class.simple_name.as_str())
                            .at(crate::sealed::type_ref_span(file.file, tref)),
                    );
                }
                let sup_sealed = self.options.ecj.active
                    && match self.class_index(id) {
                        Some(i) => self.is_sealed(i),
                        None => model
                            .complete(id)
                            .is_ok_and(|i| i.flags.contains(Flags::SEALED)),
                    };
                if !want_interface && is_final && !sup_sealed && !cycle_ref && !erroneous_ref {
                    d.push(
                        Diagnostic::error(messages::CANT_INHERIT_FINAL)
                            .arg(types.display(ty))
                            .arg(class.simple_name.as_str())
                            .at(if self.options.ecj.active {
                                crate::sealed::type_ref_span(file.file, tref)
                            } else {
                                node_span(file.file, pos, node)
                            }),
                    );
                } else if !want_interface
                    && self.options.ecj.active
                    && !cycle_ref
                    && !crate::sealed::has_direct_wildcard(ty)
                    && is_reserved_superclass(model, id)
                {
                    let written = node.children().find(|c| c.kind() == TYPE_ARGUMENTS);
                    let written = written.map(|a| a.text().to_string()).unwrap_or_default();
                    d.push(
                        Diagnostic::error(messages::ECJ_CANNOT_EXTEND)
                            .arg(format!(
                                "{}{written}",
                                model
                                    .class_name(id)
                                    .as_str()
                                    .trim_start_matches("java/lang/")
                            ))
                            .arg(class.simple_name.as_str())
                            .at(crate::sealed::type_ref_span(file.file, tref)),
                    );
                    return false;
                } else if !want_interface
                    && !self.options.ecj.active
                    && model.class_name(id).as_str() == "java/lang/Record"
                    && !node.children().any(|c| c.kind() == ANNOTATION)
                    && let Some(decl) = self.decl(index)
                {
                    let at = decl_keyword_pos(&decl);
                    d.push(
                        Diagnostic::error(messages::INVALID_SUPERTYPE_RECORD)
                            .arg(types.display(&Type::class(id)))
                            .at(node_span(file.file, at, decl.syntax())),
                    );
                } else if self.options.ecj.active
                    && !cycle_ref
                    && crate::sealed::has_direct_wildcard(ty)
                {
                    let short = crate::unused::Short(model).short_type(ty);
                    let short = if short == class.simple_name.as_str() {
                        crate::lints::qualified_name(model, id)
                    } else {
                        short
                    };
                    d.push(
                        Diagnostic::error(messages::SUPER_TYPE_USING_WILDCARD)
                            .arg(short)
                            .arg(class.simple_name.as_str())
                            .at(crate::sealed::type_ref_span(file.file, tref)),
                    );
                }
                if !self.options.ecj.active {
                    let at = node_span(file.file, pos, node);
                    for problem in model.supertype_problems(id, index) {
                        match problem {
                            merapi_model::SupertypeProblem::Cycle(c) => d.push(
                                Diagnostic::error(messages::CYCLIC_INHERITANCE)
                                    .arg(types.display(&Type::class(c)))
                                    .at(at),
                            ),
                            merapi_model::SupertypeProblem::Bad(bad) => {
                                d.extend(bad_class_file(model, bad, at));
                            }
                        }
                    }
                    let missing = javac_noncyclic_missing(model, id);
                    if !missing.is_empty() {
                        d.extend(missing_lookup_access(model, &missing, at));
                        let again = crate::annotate::type_tree_pos(node);
                        header_missing.borrow_mut().push((
                            id,
                            missing,
                            node_span(file.file, again, node),
                        ));
                    }
                }
                true
            };
            let closes_cycle = |t: &ast::Type| {
                self.options.ecj.active
                    && self.cycles.get().is_some_and(|cycles| {
                        cycles
                            .ecj_cycle_refs
                            .contains(&(index, t.syntax().text_range().start()))
                    })
            };
            let resolve_and_check = |scope: &TypeScope<'_>,
                                     t: &ast::Type,
                                     want_interface: bool,
                                     diagnostics: &mut Vec<Diagnostic>,
                                     deferred_selects: &mut Vec<Diagnostic>|
             -> (Type, bool) {
                if self.options.ecj.active {
                    let ty = scope.resolve_super_type(t, diagnostics);
                    let ok = check_super(&ty, t, want_interface, diagnostics);
                    return (ty, ok && !closes_cycle(t));
                }
                let base_pass = matches!(
                    t,
                    ast::Type::ClassType(ct) if ct.type_arguments().is_some()
                        || ct.qualifier().is_some_and(|q| {
                            has_type_arguments(&ast::Type::ClassType(q))
                        })
                );
                let mut header_diags = Vec::new();
                let header_ty = if base_pass {
                    scope
                        .resolve_supertype_header(t, &mut header_diags)
                        .unwrap_or(Type::Error)
                } else {
                    let ty = scope.resolve_super_type(t, &mut header_diags);
                    if want_interface
                        && matches!(ty, Type::Error)
                        && let Some(&id) = self.cycles.get().and_then(|cycles| {
                            cycles
                                .inherited_interfaces
                                .get(&(index, t.syntax().text_range().start()))
                        })
                    {
                        header_diags.retain(|d| d.key != messages::CANT_RESOLVE_TYPE);
                        Type::class(id)
                    } else {
                        ty
                    }
                };
                let (ty, rest, deferred) = if base_pass {
                    let mut full = Vec::new();
                    let prev = SUPERTYPE_STATIC_SELECT.with(|s| s.replace(Some(Vec::new())));
                    let ty = scope.resolve_super_type(t, &mut full);
                    let deferred = SUPERTYPE_STATIC_SELECT
                        .with(|s| s.replace(prev))
                        .unwrap_or_default();
                    for h in &header_diags {
                        if let Some(pos) = full.iter().position(|d| d == h) {
                            full.remove(pos);
                        }
                    }
                    (ty, full, deferred)
                } else {
                    (header_ty.clone(), Vec::new(), Vec::new())
                };
                let checked = match header_ty.class_id().or_else(|| ty.class_id()) {
                    Some(id) => Type::class(id),
                    None => ty.clone(),
                };
                let mut sup = Vec::new();
                let wildcard = match &ty {
                    Type::Class(c) => c.args.iter().find(|a| matches!(a, Type::Wildcard(_))),
                    _ => None,
                };
                let ok = match wildcard {
                    Some(w) => {
                        let node = t.syntax();
                        let at = node_span(file.file, crate::attr::start(node), node);
                        sup.push(
                            Diagnostic::error(messages::TYPE_FOUND_REQ_EXACT)
                                .arg(types.display(w))
                                .at(at),
                        );
                        false
                    }
                    None => check_super(&checked, t, want_interface, &mut sup),
                };
                let blocking_base = sup.iter().any(|d| {
                    d.key == messages::INTERFACE_EXPECTED
                        || d.key == messages::NO_INTERFACE_EXPECTED
                });
                let final_positions: Vec<TextSize> = sup
                    .iter()
                    .filter(|d| d.key == messages::CANT_INHERIT_FINAL)
                    .filter_map(|d| d.primary.as_ref().map(|label| label.span.range.start()))
                    .collect();
                diagnostics.extend(header_diags);
                diagnostics.extend(sup);
                diagnostics.extend(rest);
                if !blocking_base {
                    deferred_selects.extend(deferred.into_iter().filter(|d| {
                        !d.primary.as_ref().is_some_and(|label| {
                            final_positions.contains(&label.span.range.start())
                        })
                    }));
                }
                let ok = ok && !matches!(ty, Type::Error);
                (ty, ok)
            };
            if class.is_interface {
                if let Some(ext) = extends {
                    for t in ext.types() {
                        let (ty, ok) = resolve_and_check(
                            &scope,
                            &t,
                            true,
                            &mut diagnostics,
                            &mut deferred_selects,
                        );
                        if ok && !repeated(&interfaces, &ty, t.syntax(), &mut diagnostics) {
                            interfaces.push(ty);
                        }
                    }
                }
            } else {
                if let Some(ext) = extends
                    && let Some(t) = ext.types().next()
                {
                    let (ty, ok) = resolve_and_check(
                        &scope,
                        &t,
                        false,
                        &mut diagnostics,
                        &mut deferred_selects,
                    );
                    erroneous_superclass = matches!(ty, Type::Error);
                    if ok {
                        superclass = Some(ty);
                    } else {
                        superclass_error = !closes_cycle(&t);
                    }
                }
                if let Some(imp) = implements {
                    for t in imp.types() {
                        let (ty, ok) = resolve_and_check(
                            &scope,
                            &t,
                            true,
                            &mut diagnostics,
                            &mut deferred_selects,
                        );
                        if ok && !repeated(&interfaces, &ty, t.syntax(), &mut diagnostics) {
                            interfaces.push(ty);
                        }
                    }
                }
            }
            let header_missing = header_missing.into_inner();
            if !header_missing.is_empty()
                && let Some(decl) = self.decl(index)
            {
                let mut all = Vec::new();
                let mut seen = FxHashSet::default();
                for (id, _, _) in header_missing.iter().rev() {
                    superclass_first_missing(model, *id, &mut all, &mut seen, true);
                }
                let at = node_span(file.file, decl_keyword_pos(&decl), decl.syntax());
                diagnostics.extend(missing_lookup_access(model, &all, at));
                for (_, missing, at) in &header_missing {
                    diagnostics.extend(missing_lookup_access(model, missing, *at));
                }
            }
        }
        if let Some(cycles) = self.cycles.get() {
            if !self.options.ecj.active
                && (cycles.cyclic.get(index).copied().unwrap_or(false)
                    || cycles.bad_supertype.get(index).copied().unwrap_or(false)
                    || cycles.erroneous.get(index).copied().unwrap_or(false))
            {
                superclass = None;
                interfaces.clear();
            }
            diagnostics.extend(
                cycles
                    .errors
                    .iter()
                    .filter(|(i, _)| *i == index)
                    .map(|(_, d)| d.clone()),
            );
        }
        let extends_itself = superclass
            .iter()
            .chain(&interfaces)
            .any(|t| t.class_id() == Some(class.id));
        if extends_itself
            || class.inherited.load(std::sync::atomic::Ordering::Relaxed)
                && self.inherits_from(self.source_supertypes(&superclass, &interfaces), index)
        {
            superclass = None;
            interfaces.clear();
            if let Some(decl) = self.decl(index)
                && !diagnostics
                    .iter()
                    .any(|d| d.key == messages::CYCLIC_INHERITANCE)
            {
                let at = decl_keyword_pos(&decl);
                diagnostics.push(
                    Diagnostic::error(messages::CYCLIC_INHERITANCE)
                        .arg(self.class_symbol(model, class.id))
                        .at(node_span(file.file, at, decl.syntax())),
                );
            }
        }
        diagnostics.extend(deferred_selects);
        if superclass.is_none()
            && class.node.kind == RECORD_DECL
            && let Some(r) = model.find("java/lang/Record")
        {
            superclass = Some(Type::class(r));
        }
        if superclass.is_none()
            && class.node.kind == ENUM_DECL
            && let Some(e) = model.find("java/lang/Enum")
        {
            superclass = Some(Type::parameterized(e, vec![Type::class(class.id)], None));
        }
        if superclass.is_none() && class.id != self.syms.object && class.node.kind != MODULE_DECL {
            superclass = Some(self.syms.object_type());
        }
        if class.node.kind == ANNOTATION_TYPE_DECL {
            interfaces.clear();
            if let Some(a) = model.find("java/lang/annotation/Annotation") {
                interfaces.push(Type::class(a));
            }
        }
        Supers {
            superclass,
            interfaces,
            diagnostics,
            superclass_error,
            erroneous_superclass,
        }
    }

    fn source_supertypes<'t>(
        &self,
        superclass: &'t Option<Type>,
        interfaces: &'t [Type],
    ) -> impl Iterator<Item = usize> {
        superclass
            .iter()
            .chain(interfaces)
            .filter_map(|t| self.class_index(t.class_id()?))
    }

    fn inherits_from(&self, supertypes: impl Iterator<Item = usize>, target: usize) -> bool {
        let mut pending: Vec<usize> = supertypes.collect();
        let mut next = 0;
        while let Some(&index) = pending.get(next) {
            if index == target {
                return true;
            }
            if let Some(s) = self.classes()[index].supers.get() {
                for i in self.source_supertypes(&s.superclass, &s.interfaces) {
                    if !pending.contains(&i) {
                        pending.push(i);
                    }
                }
            }
            next += 1;
        }
        false
    }

    fn nesting(&self, index: usize) -> Nesting {
        let class = &self.classes()[index];
        let outer = class.outer.map(|o| self.classes()[o].id);
        match (class.kind, outer) {
            (NestKind::Member, Some(outer)) => Nesting::Member { outer },
            (NestKind::Local, Some(enclosing)) => Nesting::Local { enclosing },
            (NestKind::Anonymous, Some(enclosing)) => Nesting::Anonymous { enclosing },
            _ => Nesting::TopLevel,
        }
    }

    pub(crate) fn enclosing_method_info(
        &self,
        model: &Model,
        index: usize,
    ) -> Option<merapi_model::MethodInfo> {
        let class = &self.classes()[index];
        let (outer, member) = (class.outer?, class.enclosing_member?);
        let header = self.header(model, outer)?;
        let mi = header
            .methods
            .iter()
            .position(|m| *m == MethodSource::Declared { member })?;
        let info = model.complete(self.classes()[outer].id).ok()?;
        info.methods.get(mi).cloned()
    }

    fn lambda_initializer(
        &self,
        model: &Model,
        index: usize,
        outer: usize,
    ) -> Option<(Symbol, Symbol)> {
        if self.options.ecj.active
            || self.options.javac >= crate::lambda_to_method::LOWER_BEFORE_LAMBDAS_SINCE
            || self.classes()[outer].kind == NestKind::Anonymous
        {
            return None;
        }
        let local = self.classes()[outer].kind == NestKind::Local || self.inside_local(outer);
        let node = self.class_node(index)?;
        let mut in_lambda = false;
        for anc in node.ancestors().skip(1) {
            let is_static = match anc.kind() {
                LAMBDA_EXPR => {
                    in_lambda = true;
                    continue;
                }
                FIELD_DECL => {
                    ast::has_modifier(&anc, STATIC_KW)
                        || anc.parent().and_then(|b| b.parent()).is_some_and(|c| {
                            matches!(c.kind(), INTERFACE_DECL | ANNOTATION_TYPE_DECL)
                        })
                }
                INITIALIZER => ast::Initializer::cast(anc.clone()).is_some_and(|i| i.is_static()),
                ENUM_CONSTANT => true,
                _ if is_class_level(&anc) => return None,
                _ => continue,
            };
            if !in_lambda || local && anc.kind() == FIELD_DECL {
                return None;
            }
            if is_static {
                return Some((Symbol::intern("<clinit>"), Symbol::intern("()V")));
            }
            let info = model.complete(self.classes()[outer].id).ok()?;
            let ctor = info.methods.iter().rev().find(|m| m.is_constructor())?;
            return Some((ctor.name, ctor.descriptor));
        }
        None
    }

    pub fn enclosing_method(&self, model: &Model, index: usize) -> Option<EnclosingMethodInfo> {
        let class = &self.classes()[index];
        if !matches!(class.kind, NestKind::Local | NestKind::Anonymous) {
            return None;
        }
        let outer = class.outer?;
        let outer_id = self.classes()[outer].id;
        let method = class.enclosing_member.and_then(|member| {
            let header = self.header(model, outer)?;
            let mi = header
                .methods
                .iter()
                .position(|m| *m == MethodSource::Declared { member })?;
            let info = model.complete(outer_id).ok()?;
            let m = &info.methods[mi];
            Some((m.name, m.descriptor))
        });
        let method = method.or_else(|| self.lambda_initializer(model, index, outer));
        Some(EnclosingMethodInfo {
            class: outer_id,
            method,
        })
    }

    fn complete_class(&self, model: &Model, index: usize, id: ClassId) -> Result<ClassInfo> {
        let class = &self.classes()[index];
        let file = &self.files[class.file];
        let supers = self.supers(model, index);
        if supers
            .superclass
            .as_ref()
            .and_then(Type::class_id)
            .is_some_and(|s| s == id)
        {
            return Err(Error::new(ErrorKind::Cycle, "cyclic inheritance"));
        }
        let mut diagnostics = Vec::new();
        let mut resolution_ranges: Vec<(usize, usize)> = Vec::new();
        let mut where_pending = Vec::new();
        let mut unique_pending = Vec::new();
        let mut duplicates = Vec::new();
        let location = match class.node.kind {
            ENUM_DECL => "enum",
            RECORD_DECL => "record",
            INTERFACE_DECL => "interface",
            _ => "class",
        };
        let mut throws_pending = Vec::new();
        let types = Types::new(model, &self.syms);
        let mut scope = self.type_scope(model, index);
        scope.header = true;
        let decl = self.decl(index);
        let decl_tps = self.decl_type_params(index);
        let mut type_vars: Vec<TypeVarInfo> = Vec::new();
        let class_params = match &decl_tps {
            Some(tps) => self.declare_type_params(
                &mut scope,
                tps,
                TypeVarOwner::Class(id),
                &mut type_vars,
                id,
                false,
                &mut resolution_ranges,
                &mut diagnostics,
            ),
            None => Vec::new(),
        };
        scope.header = false;
        let scope = scope;
        let mods = decl.as_ref().and_then(decl_modifiers);
        let mut flags = modifier_flags(mods.as_ref());
        let class_strict = flags.0 & Flags::STRICT.0;
        let nested_mask = if class.kind == NestKind::Member {
            Flags::PRIVATE.0 | Flags::PROTECTED.0 | Flags::STATIC.0
        } else {
            0
        };
        let mut class_flags =
            flags.0 & (Flags::PUBLIC.0 | Flags::FINAL.0 | Flags::ABSTRACT.0 | nested_mask);
        if class.node.kind == COMPILATION_UNIT {
            class_flags |= Flags::FINAL.0;
            if crate::features::Feature::ImplicitClasses.preview_in(self.options.javac) {
                class_flags |= Flags::SYNTHETIC.0;
            }
        }
        if class.is_interface {
            class_flags |= Flags::INTERFACE.0 | Flags::ABSTRACT.0;
            if class.node.kind == ANNOTATION_TYPE_DECL {
                class_flags |= Flags::ANNOTATION.0;
            }
            if class.node.kind == PACKAGE_DECL {
                class_flags |= Flags::SYNTHETIC.0;
            }
            if class.node.kind == MODULE_DECL {
                class_flags = 0x8000;
            }
        } else if class.node.kind != ENUM_DECL && mods.as_ref().is_some_and(|m| m.has(VALUE_KW)) {
            class_flags |= Flags::VALUE_CLASS.0;
            if class_flags & Flags::ABSTRACT.0 == 0 {
                class_flags |= Flags::FINAL.0;
            }
        } else {
            class_flags |= Flags::SUPER.0;
        }
        if (class.kind == NestKind::Member && !class.has_outer_this)
            || (class.kind == NestKind::Local && implicitly_static(class.node.kind))
        {
            class_flags |= Flags::STATIC.0;
        }
        if class.kind == NestKind::Member
            && class.outer.is_some_and(|o| self.classes()[o].is_interface)
        {
            class_flags |= Flags::PUBLIC.0 | Flags::STATIC.0;
        }
        let value_based = mods.as_ref().is_some_and(|m| {
            m.annotations()
                .any(|a| internal_annotation(model, &scope, &a, "ValueBased"))
        });
        if value_based {
            class_flags |= Flags::VALUE_BASED.0;
        }
        flags = Flags(class_flags);
        let outer_desc = if class.has_outer_this {
            self.instance_outer(index)
                .map(|o| format!("L{};", model.class_name(self.classes()[o].id)))
                .unwrap_or_default()
        } else {
            String::new()
        };
        let with_outer = |d: String| -> String {
            if outer_desc.is_empty() {
                d
            } else {
                format!("({}{}", outer_desc, &d[1..])
            }
        };
        let mut fields: Vec<FieldInfo> = Vec::new();
        let mut field_sources = Vec::new();
        let mut field_spans: Vec<Option<Span>> = Vec::new();
        let duplicate_field = |name: Symbol,
                               at: Span,
                               first: usize,
                               spans: &mut Vec<Option<Span>>,
                               diagnostics: &mut Vec<Diagnostic>| {
            let kind = type_kind_name(class.node.kind);
            let earlier = spans.get_mut(first).and_then(Option::take);
            for at in earlier.into_iter().chain([at]) {
                diagnostics.push(
                    Diagnostic::error(messages::ALREADY_DEFINED_FIELD)
                        .arg(name.as_str())
                        .arg(kind)
                        .arg(match self.options.ecj.active {
                            true => self.ecj_short_readable(model, index, true),
                            false => self.class_symbol(model, class.id),
                        })
                        .at(at),
                );
            }
        };
        let mut methods: Vec<MethodInfo> = Vec::new();
        let mut method_sources = Vec::new();
        let members = self.members(index);
        let is_enum = class.node.kind == ENUM_DECL;
        if is_enum {
            class_flags |= Flags::ENUM.0;
            if self.specialized_enum(index) {
                if self.options.major_version >= 61 {
                    class_flags |= Flags::SEALED.0;
                }
            } else {
                class_flags |= Flags::FINAL.0;
            }
            if class.kind == NestKind::Member {
                class_flags |= Flags::STATIC.0;
                if self.options.ecj.active {
                    class_flags &= !Flags::ABSTRACT.0;
                }
            }
            let declares_abstract = members.iter().any(|m| {
                matches!(m, ast::Member::MethodDecl(d)
                    if d.modifiers().is_some_and(|mods| mods.has(ABSTRACT_KW)))
            });
            if declares_abstract && self.specialized_enum(index) {
                class_flags |= Flags::ABSTRACT.0;
            }
            flags = Flags(class_flags);
        }
        if self.enum_constant_body(index) {
            class_flags |= Flags::ENUM.0 | Flags::FINAL.0;
            flags = Flags(class_flags);
        }
        let enum_anon = class_flags & Flags::ENUM.0 != 0 && class.kind == NestKind::Anonymous;
        let enum_prefix = |d: String| -> String {
            if is_enum {
                format!("(Ljava/lang/String;I{}", &d[1..])
            } else {
                d
            }
        };
        let ecj_members = if self.options.ecj.active {
            members.clone()
        } else {
            Vec::new()
        };
        let mut ecj_reported: Vec<usize> = Vec::new();
        let is_record = class.node.kind == RECORD_DECL;
        if mods.as_ref().is_some_and(|m| m.has(SEALED_KW)) {
            class_flags |= Flags::SEALED.0;
            flags = Flags(class_flags);
        }
        let mut record: Option<RecordHeader> = None;
        let mut record_varargs = false;
        let strict_fields = if self.options.value_classes()
            && (is_record || class_flags & Flags::VALUE_CLASS.0 != 0)
        {
            Flags::STRICT.0
        } else {
            0
        };
        let in_local = class.kind != NestKind::Top
            && (class.kind != NestKind::Member || self.inside_local(index));
        if in_local && self.generic_local(index) {
            class_flags |= Flags::GENERIC_LOCAL.0;
            flags = Flags(class_flags);
        }
        let needs = |t: &Type| needs_signature(t) || in_local && self.generic_local_type(t);
        if is_record {
            class_flags |= Flags::FINAL.0 | Flags::RECORD.0;
            flags = Flags(class_flags);
            let mut components = Vec::new();
            let mut component_missing = Vec::new();
            let mut component_deprecation = Vec::new();
            if let Some(ast::TypeDecl::RecordDecl(d)) = &decl
                && let Some(h) = d.header()
            {
                let mut clashing: Vec<(Symbol, TextSize)> = Vec::new();
                for c in h.components() {
                    let Some(tok) = c.name() else {
                        continue;
                    };
                    let comp_mark = diagnostics.len();
                    let mut ty = match c.ty() {
                        Some(t) => scope.resolve_type(&t, &mut diagnostics),
                        None => Type::Error,
                    };
                    resolution_ranges.push((comp_mark, diagnostics.len()));
                    component_missing.push(match c.ty() {
                        Some(t) => scope.ecj_missing_type_names(&t),
                        None => (Box::default(), false),
                    });
                    if self.options.ecj.active {
                        if c.dims() > 0 {
                            diagnostics.push(
                                Diagnostic::error(messages::ECJ_COMPONENT_DIMENSIONS)
                                    .at(token_span(file.file, &tok)),
                            );
                        }
                        let void = void_rooted(&ty).then(|| c.ty()).flatten();
                        diagnostics.extend(ecj_void_type(
                            file.file,
                            void,
                            Some(&tok),
                            c.dims() + usize::from(c.is_varargs()),
                            messages::VOID_VARIABLE_TYPE,
                        ));
                    }
                    for _ in 0..c.dims() {
                        ty = Type::array(ty);
                    }
                    if c.is_varargs() {
                        ty = Type::array(ty);
                    }
                    let name = Symbol::intern(&ast::token_name(&tok));
                    let first = components
                        .iter()
                        .find(|(n, _, _): &&(Symbol, Type, TextSize)| *n == name);
                    if let Some((_, _, first)) = first {
                        let owner = self.class_symbol(model, class.id);
                        let duplicate = |start: TextSize| {
                            let range = TextRange::at(start, tok.text_range().len());
                            Diagnostic::error(messages::DUPLICATE_RECORD_COMPONENT)
                                .arg(name.as_str())
                                .arg(owner.clone())
                                .at(Span::new(file.file, range))
                        };
                        if self.options.ecj.active {
                            diagnostics.push(duplicate(*first));
                        }
                        diagnostics.push(duplicate(tok.text_range().start()));
                        if !self.options.ecj.active && !clashing.iter().any(|(n, _)| *n == name) {
                            clashing.push((name, record_type_start(&h, *first)));
                        }
                    }
                    components.push((name, ty, tok.text_range().start()));
                    component_deprecation.push(if self.options.ecj.active {
                        0
                    } else {
                        deprecation_flags(c.modifiers().as_ref())
                    });
                }
                for (name, start) in clashing {
                    let declared = d.body().iter().flat_map(|b| b.members()).any(|m| {
                        matches!(&m, ast::Member::MethodDecl(m)
                            if m.name().is_some_and(|t| ast::token_name(&t) == name.as_str())
                                && m.parameters().is_none_or(|l| l.params().next().is_none()))
                    });
                    if !declared {
                        let range = TextRange::empty(start);
                        diagnostics.push(
                            Diagnostic::error(messages::ALREADY_DEFINED_METHOD)
                                .arg("method")
                                .arg(format!("{name}()"))
                                .arg("record")
                                .arg(self.class_symbol(model, class.id))
                                .at(Span::new(file.file, range)),
                        );
                    }
                }
            }
            let lcx = LocalCx {
                model,
                class: id,
                vars: &type_vars,
            };
            for (i, (name, ty, _)) in components.iter().enumerate() {
                let (missing_names, missing_problem) = component_missing
                    .get(i)
                    .cloned()
                    .unwrap_or_else(|| (Box::default(), false));
                fields.push(FieldInfo {
                    name: *name,
                    descriptor: Symbol::intern(&ty.erasure(&lcx).descriptor(&lcx)),
                    flags: Flags(
                        Flags::PRIVATE.0
                            | Flags::FINAL.0
                            | strict_fields
                            | component_deprecation.get(i).copied().unwrap_or(0),
                    ),
                    generic_signature: needs(ty),
                    ty: ty.clone(),
                    constant: None,
                    annotation_types: Box::new([]),
                    missing_type_names: missing_names,
                    missing_type_problem: missing_problem,
                    unresolved: false,
                });
                field_sources.push(FieldSource {
                    member: usize::MAX - 1,
                    declarator: i,
                });
            }
            record_varargs = matches!(&decl, Some(ast::TypeDecl::RecordDecl(d))
                if d.header().and_then(|h| h.components().last()).is_some_and(|c| c.is_varargs()));
            record = Some(RecordHeader {
                components,
                canonical: None,
            });
        }
        let component_types: Vec<Type> = record
            .as_ref()
            .map(|r| r.components.iter().map(|(_, t, _)| t.clone()).collect())
            .unwrap_or_default();
        let declares_canonical = is_record
            && members.iter().any(|m| match m {
                ast::Member::CompactConstructorDecl(_) => true,
                ast::Member::ConstructorDecl(c) => {
                    let (ps, _, _) = self.parameters(&scope, c.parameters(), &mut Vec::new());
                    ps.len() == component_types.len()
                        && ps.iter().zip(&component_types).all(|(a, b)| {
                            let lcx = LocalCx {
                                model,
                                class: id,
                                vars: &type_vars,
                            };
                            a.erasure(&lcx) == b.erasure(&lcx)
                        })
                }
                _ => false,
            });
        if is_record && !declares_canonical {
            let access = class_flags & (Flags::PUBLIC.0 | Flags::PROTECTED.0 | Flags::PRIVATE.0);
            let lcx = LocalCx {
                model,
                class: id,
                vars: &type_vars,
            };
            let descriptor =
                merapi_model::types::method_descriptor(&component_types, &Type::Void, &lcx);
            let parameters: Vec<ParameterInfo> = record
                .as_ref()
                .map(|r| {
                    r.components
                        .iter()
                        .map(|(n, _, _)| ParameterInfo {
                            name: Some(*n),
                            flags: Flags(0),
                        })
                        .collect()
                })
                .unwrap_or_default();
            if let Some(r) = &mut record {
                r.canonical = Some((methods.len(), CanonicalKind::Implicit));
            }
            let varargs = if record_varargs { Flags::VARARGS.0 } else { 0 };
            methods.push(MethodInfo {
                name: Symbol::intern("<init>"),
                descriptor: Symbol::intern(&descriptor),
                flags: Flags(access | varargs),
                type_params: Box::new([]),
                params: component_types.clone().into_boxed_slice(),
                ret: Type::Void,
                throws: Box::new([]),
                parameters: parameters.into_boxed_slice(),
                generic_signature: component_types.iter().any(needs),
                signature_throws: false,
                identity_params: 0,
                annotation_types: Box::new([]),
                parameter_annotation_types: Box::new([]),
                receiver_annotation_types: Box::new([]),
            });
            method_sources.push(MethodSource::RecordCanonical);
        }
        let has_ctor = is_record
            || members
                .iter()
                .any(|m| matches!(m, ast::Member::ConstructorDecl(c) if c.name().is_some()));
        if is_enum {
            let this_ty = Type::class(id);
            let array = Type::array(this_ty.clone());
            let lcx = LocalCx {
                model,
                class: id,
                vars: &type_vars,
            };
            for (ordinal, constant) in self.enum_constants(index).into_iter().enumerate() {
                let Some(tok) = constant.name() else {
                    continue;
                };
                let name = Symbol::intern(&ast::token_name(&tok));
                let at = token_span(file.file, &tok);
                if let Some(i) = fields.iter().position(|x| x.name == name) {
                    duplicate_field(name, at, i, &mut field_spans, &mut diagnostics);
                    continue;
                }
                if self.options.ecj.active {
                    field_spans.resize(fields.len(), None);
                    field_spans.push(Some(at));
                }
                fields.push(FieldInfo {
                    name,
                    descriptor: Symbol::intern(&this_ty.descriptor(&lcx)),
                    flags: Flags(
                        Flags::PUBLIC.0
                            | Flags::STATIC.0
                            | Flags::FINAL.0
                            | Flags::ENUM.0
                            | decl_deprecation(
                                constant.syntax(),
                                constant.modifiers().as_ref(),
                                self.options.ecj.active,
                            ),
                    ),
                    generic_signature: false,
                    ty: this_ty.clone(),
                    constant: None,
                    annotation_types: Box::new([]),
                    missing_type_names: Box::new([]),
                    missing_type_problem: false,
                    unresolved: false,
                });
                field_sources.push(FieldSource {
                    member: usize::MAX,
                    declarator: ordinal,
                });
            }
            methods.push(MethodInfo {
                name: Symbol::intern("values"),
                descriptor: Symbol::intern(&format!("(){}", array.descriptor(&lcx))),
                flags: Flags(Flags::PUBLIC.0 | Flags::STATIC.0),
                type_params: Box::new([]),
                params: Box::new([]),
                ret: array,
                throws: Box::new([]),
                parameters: Box::new([]),
                generic_signature: false,
                signature_throws: false,
                identity_params: 0,
                annotation_types: Box::new([]),
                parameter_annotation_types: Box::new([]),
                receiver_annotation_types: Box::new([]),
            });
            method_sources.push(MethodSource::EnumValues);
            let string = self.syms.string_type();
            methods.push(MethodInfo {
                name: Symbol::intern("valueOf"),
                descriptor: Symbol::intern(&format!(
                    "(Ljava/lang/String;){}",
                    this_ty.descriptor(&lcx)
                )),
                flags: Flags(Flags::PUBLIC.0 | Flags::STATIC.0),
                type_params: Box::new([]),
                params: Box::new([string]),
                ret: this_ty,
                throws: Box::new([]),
                parameters: Box::new([ParameterInfo {
                    name: Some(Symbol::intern("name")),
                    flags: Flags::MANDATED,
                }]),
                generic_signature: false,
                signature_throws: false,
                identity_params: 0,
                annotation_types: Box::new([]),
                parameter_annotation_types: Box::new([]),
                receiver_annotation_types: Box::new([]),
            });
            method_sources.push(MethodSource::EnumValueOf);
        }
        if class.kind == NestKind::Anonymous {
            let anon_owned = class.anon_info();
            let anon = anon_owned.as_ref();
            let mut params: Vec<Type> = Vec::new();
            if let Some(o) = anon.and_then(|a| a.super_outer.clone()) {
                params.push(o);
            }
            params.extend(anon.map(|a| a.ctor_params.clone()).unwrap_or_default());
            let lcx = LocalCx {
                model,
                class: id,
                vars: &type_vars,
            };
            let descriptor = merapi_model::types::method_descriptor(&params, &Type::Void, &lcx);
            let throws: Box<[Type]> = anon
                .map(|a| a.ctor_throws.clone().into_boxed_slice())
                .unwrap_or_default();
            let mut aflags = if enum_anon { Flags::PRIVATE.0 } else { 0 };
            if anon.is_some_and(|a| a.varargs) {
                aflags |= Flags::VARARGS.0;
            }
            methods.push(MethodInfo {
                name: Symbol::intern("<init>"),
                descriptor: Symbol::intern(&with_outer(descriptor)),
                flags: Flags(aflags),
                type_params: Box::new([]),
                params: params.into_boxed_slice(),
                ret: Type::Void,
                throws,
                parameters: Box::new([]),
                generic_signature: false,
                signature_throws: false,
                identity_params: 0,
                annotation_types: Box::new([]),
                parameter_annotation_types: Box::new([]),
                receiver_annotation_types: Box::new([]),
            });
            method_sources.push(MethodSource::DefaultConstructor);
        } else if !has_ctor && !class.is_interface {
            let access = if is_enum {
                Flags::PRIVATE.0 | class_strict
            } else {
                (class_flags & (Flags::PUBLIC.0 | Flags::PROTECTED.0 | Flags::PRIVATE.0))
                    | class_strict
            };
            methods.push(MethodInfo {
                name: Symbol::intern("<init>"),
                descriptor: Symbol::intern(&enum_prefix(with_outer("()V".to_string()))),
                flags: Flags(access),
                type_params: Box::new([]),
                params: Box::new([]),
                ret: Type::Void,
                throws: Box::new([]),
                parameters: Box::new([]),
                generic_signature: false,
                signature_throws: false,
                identity_params: 0,
                annotation_types: Box::new([]),
                parameter_annotation_types: Box::new([]),
                receiver_annotation_types: Box::new([]),
            });
            method_sources.push(MethodSource::DefaultConstructor);
        }
        {
            for (member_index, member) in members.into_iter().enumerate() {
                match member {
                    ast::Member::FieldDecl(f) => {
                        let modifiers = f.modifiers();
                        let (raw_fflags, sealed) = member_modifiers(modifiers.as_ref());
                        let mut fflags = raw_fflags.0
                            | decl_deprecation(
                                f.syntax(),
                                modifiers.as_ref(),
                                self.options.ecj.active,
                            );
                        if class.is_interface {
                            fflags |= Flags::PUBLIC.0 | Flags::STATIC.0 | Flags::FINAL.0;
                        } else if strict_fields != 0 && !is_record && fflags & Flags::STATIC.0 == 0
                        {
                            fflags |= Flags::FINAL.0 | strict_fields;
                        }
                        let mut fscope = scope.clone();
                        fscope.static_ctx = fflags & Flags::STATIC.0 != 0;
                        let diag_mark = diagnostics.len();
                        let base = match f.ty() {
                            Some(t) => fscope.resolve_type(&t, &mut diagnostics),
                            None => Type::Error,
                        };
                        let field_type_end = diagnostics.len();
                        let unresolved = self.options.ecj.active
                            && diagnostics[diag_mark..]
                                .iter()
                                .any(|d| d.key == messages::NON_STATIC_TYPE_VAR);
                        if self.options.ecj.active && f.declarators().all(|d| d.name().is_none()) {
                            diagnostics.truncate(diag_mark);
                        }
                        resolution_ranges.push((diag_mark, field_type_end));
                        let (missing_type_names, missing_type_problem) = match f.ty() {
                            Some(t) => fscope.ecj_missing_type_names(&t),
                            None => (Box::default(), false),
                        };
                        for (declarator_index, d) in f.declarators().enumerate() {
                            let Some(name_tok) = d.name() else {
                                continue;
                            };
                            let name = Symbol::intern(&ast::token_name(&name_tok));
                            let mut ty = base.clone();
                            for _ in 0..d.dims() {
                                ty = Type::array(ty);
                            }
                            if self.options.ecj.active && matches!(base, Type::Void) {
                                if d.dims() > 0 {
                                    if let Some(at) = f
                                        .ty()
                                        .map(|t| Span::new(file.file, t.syntax().text_range()))
                                    {
                                        diagnostics.push(
                                            Diagnostic::error(messages::VOID_ARRAY_TYPE).at(at),
                                        );
                                    }
                                } else {
                                    diagnostics.push(
                                        Diagnostic::error(messages::VOID_VARIABLE_TYPE)
                                            .arg(name.as_str())
                                            .at(token_span(file.file, &name_tok)),
                                    );
                                }
                            }
                            let implicit_final = if strict_fields != 0
                                && !class.is_interface
                                && !raw_fflags.contains(Flags::STATIC)
                            {
                                Flags::FINAL.0
                            } else {
                                0
                            };
                            if self.options.ecj.active && class.node.kind == ANNOTATION_TYPE_DECL {
                                if raw_fflags.0
                                    & !(Flags::PUBLIC.0 | Flags::STATIC.0 | Flags::FINAL.0)
                                    != 0
                                {
                                    let owner = self.ecj_short_readable(model, index, false);
                                    diagnostics.push(
                                        Diagnostic::error(
                                            crate::ecj_messages::ILLEGAL_MODIFIER_FOR_ANNOTATION_FIELD,
                                        )
                                        .arg(owner)
                                        .arg(name.as_str())
                                        .at(token_span(file.file, &name_tok)),
                                    );
                                }
                            } else if let Some(d) = check_modifiers(
                                ModTarget::Field {
                                    iface: class.is_interface,
                                },
                                Flags(raw_fflags.0 | implicit_final),
                                sealed,
                                token_span(file.file, &name_tok),
                            ) {
                                diagnostics.push(d);
                            }
                            let at = token_span(file.file, &name_tok);
                            if let Some(i) = fields.iter().position(|x| x.name == name) {
                                duplicate_field(name, at, i, &mut field_spans, &mut diagnostics);
                                continue;
                            }
                            if self.options.ecj.active {
                                field_spans.resize(fields.len(), None);
                                field_spans.push(Some(at));
                            }
                            let lcx = LocalCx {
                                model,
                                class: id,
                                vars: &type_vars,
                            };
                            fields.push(FieldInfo {
                                name,
                                descriptor: Symbol::intern(&ty.descriptor(&lcx)),
                                flags: Flags(fflags),
                                generic_signature: needs(&ty),
                                ty,
                                constant: None,
                                annotation_types: Box::new([]),
                                missing_type_names: missing_type_names.clone(),
                                missing_type_problem,
                                unresolved,
                            });
                            field_sources.push(FieldSource {
                                member: member_index,
                                declarator: declarator_index,
                            });
                        }
                    }
                    ast::Member::MethodDecl(m) => {
                        let modifiers = m.modifiers();
                        if self.options.ecj.active && ecj_malformed_param_extends(m.parameters()) {
                            continue;
                        }
                        let Some(name_tok) = m.name() else {
                            continue;
                        };
                        let (raw_mflags, sealed) = member_modifiers(modifiers.as_ref());
                        let mut mscope = scope.clone();
                        mscope.static_ctx = raw_mflags.contains(Flags::STATIC);
                        let tv_mark = type_vars.len();
                        let mtype_params = match m.type_parameters() {
                            Some(tps) => self.declare_type_params(
                                &mut mscope,
                                &tps,
                                TypeVarOwner::Method(MethodId {
                                    class: id,
                                    index: methods.len() as u32,
                                }),
                                &mut type_vars,
                                id,
                                true,
                                &mut resolution_ranges,
                                &mut diagnostics,
                            ),
                            None => Vec::new(),
                        };
                        let scope = &mscope;
                        if !self.options.defers_lints() {
                            diagnostics.extend(strictfp_warnings(
                                self.options.ecj.active,
                                self.options.source,
                                modifiers.as_ref(),
                                raw_mflags,
                                token_span(file.file, &name_tok),
                            ));
                        }
                        let element = class.node.kind == ANNOTATION_TYPE_DECL;
                        if self.options.ecj.active && element {
                            if raw_mflags.0 & !(Flags::PUBLIC.0 | Flags::ABSTRACT.0) != 0 {
                                let owner = self.ecj_short_readable(model, index, false);
                                let selector = ast::token_name(&name_tok).to_string();
                                let end = m
                                    .parameters()
                                    .map(|l| l.syntax().text_range().end())
                                    .unwrap_or_else(|| name_tok.text_range().end());
                                diagnostics.push(
                                    Diagnostic::error(
                                        crate::ecj_messages::ILLEGAL_MODIFIER_FOR_ANNOTATION_METHOD,
                                    )
                                    .arg(owner)
                                    .arg(selector)
                                    .at(Span::new(
                                        file.file,
                                        TextRange::new(name_tok.text_range().start(), end),
                                    )),
                                );
                            }
                        } else if !(self.options.ecj.active
                            && ecj_method_replacement(class.is_interface, element, raw_mflags))
                            && let Some(d) = check_modifiers(
                                if element {
                                    ModTarget::AnnotationElement
                                } else {
                                    ModTarget::Method {
                                        iface: class.is_interface,
                                        record: is_record && !self.options.ecj.active,
                                        value: class_flags & Flags::VALUE_CLASS.0 != 0,
                                    }
                                },
                                raw_mflags,
                                sealed,
                                token_span(file.file, &name_tok),
                            )
                        {
                            diagnostics.push(d);
                        }
                        let mut mflags = raw_mflags.0;
                        if element {
                            mflags &= !(Flags::DEFAULT.0
                                | Flags::STATIC.0
                                | Flags::PRIVATE.0
                                | Flags::PROTECTED.0
                                | Flags::FINAL.0
                                | Flags::NATIVE.0
                                | Flags::SYNCHRONIZED.0
                                | Flags::STRICT.0);
                        }
                        if class.is_interface {
                            let explicit_private = mflags & Flags::PRIVATE.0 != 0;
                            if !explicit_private {
                                mflags |= Flags::PUBLIC.0;
                            }
                            if mflags & (Flags::STATIC.0 | Flags::DEFAULT.0) == 0
                                && !explicit_private
                            {
                                mflags |= Flags::ABSTRACT.0;
                            }
                        }
                        if class_strict != 0
                            && (mflags & Flags::ABSTRACT.0 == 0 || mflags & Flags::DEFAULT.0 != 0)
                        {
                            mflags |= Flags::STRICT.0;
                        }
                        let ret_mark = diagnostics.len();
                        let mut ret = match m.return_type() {
                            Some(t) => scope.resolve_type(&t, &mut diagnostics),
                            None => Type::Error,
                        };
                        for _ in 0..m.extra_dims() {
                            ret = Type::array(ret);
                        }
                        let ret_end = diagnostics.len();
                        let (params, parameters, varargs) =
                            self.parameters(scope, m.parameters(), &mut diagnostics);
                        if !self.options.ecj.active && ret_end > ret_mark {
                            diagnostics[ret_mark..].rotate_left(ret_end - ret_mark);
                        }
                        resolution_ranges.push((ret_mark, diagnostics.len()));
                        if varargs {
                            mflags |= Flags::VARARGS.0;
                        }
                        mflags |= decl_deprecation(
                            m.syntax(),
                            modifiers.as_ref(),
                            self.options.ecj.active,
                        );
                        if class.node.kind == ANNOTATION_TYPE_DECL && m.default_value().is_some() {
                            mflags |= Flags::ANNOTATION_DEFAULT.0;
                        }
                        if has_annotation(modifiers.as_ref(), "SafeVarargs") {
                            mflags |= Flags::SAFE_VARARGS.0;
                        }
                        let throws_mark = diagnostics.len();
                        let throws = self.throws(
                            scope,
                            &types,
                            &LocalCx {
                                model,
                                class: id,
                                vars: &type_vars,
                            },
                            m.throws_clause(),
                            file.file,
                            &mut diagnostics,
                            &mut throws_pending,
                        );
                        resolution_ranges.push((throws_mark, diagnostics.len()));
                        let name = Symbol::intern(&ast::token_name(&name_tok));
                        let lcx = LocalCx {
                            model,
                            class: id,
                            vars: &type_vars,
                        };
                        let descriptor =
                            merapi_model::types::method_descriptor(&params, &ret, &lcx);
                        if mflags & Flags::NATIVE.0 != 0
                            && descriptor.starts_with("([Ljava/lang/Object;)")
                            && matches!(
                                model.class_name(id).as_str(),
                                "java/lang/invoke/MethodHandle" | "java/lang/invoke/VarHandle"
                            )
                        {
                            mflags |= Flags::SIGNATURE_POLYMORPHIC.0;
                        }
                        if let Some(tps) = m.type_parameters() {
                            for tok in duplicate_type_params(&tps) {
                                diagnostics.push(
                                    Diagnostic::error(self.duplicate_type_param_key())
                                        .arg("type variable")
                                        .arg(ast::token_name(&tok).to_string())
                                        .arg("method")
                                        .arg(name.as_str())
                                        .at(token_span(file.file, &tok)),
                                );
                            }
                        }
                        let signature_throws_pre = throws.iter().any(has_type_var);
                        let generic_signature_pre = !mtype_params.is_empty()
                            || signature_throws_pre
                            || needs(&ret)
                            || params.iter().any(needs);
                        let mut duplicate = None;
                        if let Some(dup) =
                            self.duplicate_method(&lcx, &methods, name, &params, &mtype_params)
                        {
                            if self.options.ecj.active {
                                self.ecj_duplicate_method(
                                    model,
                                    index,
                                    file.file,
                                    &mut diagnostics,
                                    &mut ecj_reported,
                                    (&methods, &method_sources, &ecj_members, &types, &type_vars),
                                    dup,
                                    (member_index, name, &params, mflags & Flags::VARARGS.0 != 0),
                                );
                                let info = MethodInfo {
                                    name,
                                    descriptor: Symbol::intern(&descriptor),
                                    flags: Flags(mflags),
                                    type_params: mtype_params.clone().into_boxed_slice(),
                                    params: params.clone().into_boxed_slice(),
                                    ret: ret.clone(),
                                    throws: throws.clone(),
                                    parameters: parameters.clone().into_boxed_slice(),
                                    generic_signature: generic_signature_pre,
                                    signature_throws: signature_throws_pre,
                                    identity_params: 0,
                                    annotation_types: Box::new([]),
                                    parameter_annotation_types: Box::new([]),
                                    receiver_annotation_types: Box::new([]),
                                };
                                let info = shared_type_params(
                                    info,
                                    &methods[dup].type_params,
                                    &mut type_vars,
                                    tv_mark,
                                    MethodId {
                                        class: id,
                                        index: dup as u32,
                                    },
                                    self.syms.object,
                                );
                                duplicates.push((member_index, info));
                                continue;
                            }
                            let clash = self.unique_clash(
                                &lcx,
                                &methods[dup],
                                varargs,
                                &params,
                                &mtype_params,
                            );
                            unique_pending.push(UniquePending {
                                diagnostic: diagnostics.len(),
                                clash,
                                location,
                                name: Some(name),
                                class: id,
                                sym: PendingSig {
                                    type_params: mtype_params.clone().into(),
                                    params: params.clone().into(),
                                    ret: ret.clone(),
                                    varargs,
                                },
                                other: PendingSig {
                                    type_params: methods[dup].type_params.clone(),
                                    params: methods[dup].params.clone(),
                                    ret: methods[dup].ret.clone(),
                                    varargs: methods[dup].flags.contains(Flags::VARARGS),
                                },
                            });
                            diagnostics.push(
                                Diagnostic::error(clash.key()).at(token_span(file.file, &name_tok)),
                            );
                            if clash == UniqueClash::Duplicate {
                                duplicate = Some(dup);
                            } else {
                                mflags |= Flags::CLASH.0;
                            }
                        }
                        let info = MethodInfo {
                            name,
                            descriptor: Symbol::intern(&descriptor),
                            flags: Flags(mflags),
                            type_params: mtype_params.into_boxed_slice(),
                            params: params.into_boxed_slice(),
                            ret,
                            throws,
                            parameters: parameters.into_boxed_slice(),
                            generic_signature: generic_signature_pre,
                            signature_throws: signature_throws_pre,
                            identity_params: 0,
                            annotation_types: Box::new([]),
                            parameter_annotation_types: Box::new([]),
                            receiver_annotation_types: Box::new([]),
                        };
                        if let Some(dup) = duplicate {
                            let info = shared_type_params(
                                info,
                                &methods[dup].type_params,
                                &mut type_vars,
                                tv_mark,
                                MethodId {
                                    class: id,
                                    index: dup as u32,
                                },
                                self.syms.object,
                            );
                            duplicates.push((member_index, info));
                        } else {
                            methods.push(info);
                            method_sources.push(MethodSource::Declared {
                                member: member_index,
                            });
                        }
                    }
                    ast::Member::ConstructorDecl(c) => {
                        let modifiers = c.modifiers();
                        if self.options.ecj.active && ecj_malformed_param_extends(c.parameters()) {
                            continue;
                        }
                        let Some(name_tok) = c.name() else {
                            continue;
                        };
                        if class.is_interface {
                            continue;
                        }
                        let mut cscope = scope.clone();
                        let tv_mark = type_vars.len();
                        if let Some(tps) = c.type_parameters().filter(|_| self.options.ecj.active) {
                            for tok in duplicate_type_params(&tps) {
                                diagnostics.push(
                                    Diagnostic::error(self.duplicate_type_param_key())
                                        .arg("type variable")
                                        .arg(ast::token_name(&tok).to_string())
                                        .at(token_span(file.file, &tok)),
                                );
                            }
                        }
                        let ctype_params = match c.type_parameters() {
                            Some(tps) => self.declare_type_params(
                                &mut cscope,
                                &tps,
                                TypeVarOwner::Method(MethodId {
                                    class: id,
                                    index: methods.len() as u32,
                                }),
                                &mut type_vars,
                                id,
                                true,
                                &mut resolution_ranges,
                                &mut diagnostics,
                            ),
                            None => Vec::new(),
                        };
                        let scope = &cscope;
                        let (raw_ctor, sealed) = member_modifiers(modifiers.as_ref());
                        let ctor_closed = c
                            .syntax()
                            .descendants_with_tokens()
                            .filter_map(|e| e.into_token())
                            .any(|t| t.kind() == merapi_syntax::SyntaxKind::R_PAREN);
                        let ecj_ctor = self.options.ecj.active
                            && ctor_closed
                            && ecj_ctor_replacement(is_enum, raw_ctor);
                        if !ecj_ctor
                            && let Some(d) = check_modifiers(
                                ModTarget::Ctor,
                                raw_ctor,
                                sealed,
                                token_span(file.file, &name_tok),
                            )
                        {
                            diagnostics.push(d);
                        }
                        let mut mflags =
                            raw_ctor.0 & (Flags::PUBLIC.0 | Flags::PRIVATE.0 | Flags::PROTECTED.0);
                        if is_enum {
                            let illegal = mflags & (Flags::PUBLIC.0 | Flags::PROTECTED.0);
                            if illegal != 0 && !ecj_ctor {
                                diagnostics.push(
                                    Diagnostic::error(messages::MOD_NOT_ALLOWED_HERE)
                                        .arg(flag_set(illegal))
                                        .at(token_span(file.file, &name_tok)),
                                );
                            }
                            mflags = Flags::PRIVATE.0;
                        }
                        mflags |= class_strict;
                        let params_mark = diagnostics.len();
                        let (params, parameters, varargs) =
                            self.parameters(scope, c.parameters(), &mut diagnostics);
                        resolution_ranges.push((params_mark, diagnostics.len()));
                        if varargs {
                            mflags |= Flags::VARARGS.0;
                        }
                        mflags |= decl_deprecation(
                            c.syntax(),
                            modifiers.as_ref(),
                            self.options.ecj.active,
                        );
                        if has_annotation(modifiers.as_ref(), "SafeVarargs") {
                            mflags |= Flags::SAFE_VARARGS.0;
                        }
                        let throws_mark = diagnostics.len();
                        let throws = self.throws(
                            scope,
                            &types,
                            &LocalCx {
                                model,
                                class: id,
                                vars: &type_vars,
                            },
                            c.throws_clause(),
                            file.file,
                            &mut diagnostics,
                            &mut throws_pending,
                        );
                        resolution_ranges.push((throws_mark, diagnostics.len()));
                        let name = Symbol::intern("<init>");
                        let lcx = LocalCx {
                            model,
                            class: id,
                            vars: &type_vars,
                        };
                        let mut duplicate = None;
                        if let Some(dup) =
                            self.duplicate_method(&lcx, &methods, name, &params, &ctype_params)
                        {
                            if self.options.ecj.active {
                                self.ecj_duplicate_method(
                                    model,
                                    index,
                                    file.file,
                                    &mut diagnostics,
                                    &mut ecj_reported,
                                    (&methods, &method_sources, &ecj_members, &types, &type_vars),
                                    dup,
                                    (
                                        member_index,
                                        class.simple_name,
                                        &params,
                                        mflags & Flags::VARARGS.0 != 0,
                                    ),
                                );
                                type_vars.truncate(tv_mark);
                                continue;
                            }
                            let clash = self.unique_clash(
                                &lcx,
                                &methods[dup],
                                varargs,
                                &params,
                                &ctype_params,
                            );
                            unique_pending.push(UniquePending {
                                diagnostic: diagnostics.len(),
                                clash,
                                location,
                                name: None,
                                class: id,
                                sym: PendingSig {
                                    type_params: ctype_params.clone().into(),
                                    params: params.clone().into(),
                                    ret: Type::Void,
                                    varargs,
                                },
                                other: PendingSig {
                                    type_params: methods[dup].type_params.clone(),
                                    params: methods[dup].params.clone(),
                                    ret: methods[dup].ret.clone(),
                                    varargs: methods[dup].flags.contains(Flags::VARARGS),
                                },
                            });
                            diagnostics.push(
                                Diagnostic::error(clash.key()).at(token_span(file.file, &name_tok)),
                            );
                            if clash == UniqueClash::Duplicate {
                                duplicate = Some(dup);
                            } else {
                                mflags |= Flags::CLASH.0;
                            }
                        }
                        let descriptor = enum_prefix(with_outer(
                            merapi_model::types::method_descriptor(&params, &Type::Void, &lcx),
                        ));
                        let signature_throws = throws.iter().any(has_type_var);
                        let generic_signature = !ctype_params.is_empty()
                            || signature_throws
                            || params.iter().any(needs);
                        let info = MethodInfo {
                            name,
                            descriptor: Symbol::intern(&descriptor),
                            flags: Flags(mflags),
                            type_params: ctype_params.into_boxed_slice(),
                            params: params.into_boxed_slice(),
                            ret: Type::Void,
                            throws,
                            parameters: parameters.into_boxed_slice(),
                            generic_signature,
                            signature_throws,
                            identity_params: 0,
                            annotation_types: Box::new([]),
                            parameter_annotation_types: Box::new([]),
                            receiver_annotation_types: Box::new([]),
                        };
                        if let Some(dup) = duplicate {
                            let info = shared_type_params(
                                info,
                                &methods[dup].type_params,
                                &mut type_vars,
                                tv_mark,
                                MethodId {
                                    class: id,
                                    index: dup as u32,
                                },
                                self.syms.object,
                            );
                            duplicates.push((member_index, info));
                        } else {
                            methods.push(info);
                            method_sources.push(MethodSource::Declared {
                                member: member_index,
                            });
                        }
                    }
                    ast::Member::CompactConstructorDecl(c) => {
                        if !is_record {
                            diagnostics.push(not_implemented(
                                file.file,
                                c.syntax(),
                                "compact constructors",
                            ));
                            continue;
                        }
                        let mut cscope = scope.clone();
                        let ctype_params =
                            match c.type_parameters().filter(|_| !self.options.ecj.active) {
                                Some(tps) => self.declare_type_params(
                                    &mut cscope,
                                    &tps,
                                    TypeVarOwner::Method(MethodId {
                                        class: id,
                                        index: methods.len() as u32,
                                    }),
                                    &mut type_vars,
                                    id,
                                    true,
                                    &mut resolution_ranges,
                                    &mut diagnostics,
                                ),
                                None => Vec::new(),
                            };
                        let (raw_ctor, sealed) = member_modifiers(c.modifiers().as_ref());
                        if let Some(name_tok) = c.name()
                            && !self.options.ecj.active
                        {
                            diagnostics.extend(check_modifiers(
                                ModTarget::Ctor,
                                raw_ctor,
                                sealed,
                                token_span(file.file, &name_tok),
                            ));
                        }
                        let mflags =
                            raw_ctor.0 & (Flags::PUBLIC.0 | Flags::PRIVATE.0 | Flags::PROTECTED.0);
                        let lcx = LocalCx {
                            model,
                            class: id,
                            vars: &type_vars,
                        };
                        let descriptor = merapi_model::types::method_descriptor(
                            &component_types,
                            &Type::Void,
                            &lcx,
                        );
                        let parameters: Vec<ParameterInfo> = record
                            .as_ref()
                            .map(|r| {
                                r.components
                                    .iter()
                                    .map(|(n, _, _)| ParameterInfo {
                                        name: Some(*n),
                                        flags: Flags::MANDATED,
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        if let Some(r) = &mut record {
                            r.canonical = Some((methods.len(), CanonicalKind::Compact));
                        }
                        let throws_mark = diagnostics.len();
                        let throws = self.throws(
                            &cscope,
                            &types,
                            &lcx,
                            c.throws_clause(),
                            file.file,
                            &mut diagnostics,
                            &mut throws_pending,
                        );
                        resolution_ranges.push((throws_mark, diagnostics.len()));
                        methods.push(MethodInfo {
                            name: Symbol::intern("<init>"),
                            descriptor: Symbol::intern(&descriptor),
                            flags: Flags(
                                mflags
                                    | class_strict
                                    | if record_varargs { Flags::VARARGS.0 } else { 0 },
                            ),
                            generic_signature: !ctype_params.is_empty()
                                || component_types.iter().any(needs),
                            type_params: ctype_params.into_boxed_slice(),
                            params: component_types.clone().into_boxed_slice(),
                            ret: Type::Void,
                            throws,
                            parameters: parameters.into_boxed_slice(),
                            signature_throws: false,
                            identity_params: 0,
                            annotation_types: Box::new([]),
                            parameter_annotation_types: Box::new([]),
                            receiver_annotation_types: Box::new([]),
                        });
                        method_sources.push(MethodSource::Declared {
                            member: member_index,
                        });
                    }
                    ast::Member::ClassDecl(_)
                    | ast::Member::InterfaceDecl(_)
                    | ast::Member::EnumDecl(_)
                    | ast::Member::RecordDecl(_)
                    | ast::Member::AnnotationTypeDecl(_) => {}
                    ast::Member::Initializer(_) | ast::Member::EmptyDecl(_) => {}
                }
            }
        }
        if let Some(r) = &mut record {
            if r.canonical.is_none() {
                r.canonical = methods
                    .iter()
                    .enumerate()
                    .position(|(i, m)| {
                        m.is_constructor()
                            && matches!(method_sources[i], MethodSource::Declared { .. })
                            && m.params.len() == component_types.len()
                            && m.params.iter().zip(&component_types).all(|(a, b)| {
                                if self.options.ecj.active {
                                    let lcx = LocalCx {
                                        model,
                                        class: id,
                                        vars: &type_vars,
                                    };
                                    a.erasure(&lcx) == b.erasure(&lcx)
                                } else {
                                    a == b
                                }
                            })
                    })
                    .map(|i| (i, CanonicalKind::Explicit));
            }
            let has = |methods: &[MethodInfo], name: &str, params: usize| {
                methods
                    .iter()
                    .any(|m| m.name.as_str() == name && m.params.len() == params)
            };
            let object = self.syms.object_type();
            let lcx = LocalCx {
                model,
                class: id,
                vars: &type_vars,
            };
            let generated = [
                (
                    "toString",
                    "()Ljava/lang/String;",
                    self.syms.string_type(),
                    vec![],
                    MethodSource::RecordToString,
                ),
                (
                    "hashCode",
                    "()I",
                    Type::Primitive(PrimitiveType::Int),
                    vec![],
                    MethodSource::RecordHashCode,
                ),
                (
                    "equals",
                    "(Ljava/lang/Object;)Z",
                    Type::Primitive(PrimitiveType::Boolean),
                    vec![object],
                    MethodSource::RecordEquals,
                ),
            ];
            for (name, desc, ret, params, source) in generated {
                if methods
                    .iter()
                    .any(|m| m.name.as_str() == name && *m.params == *params)
                {
                    continue;
                }
                let clash = methods.iter().position(|m| {
                    m.name.as_str() == name
                        && m.params.len() == params.len()
                        && m.params
                            .iter()
                            .zip(&params)
                            .all(|(a, b)| a.erasure(&lcx) == b.erasure(&lcx))
                });
                if let Some(ci) = clash {
                    let declared = local_sig(
                        &types,
                        &type_vars,
                        id,
                        &methods[ci].type_params,
                        name,
                        &methods[ci].params,
                    );
                    let generated_sig = local_sig(&types, &type_vars, id, &[], name, &params);
                    let shown: Vec<Type> = methods[ci]
                        .type_params
                        .iter()
                        .map(|v| Type::TypeVar(*v))
                        .chain(methods[ci].params.iter().cloned())
                        .collect();
                    where_pending.push((diagnostics.len(), shown));
                    diagnostics.push(
                        Diagnostic::error(messages::NAME_CLASH_SAME_ERASURE)
                            .arg(generated_sig)
                            .arg(declared.clone())
                            .at(Span::new(
                                file.file,
                                TextRange::empty(self.generated_record_member_pos(
                                    index,
                                    decl.as_ref(),
                                    !matches!(r.canonical, Some((_, CanonicalKind::Implicit))),
                                )),
                            )),
                    );
                }
                methods.push(MethodInfo {
                    name: Symbol::intern(name),
                    descriptor: Symbol::intern(desc),
                    flags: Flags(Flags::PUBLIC.0 | Flags::FINAL.0),
                    type_params: Box::new([]),
                    params: params.into_boxed_slice(),
                    ret,
                    throws: Box::new([]),
                    parameters: Box::new([]),
                    generic_signature: false,
                    signature_throws: false,
                    identity_params: 0,
                    annotation_types: Box::new([]),
                    parameter_annotation_types: Box::new([]),
                    receiver_annotation_types: Box::new([]),
                });
                method_sources.push(source);
            }
            let components = r.components.clone();
            for (i, (name, ty, _)) in components.iter().enumerate() {
                if has(&methods, name.as_str(), 0)
                    || crate::records::OBJECT_NO_ARG_METHODS.contains(&name.as_str())
                {
                    continue;
                }
                methods.push(MethodInfo {
                    name: *name,
                    descriptor: Symbol::intern(&format!("(){}", ty.erasure(&lcx).descriptor(&lcx))),
                    flags: Flags(
                        Flags::PUBLIC.0
                            | fields.get(i).map_or(0, |f| {
                                f.flags.0 & (Flags::DEPRECATED.0 | Flags::DEPRECATED_REMOVAL.0)
                            }),
                    ),
                    type_params: Box::new([]),
                    params: Box::new([]),
                    ret: ty.clone(),
                    throws: Box::new([]),
                    parameters: Box::new([]),
                    generic_signature: needs(ty),
                    signature_throws: false,
                    identity_params: 0,
                    annotation_types: Box::new([]),
                    parameter_annotation_types: Box::new([]),
                    receiver_annotation_types: Box::new([]),
                });
                method_sources.push(MethodSource::RecordAccessor { component: i });
            }
        }
        let decl_members = self.members(index);
        let owner_desc = |owner: TypeVarOwner| -> (String, Option<ast::TypeParameters>) {
            match owner {
                TypeVarOwner::Method(m) => {
                    let member = match method_sources.get(m.index as usize) {
                        Some(MethodSource::Declared { member }) => decl_members.get(*member),
                        _ => None,
                    };
                    match member {
                        Some(ast::Member::ConstructorDecl(c)) => (
                            format!(
                                "constructor {}",
                                c.name()
                                    .map(|t| ast::token_name(&t).to_string())
                                    .unwrap_or_default()
                            ),
                            c.type_parameters(),
                        ),
                        Some(ast::Member::CompactConstructorDecl(c)) => (
                            format!(
                                "constructor {}",
                                c.name()
                                    .map(|t| ast::token_name(&t).to_string())
                                    .unwrap_or_default()
                            ),
                            c.type_parameters(),
                        ),
                        Some(ast::Member::MethodDecl(md)) => (
                            format!(
                                "method {}",
                                md.name()
                                    .map(|t| ast::token_name(&t).to_string())
                                    .unwrap_or_default()
                            ),
                            md.type_parameters(),
                        ),
                        _ => (
                            methods
                                .get(m.index as usize)
                                .map(|info| format!("method {}", info.name))
                                .unwrap_or_default(),
                            None,
                        ),
                    }
                }
                _ => {
                    let kind = match self.decl(index) {
                        Some(ast::TypeDecl::InterfaceDecl(_)) => "interface",
                        Some(ast::TypeDecl::RecordDecl(_)) => "record",
                        Some(ast::TypeDecl::EnumDecl(_)) => "enum",
                        _ => "class",
                    };
                    (
                        format!("{kind} {}", self.class_symbol(model, id)),
                        self.decl_type_params(index),
                    )
                }
            }
        };
        let is_ctor = |owner: TypeVarOwner| match owner {
            TypeVarOwner::Method(m) => matches!(
                method_sources.get(m.index as usize),
                Some(MethodSource::Declared { member }) if matches!(
                    decl_members.get(*member),
                    Some(ast::Member::ConstructorDecl(_) | ast::Member::CompactConstructorDecl(_))
                )
            ),
            TypeVarOwner::Class(_) => false,
        };
        self.check_cyclic_type_vars(&mut type_vars, id, &owner_desc, &is_ctor, &mut diagnostics);
        let identity = |annotations: ast::AstChildren<ast::Annotation>| {
            annotations
                .into_iter()
                .any(|a| internal_annotation(model, &scope, &a, "RequiresIdentity"))
        };
        if let Some(tps) = decl_tps.clone() {
            for (p, v) in tps.params().zip(class_params.iter()) {
                if identity(p.annotations()) {
                    type_vars[v.index as usize].requires_identity = true;
                    flags |= Flags::REQUIRES_IDENTITY;
                }
            }
        }
        for (mi, source) in method_sources.iter().enumerate() {
            let Some(member) = (match source {
                MethodSource::Declared { member } => decl_members.get(*member),
                _ => None,
            }) else {
                continue;
            };
            let (tps, plist) = match member {
                ast::Member::MethodDecl(md) => (md.type_parameters(), md.parameters()),
                ast::Member::ConstructorDecl(c) => (c.type_parameters(), c.parameters()),
                _ => continue,
            };
            let Some(m) = methods.get_mut(mi) else {
                continue;
            };
            if let Some(tps) = tps {
                for (p, v) in tps.params().zip(m.type_params.iter()) {
                    if identity(p.annotations()) {
                        type_vars[v.index as usize].requires_identity = true;
                        m.flags |= Flags::REQUIRES_IDENTITY;
                    }
                }
            }
            for (k, p) in plist.iter().flat_map(|l| l.params()).enumerate() {
                if k < 64
                    && p.modifiers()
                        .is_some_and(|mods| identity(mods.annotations()))
                {
                    m.identity_params |= 1 << k;
                    m.flags |= Flags::REQUIRES_IDENTITY;
                }
            }
        }
        let class_generic = !class_params.is_empty()
            || supers.superclass.as_ref().is_some_and(needs)
            || supers.interfaces.iter().any(needs);
        let record_components: Vec<RecordComponentInfo> = record
            .as_ref()
            .map(|r| {
                let lcx = LocalCx {
                    model,
                    class: id,
                    vars: &type_vars,
                };
                r.components
                    .iter()
                    .map(|(n, t, _)| RecordComponentInfo {
                        name: *n,
                        descriptor: Symbol::intern(&t.erasure(&lcx).descriptor(&lcx)),
                        ty: t.clone(),
                        generic_signature: needs(t),
                    })
                    .collect()
            })
            .unwrap_or_default();
        if merapi_model::speculation_aborted() {
            return Err(Error::new(ErrorKind::Busy, "speculation aborted"));
        }
        let _ = class.header.set(Header {
            methods: method_sources,
            fields: field_sources,
            diagnostics,
            resolution_ranges,
            where_pending,
            unique_pending,
            duplicates,
            throws_pending,
            record,
        });
        Ok(ClassInfo {
            name: model.class_name(id),
            module: ModuleId::UNNAMED,
            package: model.class_package(id),
            major_version: self.options.major_version,
            minor_version: 0,
            flags,
            simple_name: class.simple_name,
            nesting: self.nesting(index),
            superclass: supers.superclass.clone(),
            interfaces: supers.interfaces.clone().into_boxed_slice(),
            type_params: class_params.into_boxed_slice(),
            type_vars: type_vars.into_boxed_slice(),
            generic_signature: class_generic,
            fields: fields.into_boxed_slice(),
            methods: methods.into_boxed_slice(),
            member_classes: class
                .members
                .iter()
                .map(|&m| self.classes()[m].id)
                .collect(),
            member_names: class
                .members
                .iter()
                .map(|&m| Some(self.classes()[m].simple_name))
                .collect(),
            enclosing_method: self.enclosing_method(model, index),
            nest_host: None,
            nest_members: Box::new([]),
            permitted_subclasses: self.permitted(model, index).into_boxed_slice(),
            record_components: record_components.into_boxed_slice(),
            source_file: file
                .path
                .file_name()
                .map(|n| Symbol::intern(&n.to_string_lossy())),
            annotation_types: Box::new([]),
            type_annos: None,
            annotation_meta: if class_flags & Flags::ANNOTATION.0 != 0 {
                self.annotation_meta(&scope, mods.as_ref())
            } else {
                merapi_model::AnnotationMeta::default()
            },
        })
    }

    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn ecj_duplicate_method(
        &self,
        model: &Model,
        index: usize,
        file: FileId,
        diagnostics: &mut Vec<Diagnostic>,
        reported: &mut Vec<usize>,
        (methods, method_sources, members, types, vars): (
            &[MethodInfo],
            &[MethodSource],
            &[ast::Member],
            &Types<'_>,
            &[TypeVarInfo],
        ),
        dup: usize,
        (member, name, params, varargs): (usize, Symbol, &[Type], bool),
    ) {
        if params.iter().any(|p| matches!(p, Type::Error))
            && let Some(MethodSource::Declared { member: first }) = method_sources.get(dup)
        {
            let texts = |m: usize| -> Vec<String> {
                let list = match members.get(m) {
                    Some(ast::Member::MethodDecl(m)) => m.parameters(),
                    Some(ast::Member::ConstructorDecl(c)) => c.parameters(),
                    _ => return Vec::new(),
                };
                list.into_iter()
                    .flat_map(|l| l.params().collect::<Vec<_>>())
                    .map(|p| {
                        p.ty()
                            .map(|t| t.syntax().text().to_string())
                            .unwrap_or_default()
                    })
                    .collect()
            };
            if texts(member) != texts(*first) {
                return;
            }
        }
        let class = self.classes()[index].id;
        let owner = self.ecj_short_readable(model, index, true);
        let earlier = &methods[dup];
        let key = if self.classes()[index].node.kind == ENUM_DECL
            && matches!(name.as_str(), "values" | "valueOf")
        {
            crate::ecj_messages::ENUM_SPECIAL_METHOD
        } else if *earlier.params == *params {
            crate::ecj_messages::DUPLICATE_METHOD
        } else {
            crate::ecj_messages::DUPLICATE_METHOD_ERASURE
        };
        let shown = |ps: &[Type], varargs: bool| {
            let mut shown: Vec<String> = ps
                .iter()
                .map(|p| ecj_local_display(types, vars, class, p))
                .collect();
            if varargs
                && let Some(last) = shown.last_mut()
                && let Some(element) = last.strip_suffix("[]")
            {
                *last = format!("{element}...");
            }
            shown.join(", ")
        };
        let mut report = |member: usize, ps: &[Type], varargs: bool| {
            if let Some(range) = members
                .get(member)
                .and_then(crate::check::ecj_member_header_range)
            {
                diagnostics.push(
                    Diagnostic::error(key)
                        .arg(name.as_str())
                        .arg(shown(ps, varargs))
                        .arg(owner.clone())
                        .at(Span::new(file, range)),
                );
            }
        };
        if !reported.contains(&dup) {
            reported.push(dup);
            if let Some(MethodSource::Declared { member }) = method_sources.get(dup) {
                report(
                    *member,
                    &earlier.params,
                    earlier.flags.contains(Flags::VARARGS),
                );
            }
        }
        report(member, params, varargs);
    }

    pub(crate) fn ecj_short_readable(&self, model: &Model, index: usize, generics: bool) -> String {
        let class = &self.classes()[index];
        if class.kind == NestKind::Anonymous {
            let supers = self.supers(model, index);
            let base = supers
                .interfaces
                .first()
                .or(supers.superclass.as_ref())
                .map(|t| Types::new(model, &self.syms).display(t))
                .unwrap_or_default();
            return format!("new {base}(){{}}");
        }
        let mut name = match (class.kind, class.outer) {
            (NestKind::Member, Some(o)) => format!(
                "{}.{}",
                self.ecj_short_readable(model, o, generics && class.has_outer_this),
                class.simple_name
            ),
            _ => class.simple_name.to_string(),
        };
        if generics && let Some(tps) = self.decl_type_params(index) {
            let names: Vec<String> = tps
                .params()
                .filter_map(|p| p.name())
                .map(|t| ast::token_name(&t).to_string())
                .collect();
            if !names.is_empty() {
                name = format!("{name}<{}>", names.join(","));
            }
        }
        name
    }

    fn duplicate_method(
        &self,
        cx: &dyn TypeContext,
        methods: &[MethodInfo],
        name: Symbol,
        params: &[Type],
        tparams: &[TypeVarId],
    ) -> Option<usize> {
        methods.iter().position(|m| {
            m.name == name
                && !m.flags.contains(Flags::CLASH)
                && m.params.len() == params.len()
                && (m
                    .params
                    .iter()
                    .zip(params)
                    .all(|(a, b)| a.erasure(cx) == b.erasure(cx))
                    || same_generic_args(
                        cx,
                        self.syms.object,
                        &m.type_params,
                        &m.params,
                        tparams,
                        params,
                    ))
        })
    }

    fn unique_clash(
        &self,
        cx: &dyn TypeContext,
        other: &MethodInfo,
        varargs: bool,
        params: &[Type],
        tparams: &[TypeVarId],
    ) -> UniqueClash {
        if varargs != other.flags.contains(Flags::VARARGS) {
            return UniqueClash::Varargs;
        }
        let object = self.syms.object;
        let same_args = match (tparams.is_empty(), other.type_params.is_empty()) {
            (_, true) => {
                params.len() == other.params.len()
                    && params
                        .iter()
                        .zip(other.params.iter())
                        .all(|(a, b)| equivalent_type(a, b, object))
            }
            (true, false) => false,
            (false, false) => same_generic_args(
                cx,
                object,
                tparams,
                params,
                &other.type_params,
                &other.params,
            ),
        };
        if same_args {
            UniqueClash::Duplicate
        } else {
            UniqueClash::Erasure
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn declare_type_params(
        &self,
        scope: &mut TypeScope<'_>,
        tps: &ast::TypeParameters,
        owner: TypeVarOwner,
        vars: &mut Vec<TypeVarInfo>,
        class: ClassId,
        push_names: bool,
        resolution_ranges: &mut Vec<(usize, usize)>,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Vec<TypeVarId> {
        let params: Vec<ast::TypeParameter> = tps.params().collect();
        let start = vars.len();
        let mut ids = Vec::with_capacity(params.len());
        for (i, p) in params.iter().enumerate() {
            let name = p
                .name()
                .map(|t| Symbol::intern(&ast::token_name(&t)))
                .unwrap_or_else(|| Symbol::intern("?"));
            let id = TypeVarId {
                class,
                index: (start + i) as u32,
            };
            vars.push(TypeVarInfo {
                name,
                owner,
                class_bound: None,
                interface_bounds: Box::new([]),
                requires_identity: false,
                bound_diagnosed: false,
                no_first_bound: false,
                missing_first_bound: None,
            });
            if push_names {
                scope.vars.push((name, id, false));
            }
            ids.push(id);
        }
        let file = scope.file_id();
        for (i, p) in params.iter().enumerate() {
            let bounds = p.bounds();
            let mut class_bound = None;
            let mut interface_bounds = Vec::new();
            let mut bound_diagnosed = false;
            let mut no_first_bound = false;
            let mut missing_first_bound = None;
            let mut bad_tail_bound = false;
            if bounds.is_empty() {
                class_bound = Some(self.syms.object_type());
            }
            for (j, b) in bounds.iter().enumerate() {
                let diag_start = diagnostics.len();
                let ty = scope.resolve_type(b, diagnostics);
                resolution_ranges.push((diag_start, diagnostics.len()));
                if matches!(ty, Type::Error) {
                    bound_diagnosed = true;
                    if j == 0 {
                        class_bound = Some(self.syms.object_type());
                        no_first_bound = self.options.ecj.active
                            && diagnostics[diag_start..].iter().any(|d| {
                                matches!(
                                    d.key,
                                    messages::WRONG_NUMBER_TYPE_ARGS
                                        | messages::TYPE_DOESNT_TAKE_PARAMS
                                )
                            });
                        if self.options.ecj.active
                            && !no_first_bound
                            && let ast::Type::ClassType(ct) = b
                        {
                            match scope.ecj_error_first_bound(b, ct) {
                                EcjFirstBound::Omit => no_first_bound = true,
                                EcjFirstBound::Missing(missing) => {
                                    missing_first_bound = Some(Symbol::intern(&missing));
                                }
                                EcjFirstBound::Type(bound) => match &bound {
                                    Type::Class(c) if self.source_flags(scope.model, c.class).0 => {
                                        class_bound = None;
                                        interface_bounds.push(bound);
                                    }
                                    _ => class_bound = Some(bound),
                                },
                            }
                        }
                    }
                    if j > 0 && !self.options.ecj.active {
                        bad_tail_bound = true;
                    }
                    continue;
                }
                let at = node_span(file, crate::attr::start(b.syntax()), b.syntax());
                if matches!(ty, Type::Array(_)) && self.options.ecj.active {
                    let shown = bound_display(
                        &Types::new(scope.model, &self.syms),
                        &ty,
                        &vars[start..],
                        &ids,
                    );
                    diagnostics.push(
                        Diagnostic::error(messages::BOUND_CANNOT_BE_ARRAY)
                            .arg(shown)
                            .at(at),
                    );
                    continue;
                }
                if j == 0
                    && self.options.ecj.active
                    && let Type::Class(c) = &ty
                    && let (false, is_final) = self.source_flags(scope.model, c.class)
                    && (is_final
                        || self
                            .class_index(c.class)
                            .is_some_and(|i| self.classes()[i].node.kind == RECORD_DECL))
                {
                    self.ecj_warn(
                        Diagnostic::warning(crate::ecj_messages::FINAL_BOUND_FOR_TYPE_VARIABLE)
                            .arg(vars[start + i].name.as_str())
                            .arg({
                                let mut shown = scope.ecj_short_class_name(c.class);
                                if !c.args.is_empty() {
                                    let types = Types::new(scope.model, &self.syms);
                                    let args: Vec<String> =
                                        c.args.iter().map(|a| types.display(a)).collect();
                                    shown = format!("{shown}<{}>", args.join(","));
                                }
                                shown
                            })
                            .at(Span::new(file, crate::unused::trimmed_range(b.syntax()))),
                    );
                }
                if j == 0 {
                    match &ty {
                        Type::TypeVar(_) => {
                            if bounds.len() > 1 && !self.options.ecj.active {
                                let second = &bounds[1];
                                diagnostics.push(
                                    Diagnostic::error(messages::TYPE_VAR_FOLLOWED_BY_BOUNDS).at(
                                        node_span(
                                            file,
                                            javac_type_pos(second.syntax()),
                                            second.syntax(),
                                        ),
                                    ),
                                );
                            }
                            class_bound = Some(ty);
                        }
                        Type::Class(c) if self.source_flags(scope.model, c.class).0 => {
                            interface_bounds.push(ty);
                        }
                        Type::Primitive(_) if self.options.ecj.active => {
                            diagnostics
                                .push(Diagnostic::error(messages::ECJ_PRIMITIVE_BOUND).at(at));
                            bound_diagnosed = true;
                        }
                        Type::Primitive(_) | Type::Array(_) if !self.options.ecj.active => {
                            diagnostics.push(
                                scope.type_found_req(&ty, "class", b.syntax()).at(node_span(
                                    file,
                                    javac_type_pos(b.syntax()),
                                    b.syntax(),
                                )),
                            );
                            bound_diagnosed = true;
                        }
                        _ => class_bound = Some(ty),
                    }
                    if matches!(class_bound, Some(Type::TypeVar(_))) && !self.options.ecj.active {
                        break;
                    }
                    continue;
                }
                if j == 1
                    && self.options.ecj.active
                    && matches!(class_bound, Some(Type::TypeVar(_)))
                {
                    let types = Types::new(scope.model, &self.syms);
                    diagnostics.push(
                        Diagnostic::error(messages::TYPE_VAR_FOLLOWED_BY_BOUNDS)
                            .arg(bound_display(&types, &ty, &vars[start..], &ids))
                            .at(crate::sealed::type_ref_span(file, b)),
                    );
                    let interface = ty
                        .class_id()
                        .is_some_and(|c| self.source_flags(scope.model, c).0);
                    if !interface {
                        continue;
                    }
                }
                match &ty {
                    Type::Class(c) if self.source_flags(scope.model, c.class).0 => {
                        let repeated = interface_bounds
                            .iter()
                            .chain(class_bound.iter())
                            .any(|t| t.class_id() == Some(c.class));
                        if repeated {
                            let node = b.syntax();
                            let has_args = node.children().any(|n| n.kind() == TYPE_ARGUMENTS);
                            let pos = match first_token(node, DOT) {
                                Some(dot) if !has_args => dot.text_range().start(),
                                _ => crate::annotate::type_tree_pos(node),
                            };
                            diagnostics.push(
                                Diagnostic::error(messages::REPEATED_INTERFACE)
                                    .at(node_span(file, pos, node)),
                            );
                        } else {
                            interface_bounds.push(ty)
                        }
                    }
                    Type::Array(_) | Type::TypeVar(_) | Type::Primitive(_)
                        if !self.options.ecj.active =>
                    {
                        diagnostics.push(
                            scope.type_found_req(&ty, "class", b.syntax()).at(node_span(
                                file,
                                javac_type_pos(b.syntax()),
                                b.syntax(),
                            )),
                        )
                    }
                    _ if self.options.ecj.active => {
                        let types = Types::new(scope.model, &self.syms);
                        diagnostics.push(
                            Diagnostic::error(crate::ecj_messages::BOUND_MUST_BE_AN_INTERFACE)
                                .arg(bound_display(&types, &ty, &vars[start..], &ids))
                                .at(crate::sealed::type_ref_span(file, b)),
                        )
                    }
                    _ => diagnostics.push(
                        Diagnostic::error(messages::INTERFACE_EXPECTED)
                            .arg(Types::new(scope.model, &self.syms).display(&ty))
                            .arg("")
                            .at(at),
                    ),
                }
            }
            let info = &mut vars[start + i];
            if bad_tail_bound {
                class_bound = Some(Type::Error);
                interface_bounds.clear();
            } else if class_bound.is_none() && interface_bounds.is_empty() && bound_diagnosed {
                class_bound = Some(self.syms.object_type());
            }
            info.class_bound = class_bound;
            info.interface_bounds = interface_bounds.into_boxed_slice();
            info.bound_diagnosed = bound_diagnosed;
            info.no_first_bound = no_first_bound;
            info.missing_first_bound = missing_first_bound;
        }
        ids
    }

    fn check_cyclic_type_vars(
        &self,
        vars: &mut [TypeVarInfo],
        class: ClassId,
        owner_desc: &dyn Fn(TypeVarOwner) -> (String, Option<ast::TypeParameters>),
        is_ctor: &dyn Fn(TypeVarOwner) -> bool,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        let record = self
            .class_index(class)
            .is_some_and(|index| matches!(self.decl(index), Some(ast::TypeDecl::RecordDecl(_))));
        let ctors: Vec<bool> = vars.iter().map(|v| record && is_ctor(v.owner)).collect();
        let mut order: Vec<usize> = (0..vars.len()).filter(|&i| ctors[i]).collect();
        order.extend((0..vars.len()).filter(|&i| !ctors[i]));
        for i in order {
            let mut current = i;
            let mut closing = i;
            let mut before_closing = i;
            let mut steps = 0;
            let cyclic = loop {
                match &vars[current].class_bound {
                    Some(Type::TypeVar(v)) if v.class == class => {
                        before_closing = closing;
                        closing = current;
                        current = v.index as usize;
                        steps += 1;
                        if current == i {
                            break true;
                        }
                        if steps > vars.len() {
                            break false;
                        }
                    }
                    _ => break false,
                }
            };
            if cyclic {
                let name = vars[i].name;
                if self.options.ecj.active {
                    if !self.type_var_bound_annotated(&vars[before_closing], owner_desc) {
                        let at = self.type_var_bound_span(class, &vars[closing], owner_desc);
                        let mut d = if closing == i {
                            Diagnostic::error(messages::HIERARCHY_CIRCULARITY_SELF_REFERENCE)
                                .arg(name.as_str())
                        } else {
                            Diagnostic::error(messages::HIERARCHY_CIRCULARITY)
                                .arg(vars[closing].name.as_str())
                                .arg(name.as_str())
                        };
                        if let Some(at) = at {
                            d = d.at(at);
                        }
                        diagnostics.push(d);
                    }
                } else {
                    let (owner, params) = owner_desc(vars[i].owner);
                    let mut d = Diagnostic::error(messages::CYCLIC_INHERITANCE).arg(name.as_str());
                    if let Some(at) = self.type_param_span(class, params, name) {
                        d = d.at(at);
                    }
                    d.where_clause = format!(
                        "\n  where {name} is a type-variable:\n    {name} extends {name} declared in {owner}"
                    );
                    diagnostics.push(d);
                }
                vars[i].class_bound = Some(self.syms.object_type());
                vars[i].bound_diagnosed = true;
            }
        }
    }

    fn type_var_first_bound(
        &self,
        var: &TypeVarInfo,
        owner_desc: &dyn Fn(TypeVarOwner) -> (String, Option<ast::TypeParameters>),
    ) -> Option<ast::Type> {
        owner_desc(var.owner).1.and_then(|params| {
            params
                .params()
                .find(|p| {
                    p.name()
                        .is_some_and(|t| ast::token_name(&t) == var.name.as_str())
                })
                .and_then(|p| p.bounds().into_iter().next())
        })
    }

    fn type_var_bound_annotated(
        &self,
        var: &TypeVarInfo,
        owner_desc: &dyn Fn(TypeVarOwner) -> (String, Option<ast::TypeParameters>),
    ) -> bool {
        self.type_var_first_bound(var, owner_desc).is_some_and(|b| {
            b.syntax()
                .descendants_with_tokens()
                .any(|e| e.kind() == ANNOTATION)
        })
    }

    fn type_var_bound_span(
        &self,
        class: ClassId,
        var: &TypeVarInfo,
        owner_desc: &dyn Fn(TypeVarOwner) -> (String, Option<ast::TypeParameters>),
    ) -> Option<Span> {
        let index = self.class_index(class)?;
        let file = self.files[self.classes()[index].file].file;
        self.type_var_first_bound(var, owner_desc)
            .map(|b| node_span(file, crate::attr::start(b.syntax()), b.syntax()))
            .or_else(|| self.type_param_span(class, owner_desc(var.owner).1, var.name))
    }

    fn type_param_span(
        &self,
        class: ClassId,
        params: Option<ast::TypeParameters>,
        name: Symbol,
    ) -> Option<Span> {
        let index = self.class_index(class)?;
        let file = self.files[self.classes()[index].file].file;
        params
            .and_then(|params| {
                params
                    .syntax()
                    .children()
                    .filter_map(ast::TypeParameter::cast)
                    .find(|p| {
                        p.name()
                            .is_some_and(|t| ast::token_name(&t) == name.as_str())
                    })
            })
            .map(|p| node_span(file, crate::attr::start(p.syntax()), p.syntax()))
            .or_else(|| {
                let node = self.class_node(index)?;
                Some(node_span(file, crate::attr::start(&node), &node))
            })
    }

    #[allow(clippy::too_many_arguments)]
    fn throws(
        &self,
        scope: &TypeScope<'_>,
        types: &Types<'_>,
        cx: &dyn TypeContext,
        clause: Option<ast::ThrowsClause>,
        file: FileId,
        diagnostics: &mut Vec<Diagnostic>,
        pending: &mut Vec<(Type, Type, Span)>,
    ) -> Box<[Type]> {
        let Some(clause) = clause else {
            return Box::new([]);
        };
        let throwable = self.syms.throwable_type();
        let mut out = Vec::new();
        for t in clause.types() {
            let _ = ECJ_INVISIBLE_CLASS.with(|slot| slot.take());
            let ty = if self.options.ecj.active {
                with_ecj_throws_args(|| scope.resolve_type(&t, diagnostics))
            } else {
                scope.resolve_type(&t, diagnostics)
            };
            if matches!(ty, Type::Error) {
                if self.options.ecj.active
                    && !has_type_arguments(&t)
                    && let Some(c) = ECJ_INVISIBLE_CLASS.with(|slot| slot.take())
                {
                    let recovered = Type::class(c);
                    if !types.is_subtype(&recovered, &throwable) {
                        let at = node_span(file, crate::attr::start(t.syntax()), t.syntax());
                        diagnostics.push(
                            Diagnostic::error(messages::CANNOT_THROW_TYPE)
                                .arg(crate::unused::Short(scope.model).short_type(&recovered))
                                .at(at),
                        );
                    }
                } else {
                    let _ = ECJ_INVISIBLE_CLASS.with(|slot| slot.take());
                }
                continue;
            }
            let parameterized = if self.options.ecj.active {
                is_bound_parameterized_type(&ty)
            } else {
                matches!(&ty, Type::Class(c) if !c.args.is_empty())
            };
            if self.options.ecj.active
                && (parameterized || has_type_arguments(&t))
                && scope.inaccessible_member_type(&ty)
            {
                out.push(ty);
                continue;
            }
            let erased = match &ty {
                Type::TypeVar(_) => ty.erasure(cx),
                _ => ty.clone(),
            };
            let erased = if self.options.ecj.active
                && let Type::TypeVar(v) = &ty
                && cx
                    .type_var(*v)
                    .and_then(|info| info.bounds().next())
                    .is_some_and(|bound| {
                        bound.is_parameterized() && scope.inaccessible_member_type(bound)
                    }) {
                Type::class(self.syms.object)
            } else {
                erased
            };
            if parameterized || !types.is_subtype(&erased, &throwable) {
                let mut span = node_span(file, crate::attr::start(t.syntax()), t.syntax());
                if (parameterized || (self.options.ecj.active && has_type_arguments(&t)))
                    && let Some(args) = t
                        .syntax()
                        .children()
                        .find(|n| n.kind() == merapi_syntax::SyntaxKind::TYPE_ARGUMENTS)
                {
                    span.range =
                        merapi_span::TextRange::new(span.range.start(), args.text_range().start());
                }
                pending.push((ty.clone(), erased, span));
            }
            out.push(ty);
        }
        out.into_boxed_slice()
    }

    fn parameters(
        &self,
        scope: &TypeScope<'_>,
        list: Option<ast::ParameterList>,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> (Vec<Type>, Vec<ParameterInfo>, bool) {
        let mut params = Vec::new();
        let mut infos = Vec::new();
        let mut varargs = false;
        if let Some(list) = list {
            for p in list.params() {
                let mut ty = match p.ty() {
                    Some(t) => scope.resolve_type(&t, diagnostics),
                    None => Type::Error,
                };
                for _ in 0..p.dims() {
                    ty = Type::array(ty);
                }
                if p.is_varargs() {
                    ty = Type::array(ty);
                    varargs = true;
                }
                let flags = if ast::has_modifier(p.syntax(), FINAL_KW) {
                    Flags::FINAL.0
                } else {
                    0
                };
                if self.options.ecj.active && (void_rooted(&ty) || other_modifiers(p.syntax())) {
                    ecj_parameter_checks(scope.file_id(), &p, diagnostics);
                }
                infos.push(ParameterInfo {
                    name: green_name_tok(p.syntax()).map(|t| Symbol::intern(t.as_str())),
                    flags: Flags(flags),
                });
                params.push(ty);
            }
        }
        (params, infos, varargs)
    }

    pub fn throws_diagnostics(&self, model: &Model, header: &Header) -> Vec<Diagnostic> {
        self.throws_diagnostics_in(model, header, None)
    }

    pub fn header_diagnostics_kept(&self, model: &Model, header: &Header) -> Vec<Diagnostic> {
        let out = self.header_diagnostics(model, header);
        if header.resolution_ranges.is_empty() {
            return out;
        }
        out.into_iter()
            .enumerate()
            .filter(|(i, _)| {
                let i = *i;
                !header
                    .resolution_ranges
                    .iter()
                    .any(|&(start, end)| start <= i && i < end)
            })
            .map(|(_, d)| d)
            .collect()
    }

    pub fn header_diagnostics(&self, model: &Model, header: &Header) -> Vec<Diagnostic> {
        let mut out = header.diagnostics.clone();
        if !header.where_pending.is_empty() {
            let types = Types::new(model, &self.syms);
            for (i, shown) in &header.where_pending {
                let d = out[*i].clone();
                out[*i] = d.arg(types.where_clause(shown));
            }
        }
        if !header.unique_pending.is_empty() {
            let types = Types::new(model, &self.syms);
            let location = |c: ClassId| match model.complete(c) {
                Ok(info) if matches!(info.nesting, merapi_model::Nesting::Anonymous { .. }) => {
                    types.class_display(c)
                }
                _ => types.class_symbol(c),
            };
            for p in &header.unique_pending {
                let sigs: &[&PendingSig] = if p.clash == UniqueClash::Duplicate {
                    &[&p.other]
                } else {
                    &[&p.sym, &p.other]
                };
                let shown: Vec<Type> = sigs
                    .iter()
                    .flat_map(|sig| {
                        sig.type_params
                            .iter()
                            .map(|v| Type::TypeVar(*v))
                            .chain(sig.params.iter().cloned())
                            .chain([sig.ret.clone()])
                    })
                    .collect();
                let sig = |sig: &PendingSig| {
                    let prefix = if sig.type_params.is_empty() {
                        String::new()
                    } else {
                        let names: Vec<String> = sig
                            .type_params
                            .iter()
                            .map(|v| types.display(&Type::TypeVar(*v)))
                            .collect();
                        format!("<{}>", names.join(","))
                    };
                    let last = sig.params.len().wrapping_sub(1);
                    let params: Vec<String> = sig
                        .params
                        .iter()
                        .enumerate()
                        .map(|(i, t)| match t {
                            Type::Array(e) if sig.varargs && i == last => {
                                format!("{}...", types.display(e))
                            }
                            _ => types.display(t),
                        })
                        .collect();
                    let name = match p.name {
                        Some(name) => name.to_string(),
                        None => types.class_symbol(p.class),
                    };
                    let ret = types.hidden(std::slice::from_ref(&sig.ret));
                    format!("{prefix}{name}({}){ret}", params.join(","))
                };
                let d = out[p.diagnostic].clone();
                out[p.diagnostic] = types.with_distinct_type_vars(&shown, || match p.clash {
                    UniqueClash::Duplicate => d
                        .arg(if p.name.is_some() {
                            "method"
                        } else {
                            "constructor"
                        })
                        .arg(sig(&p.other))
                        .arg(p.location)
                        .arg(location(p.class)),
                    UniqueClash::Varargs => d
                        .arg(sig(&p.sym))
                        .arg(sig(&p.other))
                        .arg(location(p.class))
                        .arg(types.where_clause(&shown)),
                    UniqueClash::Erasure => d
                        .arg(sig(&p.sym))
                        .arg(sig(&p.other))
                        .arg(types.where_clause(&shown)),
                });
            }
        }
        out
    }

    fn generated_record_member_pos(
        &self,
        index: usize,
        decl: Option<&ast::TypeDecl>,
        explicit_canonical: bool,
    ) -> TextSize {
        let last = match decl {
            Some(ast::TypeDecl::RecordDecl(d)) => d.header().and_then(|h| h.components().last()),
            _ => None,
        };
        let Some(c) = last else {
            return self.class_pos(index);
        };
        let pos = if explicit_canonical {
            c.name().map(|t| t.text_range().start())
        } else if let Some(t) = first_token(c.syntax(), ELLIPSIS) {
            Some(t.text_range().start())
        } else {
            c.ty().map(|t| javac_type_pos(t.syntax()))
        };
        pos.unwrap_or_else(|| self.class_pos(index))
    }

    pub fn throws_diagnostics_in(
        &self,
        model: &Model,
        header: &Header,
        range: Option<merapi_span::TextRange>,
    ) -> Vec<Diagnostic> {
        let types = Types::new(model, &self.syms);
        let throwable = self.syms.throwable_type();
        let parameterized = |ty: &Type| {
            if self.options.ecj.active {
                is_bound_parameterized_type(ty)
            } else {
                matches!(ty, Type::Class(c) if !c.args.is_empty())
            }
        };
        header
            .throws_pending
            .iter()
            .filter(|(_, _, at)| range.is_none_or(|r| r.contains_range(at.range)))
            .filter(|(ty, erased, _)| parameterized(ty) || !types.is_subtype(erased, &throwable))
            .map(|(ty, _, at)| {
                if parameterized(ty) {
                    Diagnostic::error(messages::PARAMETERIZED_THROWS_TYPE)
                        .arg(types.display(ty))
                        .at(*at)
                } else if self.options.ecj.active {
                    Diagnostic::error(messages::CANNOT_THROW_TYPE)
                        .arg(types.display(ty))
                        .at(*at)
                } else {
                    Diagnostic::error(messages::INCOMPATIBLE_TYPES)
                        .arg(types.display(ty))
                        .arg(types.display(&throwable))
                        .at(*at)
                }
            })
            .collect()
    }

    pub fn complete_all(&self, model: &Model) -> Vec<Diagnostic> {
        let parallel = rayon::current_num_threads() > 1;
        let mut first_class = vec![usize::MAX; self.files.len()];
        for (index, class) in self.classes().iter().enumerate().rev() {
            first_class[class.file] = index;
        }
        let first_class = |file: usize| match first_class[file] {
            usize::MAX => self.classes().len() + file,
            index => index,
        };
        let imports = |file: usize| {
            let _read = merapi_model::ReadUnit::enter_phase(model, 1, first_class(file));
            self.read_imported_classes(model, file);
        };
        if parallel {
            use rayon::prelude::*;
            (0..self.files.len()).into_par_iter().for_each(imports);
        } else if model.classfile_lint_given() {
            (0..self.files.len()).for_each(imports);
        }
        let mut out = Vec::new();
        let mut import_slots = Vec::new();
        let mut finished_imports = Vec::new();
        let mut file_diags: Vec<Vec<Diagnostic>> = Vec::with_capacity(self.files.len());
        for file in 0..self.files.len() {
            let _read = merapi_model::ReadUnit::enter_phase(model, 1, first_class(file));
            file_diags.push(self.scope(model, file).diagnostics.clone());
        }
        let eager =
            |c: &SourceClass| c.supported && matches!(c.kind, NestKind::Top | NestKind::Member);
        let roots: Vec<usize> = (0..self.classes().len())
            .filter(|&index| eager(&self.classes()[index]) && !self.inside_local(index))
            .collect();
        for &index in &roots {
            let _read = merapi_model::ReadUnit::enter_phase(model, 2, index);
            self.supers(model, index);
        }
        if parallel && !model.classfile_lint_given() {
            use rayon::prelude::*;
            roots.par_iter().for_each(|&index| {
                model.complete_speculatively(self.classes()[index].id);
            });
        }
        let mut emit_imports = |file: usize, out: &mut Vec<Diagnostic>| {
            if import_slots.iter().any(|&(_, f)| f == file) {
                return None;
            }
            out.extend(std::mem::take(&mut file_diags[file]));
            import_slots.push((out.len(), file));
            Some(import_slots.len() - 1)
        };
        let cycle_pending: Vec<Diagnostic> = if self.options.ecj.active {
            Vec::new()
        } else {
            self.cycles
                .get()
                .map(|cycles| {
                    cycles
                        .errors
                        .iter()
                        .filter(|(index, _)| {
                            eager(&self.classes()[*index]) && !self.inside_local(*index)
                        })
                        .map(|(_, d)| d.clone())
                        .collect()
                })
                .unwrap_or_default()
        };
        let mut cycle_remaining = cycle_pending.clone();
        let mut cycle_next = 0;
        for index in 0..self.classes().len() {
            if !eager(&self.classes()[index]) || self.inside_local(index) {
                continue;
            }
            let first_of_file = emit_imports(self.classes()[index].file, &mut out);
            let _read = merapi_model::ReadUnit::enter_phase(model, 4, index);
            for d in self.supers(model, index).diagnostics.iter().cloned() {
                if !cycle_remaining.is_empty()
                    && (d.key == messages::CYCLIC_INHERITANCE
                        || d.key == messages::CANT_RESOLVE_TYPE)
                    && let Some(pos) = cycle_remaining.iter().position(|x| x == &d)
                {
                    cycle_remaining.remove(pos);
                    let replacement = cycle_pending.get(cycle_next).cloned().unwrap_or(d);
                    cycle_next += 1;
                    out.push(replacement);
                    continue;
                }
                out.push(d);
            }
            if let Some(header) = self.header(model, index) {
                if self.options.ecj.active || !self.class_erroneous(index) {
                    out.extend(self.header_diagnostics(model, header));
                } else {
                    out.extend(self.header_diagnostics_kept(model, header));
                }
            }
            if let Some(slot) = first_of_file {
                finished_imports.push((slot, out.len()));
            }
        }
        if cycle_next < cycle_pending.len() {
            out.extend(cycle_pending[cycle_next..].iter().cloned());
        }
        for file in 0..self.files.len() {
            emit_imports(file, &mut out);
        }
        for (slot, at) in finished_imports {
            import_slots[slot].0 = at;
        }
        let mut entries: Vec<(Option<usize>, Diagnostic)> =
            out.into_iter().map(|d| (None, d)).collect();
        for (slot, file) in import_slots.into_iter().rev() {
            let _read = merapi_model::ReadUnit::enter_phase(model, 1, first_class(file));
            let found = self.static_import_diagnostics(model, file);
            entries.splice(slot..slot, found.into_iter().map(|d| (Some(file), d)));
        }
        let unread = |(_, d): &(Option<usize>, Diagnostic)| {
            d.key.raw.starts_with("compiler.err.cant.access:")
        };
        let ordered = entries.len() < 2
            || self.options.ecj.active
            || !cycle_pending.is_empty()
                && self
                    .cycles
                    .get()
                    .is_none_or(|cycles| cycles.qualifier_order.is_empty())
            || entries.iter().any(unread);
        let mut thrown = Vec::new();
        for index in 0..self.classes().len() {
            let class = &self.classes()[index];
            if class.supported
                || !matches!(class.kind, NestKind::Top | NestKind::Member)
                || self.inside_local(index)
            {
                continue;
            }
            if let Some(header) = self.header(model, index) {
                thrown.extend(self.throws_diagnostics(model, header));
            }
        }
        self.claim_anon_supertypes(model);
        let mut out = match ordered {
            true => entries.into_iter().map(|(_, d)| d).collect(),
            false => crate::enter_order::sort_entries(model, self, entries),
        };
        out.append(&mut thrown);
        out
    }

    pub(crate) fn superclass_before_attribution(
        &self,
        model: &Model,
        index: usize,
    ) -> Option<ClassId> {
        let superclass = match self.classes()[index].supers.get() {
            Some(supers) => supers.superclass.clone(),
            None => {
                SUPERS.with(|s| s.borrow_mut().push(self.supers_key(index)));
                let supers = self.compute_supers(model, index);
                SUPERS.with(|s| {
                    s.borrow_mut().pop();
                });
                supers.superclass
            }
        };
        superclass?.class_id()
    }

    pub(crate) fn inside_anonymous(&self, index: usize) -> bool {
        let mut outer = self.classes()[index].outer;
        while let Some(o) = outer {
            let c = &self.classes()[o];
            if c.kind == NestKind::Anonymous {
                return true;
            }
            outer = c.outer;
        }
        false
    }

    pub(crate) fn anon_claim(&self, index: usize) -> Option<AnonClaim> {
        self.anon_claims.lock().get(&index).cloned()
    }

    pub(crate) fn anon_super(&self, index: usize) -> Option<ClassId> {
        self.anon_supers.lock().get(&index).copied()
    }

    pub(crate) fn anon_type_super(&self, index: usize) -> Option<Type> {
        self.anon_type_supers.lock().get(&index).cloned()
    }

    fn claim_anon_supertypes(&self, model: &Model) {
        let ecj = self.options.ecj.active;
        for index in 0..self.classes().len() {
            let class = &self.classes()[index];
            if class.kind == NestKind::Local
                && class.supported
                && !ecj
                && class.outer.is_some()
                && !self.inside_anonymous(index)
                && self
                    .decl(index)
                    .is_some_and(|d| !decl_base_types(&d).is_empty())
            {
                let _read = self.local_enter_unit(model, index);
                let _ = self.supers(model, index);
                continue;
            }
            if class.kind != NestKind::Anonymous || !class.supported {
                continue;
            }
            let Some(enclosing) = class.outer else {
                continue;
            };
            let Some(node) = self.class_node(index) else {
                continue;
            };
            let Some(parent) = node.parent() else {
                continue;
            };
            if parent.kind() == ENUM_CONSTANT {
                let sup = self.classes()[enclosing].id;
                self.anon_type_supers.lock().insert(index, Type::class(sup));
                if !self.source_flags(model, sup).0 {
                    self.anon_supers.lock().insert(index, sup);
                }
                continue;
            }
            if parent.kind() != NEW_EXPR {
                continue;
            }
            let Some(new_expr) = ast::NewExpr::cast(parent) else {
                continue;
            };
            let Some(ct) = new_expr.ty() else {
                continue;
            };
            let _read = merapi_model::ReadUnit::enter_phase(model, 2, enclosing);
            let scope = self.type_scope(model, enclosing);
            let qualified = new_expr.outer().is_some();
            let mut cast_qualified = false;
            if let Some(qexpr) = new_expr.outer() {
                let mut cur = qexpr;
                loop {
                    match &cur {
                        ast::Expr::ParenExpr(p) => match p.expr() {
                            Some(inner) => cur = inner,
                            None => break,
                        },
                        ast::Expr::CastExpr(_) => {
                            cast_qualified = true;
                            break;
                        }
                        _ => break,
                    }
                }
                if !cast_qualified
                    && let ast::Expr::NameExpr(name_expr) = &cur
                    && let Some(tok) = name_expr.name()
                {
                    let name = ast::token_name(&tok).to_string();
                    let root = node.parent();
                    let declared = root
                        .as_ref()
                        .and_then(|r| scoped_var_declared(r.ancestors().skip(1), r.clone(), &name));
                    if let Some(declared) = declared
                        && let Some(init) = declared.init
                    {
                        let mut icur = init;
                        loop {
                            match icur {
                                ast::Expr::ParenExpr(p) => match p.expr() {
                                    Some(inner) => icur = inner,
                                    None => break,
                                },
                                ast::Expr::CastExpr(_) => {
                                    cast_qualified = true;
                                    break;
                                }
                                _ => break,
                            }
                        }
                    }
                }
            }
            let mut reusable = None;
            let mut early_type = None;
            let sup = if let Some(qexpr) = new_expr.outer() {
                let Some(owner) = self.qualifier_class(model, enclosing, &scope, &qexpr, &node)
                else {
                    continue;
                };
                let Some(tok) = ct.name() else {
                    continue;
                };
                let Some(member) = scope.member_type(owner, &ast::token_name(&tok)) else {
                    continue;
                };
                member
            } else {
                let mut diags = Vec::new();
                let (created, diamond) = scope.resolve_generic_class(&ct, &mut diags);
                let Some(sup) = created.class_id() else {
                    if let Some(sup) = scope.resolve_class_without_args(&ct)
                        && !self.source_flags(model, sup).0
                    {
                        self.anon_supers.lock().insert(index, sup);
                    }
                    continue;
                };
                early_type = Some(created.clone());
                if !qualified
                    && diags.is_empty()
                    && created_type_reusable(model, &created)
                    && !mentions_method_type_param(&node, &ct)
                {
                    reusable = Some(AnonCreated {
                        ty: created,
                        diamond,
                    });
                }
                sup
            };
            self.anon_type_supers
                .lock()
                .insert(index, early_type.unwrap_or_else(|| Type::class(sup)));
            if !self.source_flags(model, sup).0 {
                self.anon_supers.lock().insert(index, sup);
            }
            if ecj {
                continue;
            }
            let problems = model.supertype_problems(sup, enclosing);
            if !problems.is_empty() {
                let pos = u32::from(ct.syntax().text_range().start());
                let file = self.classes()[enclosing].file;
                for problem in &problems {
                    if let merapi_model::SupertypeProblem::Cycle(c) = problem {
                        let mut group = vec![*c];
                        if let Ok(info) = model.complete(*c) {
                            group.extend(info.interfaces.iter().filter_map(Type::class_id));
                            group.extend(info.superclass_id());
                        }
                        let mut sites = self.anon_first_sites.lock();
                        for g in group {
                            sites.entry(g).or_insert((file, pos));
                        }
                    }
                }
                self.anon_claims
                    .lock()
                    .insert(index, AnonClaim::Claimed(problems));
            } else if model.is_erroneous(sup) {
                let single = !qualified
                    && ct.qualifier().is_none()
                    && ct
                        .name()
                        .is_some_and(|t| scope.single_imported(&ast::token_name(&t)));
                if !single {
                    let claim = if cast_qualified {
                        AnonClaim::PoisonedCast
                    } else {
                        AnonClaim::Poisoned
                    };
                    self.anon_claims.lock().insert(index, claim);
                }
            } else if let Some(created) = reusable {
                self.anon_created.lock().insert(index, created);
            }
        }
    }

    pub(crate) fn anon_created(&self, index: usize) -> Option<AnonCreated> {
        self.anon_created.lock().get(&index).cloned()
    }

    pub(crate) fn qualifier_class(
        &self,
        model: &Model,
        enclosing: usize,
        scope: &TypeScope<'_>,
        expr: &ast::Expr,
        node: &SyntaxNode,
    ) -> Option<ClassId> {
        match expr {
            ast::Expr::NewExpr(ne) => {
                if ne.outer().is_some() {
                    return None;
                }
                let ct = ne.ty()?;
                let mut diags = Vec::new();
                let (created, _) = scope.resolve_generic_class(&ct, &mut diags);
                created.class_id()
            }
            ast::Expr::ThisExpr(t) if t.qualifier().is_none() => Some(self.classes()[enclosing].id),
            ast::Expr::ParenExpr(p) => {
                self.qualifier_class(model, enclosing, scope, &p.expr()?, node)
            }
            ast::Expr::NameExpr(name_expr) => {
                let tok = name_expr.name()?;
                let name = ast::token_name(&tok).to_string();
                match self.scoped_var_class(model, enclosing, scope, node, &name) {
                    Some(c) => c,
                    None => self.field_class(model, enclosing, &name),
                }
            }
            ast::Expr::CastExpr(c) => {
                let ty = c.ty()?;
                let mut diags = Vec::new();
                scope.resolve_type(&ty, &mut diags).class_id()
            }
            ast::Expr::MethodCall(mc)
                if mc.receiver().is_none() && mc.type_arguments().is_none() =>
            {
                let tok = mc.name()?;
                if tok.kind() != IDENT {
                    return None;
                }
                let name = ast::token_name(&tok).to_string();
                let argc = mc.args().map(|a| a.args().count()).unwrap_or(0);
                self.method_class(model, enclosing, &name, argc)
            }
            _ => None,
        }
    }

    fn field_class(&self, model: &Model, enclosing: usize, name: &str) -> Option<ClassId> {
        let mut current = Some(self.classes()[enclosing].id);
        let mut visited = Vec::new();
        while let Some(c) = current {
            if visited.contains(&c) || visited.len() > 64 {
                return None;
            }
            visited.push(c);
            if let Ok(info) = model.complete(c)
                && let Some(f) = info.fields.iter().find(|f| f.name.as_str() == name)
            {
                return f.ty.class_id();
            }
            current = self
                .superclass_of(model, c)
                .or_else(|| self.outer_class(model, c));
        }
        None
    }

    fn method_class(
        &self,
        model: &Model,
        enclosing: usize,
        name: &str,
        argc: usize,
    ) -> Option<ClassId> {
        let mut current = Some(self.classes()[enclosing].id);
        let mut visited = Vec::new();
        let mut found: Option<ClassId> = None;
        while let Some(c) = current {
            if visited.contains(&c) || visited.len() > 64 {
                return None;
            }
            visited.push(c);
            if let Ok(info) = model.complete(c) {
                for m in info
                    .methods
                    .iter()
                    .filter(|m| m.name.as_str() == name && m.params.len() == argc)
                {
                    let ret = m.ret.class_id()?;
                    match found {
                        None => found = Some(ret),
                        Some(prev) if prev != ret => return None,
                        _ => {}
                    }
                }
            }
            current = self
                .superclass_of(model, c)
                .or_else(|| self.outer_class(model, c));
        }
        found
    }

    fn scoped_var_class(
        &self,
        model: &Model,
        enclosing: usize,
        scope: &TypeScope<'_>,
        node: &SyntaxNode,
        name: &str,
    ) -> Option<Option<ClassId>> {
        let root = node.parent()?;
        let declared = scoped_var_declared(root.ancestors().skip(1), root.clone(), name)?;
        if let Some(ty) = &declared.ty {
            let mut diags = Vec::new();
            if let Some(c) = scope.resolve_type(ty, &mut diags).class_id() {
                return Some(Some(c));
            }
        }
        if let Some(init) = &declared.init {
            return Some(self.qualifier_class(model, enclosing, scope, init, node));
        }
        Some(None)
    }

    pub(crate) fn complete_deferred_imports(&self, model: &Model) {
        if self
            .deferred_imports_done
            .load(std::sync::atomic::Ordering::Acquire)
        {
            return;
        }
        let classes: Vec<ClassId> = self.deferred_imports.lock().iter().copied().collect();
        for class in classes {
            let _ = model.complete(class);
        }
        self.deferred_imports_done
            .store(true, std::sync::atomic::Ordering::Release);
    }

    fn read_imported_classes(&self, model: &Model, file: usize) {
        let module = self.files[file].module;
        for import in self.root(file).imports() {
            if import.is_module() || (import.is_on_demand() && !import.is_static()) {
                continue;
            }
            let Some(name) = import.name() else {
                continue;
            };
            let mut texts: Vec<String> = name
                .segments()
                .map(|t| ast::token_name(&t).to_string())
                .collect();
            if import.is_static() && !import.is_on_demand() {
                texts.pop();
            }
            if texts.len() < 2 {
                continue;
            }
            if let Some(class) = model.find_binary_class(module, &texts.join("/")) {
                let _ = model.complete(class);
            }
        }
    }

    pub(crate) fn refuse_constant(&self) {
        let deep = &self.deep_constant;
        deep.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn field_constant_cell(&self, index: usize, field: usize) -> Option<&ConstantCell> {
        let class = &self.classes()[index];
        let header = class.header.get()?;
        let cells = class
            .constants
            .get_or_init(|| header.fields.iter().map(|_| OnceLock::new()).collect());
        cells.get(field)
    }
}

pub enum TypeOrPackage {
    Type(ClassId),
    Denied(ClassId, bool),
    Package(String),
    Missing,
}

pub(crate) enum EcjFirstBound {
    Omit,
    Missing(String),
    Type(Type),
}

pub(crate) enum EcjTypeVarPath {
    Not,
    Unbounded(String),
    Missing {
        shown: String,
        end: TextSize,
    },
    Ambiguous {
        shown: String,
        end: TextSize,
    },
    NotVisible {
        shown: String,
        end: TextSize,
        class: Option<ClassId>,
    },
    Resolved(Type, String),
}

#[derive(Clone)]
pub struct TypeScope<'a> {
    pub model: &'a Model,
    pub sources: &'a Sources,
    pub file_index: usize,
    pub class: Option<ClassId>,
    pub vars: Vec<(Symbol, TypeVarId, bool)>,
    pub static_ctx: bool,
    pub header: bool,
    pub(crate) hidden_body: Option<TextRange>,
}

struct LocalCx<'a> {
    model: &'a Model,
    class: ClassId,
    vars: &'a [TypeVarInfo],
}

impl TypeContext for LocalCx<'_> {
    fn class_name(&self, class: ClassId) -> Symbol {
        self.model.class_name(class)
    }

    fn type_var(&self, var: TypeVarId) -> Option<&TypeVarInfo> {
        if var.class == self.class {
            self.vars.get(var.index as usize)
        } else {
            self.model.type_var_info(var)
        }
    }

    fn object_class(&self) -> ClassId {
        self.model.object_class()
    }
}

fn class_node_parent_kind(sources: &Sources, index: usize) -> Option<merapi_syntax::SyntaxKind> {
    sources
        .class_node(index)
        .and_then(|n| n.parent())
        .map(|p| p.kind())
}

fn local_display(types: &Types<'_>, vars: &[TypeVarInfo], class: ClassId, t: &Type) -> String {
    match t {
        Type::TypeVar(v) if v.class == class => vars
            .get(v.index as usize)
            .map(|i| i.name.to_string())
            .unwrap_or_default(),
        Type::Array(c) => format!("{}[]", local_display(types, vars, class, c)),
        other => types.display(other),
    }
}

fn ecj_local_display(types: &Types<'_>, vars: &[TypeVarInfo], class: ClassId, t: &Type) -> String {
    match t {
        Type::Class(c) if !c.args.is_empty() => {
            let args: Vec<String> = c
                .args
                .iter()
                .map(|a| ecj_local_display(types, vars, class, a))
                .collect();
            format!(
                "{}<{}>",
                types.display(&Type::class(c.class)),
                args.join(",")
            )
        }
        Type::Wildcard(w) => match &**w {
            merapi_model::Wildcard::Extends(b) => {
                format!("? extends {}", ecj_local_display(types, vars, class, b))
            }
            merapi_model::Wildcard::Super(b) => {
                format!("? super {}", ecj_local_display(types, vars, class, b))
            }
            _ => "?".to_string(),
        },
        Type::Array(c) => format!("{}[]", ecj_local_display(types, vars, class, c)),
        other => local_display(types, vars, class, other),
    }
}

fn recover_throws_arg(ty: &ast::Type, class: ClassId) -> Type {
    match ty {
        ast::Type::ArrayType(a) => a.element().map_or(Type::class(class), |e| {
            Type::array(recover_throws_arg(&e, class))
        }),
        ast::Type::WildcardType(w) => {
            let inner = w
                .bound()
                .map_or(Type::class(class), |b| recover_throws_arg(&b, class));
            Type::Wildcard(std::sync::Arc::new(match w.bound_kind() {
                Some(SUPER_KW) => Wildcard::Super(inner),
                _ => Wildcard::Extends(inner),
            }))
        }
        _ => Type::class(class),
    }
}

pub(crate) fn is_bound_parameterized_type(ty: &Type) -> bool {
    match ty {
        Type::Class(c) if !c.args.is_empty() => c.args.iter().any(
            |a| !matches!(a, Type::Wildcard(w) if matches!(**w, merapi_model::Wildcard::Unbounded)),
        ),
        _ => false,
    }
}

fn has_type_arguments(ty: &ast::Type) -> bool {
    match ty {
        ast::Type::ClassType(ct) => {
            ct.type_arguments().is_some()
                || ct
                    .qualifier()
                    .is_some_and(|q| has_type_arguments(&ast::Type::ClassType(q)))
        }
        ast::Type::ArrayType(a) => a.element().is_some_and(|e| has_type_arguments(&e)),
        ast::Type::WildcardType(w) => w.bound().is_some_and(|b| has_type_arguments(&b)),
        _ => false,
    }
}

fn duplicate_type_params(tps: &ast::TypeParameters) -> Vec<SyntaxToken> {
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for p in tps.params() {
        let Some(tok) = p.name() else {
            continue;
        };
        let name = ast::token_name(&tok).to_string();
        if seen.contains(&name) {
            out.push(tok);
        } else {
            seen.push(name);
        }
    }
    out
}

fn local_sig(
    types: &Types<'_>,
    vars: &[TypeVarInfo],
    class: ClassId,
    tparams: &[TypeVarId],
    name: &str,
    params: &[Type],
) -> String {
    let shown: Vec<String> = params
        .iter()
        .map(|p| local_display(types, vars, class, p))
        .collect();
    let prefix = if tparams.is_empty() {
        String::new()
    } else {
        let names: Vec<String> = tparams
            .iter()
            .map(|v| local_display(types, vars, class, &Type::TypeVar(*v)))
            .collect();
        format!("<{}>", names.join(","))
    };
    format!("{prefix}{name}({})", shown.join(","))
}

pub(crate) struct NameTok {
    token: rowan::GreenToken,
    owned: Option<Box<str>>,
    pub(crate) range: TextRange,
}

impl NameTok {
    pub(crate) fn from_green(token: &rowan::GreenTokenData, range: TextRange) -> NameTok {
        let owned = match merapi_syntax::literals::identifier_text(token.text()) {
            std::borrow::Cow::Borrowed(_) => None,
            std::borrow::Cow::Owned(text) => Some(text.into_boxed_str()),
        };
        NameTok {
            token: token.to_owned(),
            owned,
            range,
        }
    }

    pub(crate) fn as_str(&self) -> &str {
        match &self.owned {
            Some(text) => text,
            None => self.token.text(),
        }
    }
}

pub(crate) fn ecj_void_type(
    file: FileId,
    ty: Option<ast::Type>,
    name: Option<&SyntaxToken>,
    dims: usize,
    key: merapi_diag::MessageKey,
) -> Option<Diagnostic> {
    let ty = ty?;
    let mut element = ty.clone();
    while let ast::Type::ArrayType(a) = &element {
        element = a.element()?;
    }
    if !matches!(element, ast::Type::VoidType(_)) {
        return None;
    }
    if dims > 0 || matches!(ty, ast::Type::ArrayType(_)) {
        let at = Span::new(file, crate::unused::trimmed_range(ty.syntax()));
        return Some(Diagnostic::error(messages::VOID_ARRAY_TYPE).at(at));
    }
    let name = name?;
    let shown = ast::token_name(name).to_string();
    Some(Diagnostic::error(key).arg(shown).at(token_span(file, name)))
}

pub(crate) fn void_rooted(ty: &Type) -> bool {
    match ty {
        Type::Void => true,
        Type::Array(e) => void_rooted(e),
        _ => false,
    }
}

fn other_modifiers(node: &SyntaxNode) -> bool {
    node.green().children().any(|c| {
        c.as_node().is_some_and(|n| {
            n.kind().0 == MODIFIERS as u16
                && n.children().any(|t| {
                    t.as_token().is_some_and(|t| {
                        let kind = merapi_syntax::SyntaxKind::from_raw(t.kind().0);
                        kind != FINAL_KW
                            && (kind.is_reserved_keyword() || kind.is_contextual_keyword())
                    })
                })
        })
    })
}

pub(crate) fn has_annotated_modifiers(node: &SyntaxNode) -> bool {
    node.green().children().any(|c| {
        c.as_node().is_some_and(|n| {
            n.kind().0 == MODIFIERS as u16 && n.children().any(|t| t.kind().0 == ANNOTATION as u16)
        })
    })
}

fn ecj_parameter_checks(file: FileId, p: &ast::Parameter, diagnostics: &mut Vec<Diagnostic>) {
    let name = p.name();
    if let Some(name) = &name
        && modifier_flags(p.modifiers().as_ref()).0 & !Flags::FINAL.0 != 0
    {
        diagnostics.push(
            Diagnostic::error(messages::ECJ_PARAMETER_MODIFIER)
                .arg(ast::token_name(name).to_string())
                .at(token_span(file, name)),
        );
    }
    let dims = p.dims() + usize::from(p.is_varargs());
    if let Some(mut d) = ecj_void_type(
        file,
        p.ty(),
        name.as_ref(),
        dims,
        messages::ECJ_VOID_PARAMETER,
    ) {
        if d.key == messages::ECJ_VOID_PARAMETER {
            d = d.arg("{1}");
            let list = p.syntax().parent();
            let method = list.as_ref().and_then(|l| l.parent());
            if let (Some(list), Some(name)) = (list, method.and_then(|m| decl_name_of(&m))) {
                let end = list.text_range().end();
                d = d.at(span(file, name.text_range().start(), end));
            }
        }
        diagnostics.push(d);
    }
}

fn record_type_start(header: &ast::RecordHeader, name: TextSize) -> TextSize {
    header
        .components()
        .find(|c| c.name().is_some_and(|t| t.text_range().start() == name))
        .and_then(|c| c.ty())
        .map_or(name, |t| crate::attr::start(t.syntax()))
}

pub(crate) fn green_name_tok(node: &SyntaxNode) -> Option<NameTok> {
    let base = node.text_range().start();
    let green = node.green();
    let mut offset = base;
    for child in green.children() {
        if let rowan::NodeOrToken::Token(token) = child {
            let kind = merapi_syntax::SyntaxKind::from_raw(token.kind().0);
            if matches!(kind, IDENT | UNDERSCORE) {
                return Some(NameTok::from_green(
                    token,
                    TextRange::at(offset, token.text_len()),
                ));
            }
        }
        offset += child.text_len();
    }
    None
}

fn green_name_expr_tok(node: &SyntaxNode) -> Option<NameTok> {
    let base = node.text_range().start();
    let green = node.green();
    let mut offset = base;
    for child in green.children() {
        if let rowan::NodeOrToken::Node(name_expr) = child
            && name_expr.kind().0 == NAME_EXPR as u16
        {
            let mut inner_offset = offset;
            for inner in name_expr.children() {
                if let rowan::NodeOrToken::Token(token) = inner
                    && matches!(
                        merapi_syntax::SyntaxKind::from_raw(token.kind().0),
                        IDENT | UNDERSCORE
                    )
                {
                    return Some(NameTok::from_green(
                        token,
                        TextRange::at(inner_offset, token.text_len()),
                    ));
                }
                inner_offset += inner.text_len();
            }
            return None;
        }
        offset += child.text_len();
    }
    None
}

pub(crate) fn green_name_texts(node: &SyntaxNode) -> Vec<String> {
    let green = node.green();
    let mut out = Vec::new();
    for child in green.children() {
        if let rowan::NodeOrToken::Token(token) = child {
            let kind = merapi_syntax::SyntaxKind::from_raw(token.kind().0);
            if matches!(kind, IDENT | UNDERSCORE) {
                out.push(merapi_syntax::literals::identifier_text(token.text()).into_owned());
            }
        }
    }
    out
}

pub(crate) fn green_name_range(node: &SyntaxNode, index: usize) -> Option<TextRange> {
    let base = node.text_range().start();
    let green = node.green();
    let mut offset = base;
    let mut seen = 0usize;
    for child in green.children() {
        if let rowan::NodeOrToken::Token(token) = child {
            let kind = merapi_syntax::SyntaxKind::from_raw(token.kind().0);
            if matches!(kind, IDENT | UNDERSCORE) {
                if seen == index {
                    return Some(TextRange::at(offset, token.text_len()));
                }
                seen += 1;
            }
        }
        offset += child.text_len();
    }
    None
}

pub(crate) fn green_name_ranges(node: &SyntaxNode) -> Vec<TextRange> {
    let base = node.text_range().start();
    let green = node.green();
    let mut offset = base;
    let mut out = Vec::new();
    for child in green.children() {
        if let rowan::NodeOrToken::Token(token) = child {
            let kind = merapi_syntax::SyntaxKind::from_raw(token.kind().0);
            if matches!(kind, IDENT | UNDERSCORE) {
                out.push(TextRange::at(offset, token.text_len()));
            }
        }
        offset += child.text_len();
    }
    out
}

pub(crate) fn green_token_range(
    node: &SyntaxNode,
    pred: impl Fn(merapi_syntax::SyntaxKind) -> bool,
) -> Option<TextRange> {
    green_token_range_impl(node, pred, false)
}

pub(crate) fn green_token_range_last(
    node: &SyntaxNode,
    pred: impl Fn(merapi_syntax::SyntaxKind) -> bool,
) -> Option<TextRange> {
    green_token_range_impl(node, pred, true)
}

fn green_token_range_impl(
    node: &SyntaxNode,
    pred: impl Fn(merapi_syntax::SyntaxKind) -> bool,
    last: bool,
) -> Option<TextRange> {
    let base = node.text_range().start();
    let green = node.green();
    let mut offset = base;
    let mut found = None;
    for child in green.children() {
        if let rowan::NodeOrToken::Token(token) = child {
            let kind = merapi_syntax::SyntaxKind::from_raw(token.kind().0);
            if pred(kind) {
                let range = TextRange::at(offset, token.text_len());
                if last {
                    found = Some(range);
                } else {
                    return Some(range);
                }
            }
        }
        offset += child.text_len();
    }
    found
}

fn green_child_of(green: &rowan::GreenNodeData, kind: u16) -> Option<&rowan::GreenNodeData> {
    for child in green.children() {
        if let Some(node) = child.as_node()
            && node.kind().0 == kind
        {
            return Some(node);
        }
    }
    None
}

pub(crate) fn green_token_positions(
    green: &rowan::GreenNodeData,
    base: TextSize,
    kind: u16,
    out: &mut Vec<TextSize>,
) {
    fn go(
        green: &rowan::GreenNodeData,
        base: TextSize,
        kind: u16,
        out: &mut Vec<TextSize>,
        depth: u32,
    ) {
        if depth != 0 && depth & 0xff == 0 {
            stacker::maybe_grow(RED_ZONE, STACK_SEGMENT, || {
                go_inner(green, base, kind, out, depth)
            });
            return;
        }
        go_inner(green, base, kind, out, depth);
    }
    fn go_inner(
        green: &rowan::GreenNodeData,
        base: TextSize,
        kind: u16,
        out: &mut Vec<TextSize>,
        depth: u32,
    ) {
        let mut offset = base;
        for child in green.children() {
            match child {
                rowan::NodeOrToken::Node(node) => {
                    go(node, offset, kind, out, depth + 1);
                }
                rowan::NodeOrToken::Token(token) => {
                    if token.kind().0 == kind {
                        out.push(offset);
                    }
                }
            }
            offset += child.text_len();
        }
    }
    go(green, base, kind, out, 0);
}

thread_local! {
    static LOOKUP_BUF: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

struct LookupBuf(String);

impl LookupBuf {
    fn take() -> LookupBuf {
        LookupBuf(
            LOOKUP_BUF
                .with(|slot| slot.borrow_mut().take())
                .unwrap_or_default(),
        )
    }
}

impl std::ops::Deref for LookupBuf {
    type Target = String;

    fn deref(&self) -> &String {
        &self.0
    }
}

impl std::ops::DerefMut for LookupBuf {
    fn deref_mut(&mut self) -> &mut String {
        &mut self.0
    }
}

impl Drop for LookupBuf {
    fn drop(&mut self) {
        let mut text = std::mem::take(&mut self.0);
        text.clear();
        if text.capacity() <= 4096 {
            LOOKUP_BUF.with(|slot| {
                let mut slot = slot.borrow_mut();
                if slot.is_none() {
                    *slot = Some(text);
                }
            });
        }
    }
}

fn green_name_is(green: &rowan::GreenNodeData, name: &str) -> bool {
    let mut rest = name;
    let mut first = true;
    for child in green.children() {
        if let rowan::NodeOrToken::Token(token) = child {
            let kind = merapi_syntax::SyntaxKind::from_raw(token.kind().0);
            if matches!(kind, IDENT | UNDERSCORE) {
                if !first {
                    let Some(next) = rest.strip_prefix('.') else {
                        return false;
                    };
                    rest = next;
                }
                first = false;
                let text = merapi_syntax::literals::identifier_text(token.text());
                let Some(next) = rest.strip_prefix(text.as_ref()) else {
                    return false;
                };
                rest = next;
            }
        }
    }
    !first && rest.is_empty()
}

fn green_text_into(green: &rowan::GreenNodeData, out: &mut String) {
    fn go(green: &rowan::GreenNodeData, out: &mut String, depth: u32) {
        if depth != 0 && depth & 0xff == 0 {
            stacker::maybe_grow(RED_ZONE, STACK_SEGMENT, || go_inner(green, out, depth));
            return;
        }
        go_inner(green, out, depth);
    }
    fn go_inner(green: &rowan::GreenNodeData, out: &mut String, depth: u32) {
        for child in green.children() {
            match child {
                rowan::NodeOrToken::Node(node) => go(node, out, depth + 1),
                rowan::NodeOrToken::Token(token) => out.push_str(token.text()),
            }
        }
    }
    go(green, out, 0);
}

pub(crate) fn green_deprecation_flags_node(green: &rowan::GreenNodeData) -> u32 {
    let mut out = 0;
    for child in green.children() {
        let Some(annotation) = child.as_node() else {
            continue;
        };
        if annotation.kind().0 != ANNOTATION as u16 {
            continue;
        }
        let Some(name) = green_child_of(annotation, NAME as u16) else {
            continue;
        };
        if !green_name_is(name, "Deprecated") && !green_name_is(name, "java.lang.Deprecated") {
            continue;
        }
        out |= Flags::DEPRECATED.0;
        let mut for_removal = false;
        if let Some(args) = green_child_of(annotation, ANNOTATION_ARGS as u16) {
            for child in args.children() {
                let Some(pair) = child.as_node() else {
                    continue;
                };
                if pair.kind().0 != ANNOTATION_PAIR as u16 {
                    continue;
                }
                let mut pair_name = None;
                for part in pair.children() {
                    if let rowan::NodeOrToken::Token(token) = part {
                        let kind = merapi_syntax::SyntaxKind::from_raw(token.kind().0);
                        if matches!(kind, IDENT | UNDERSCORE) {
                            pair_name = Some(token.text());
                            break;
                        }
                    }
                }
                if pair_name != Some("forRemoval") {
                    continue;
                }
                let mut value_text = None;
                for part in pair.children() {
                    if let Some(node) = part.as_node() {
                        let mut text = String::new();
                        green_text_into(node, &mut text);
                        value_text = Some(text);
                    }
                }
                let Some(text) = value_text else {
                    continue;
                };
                if text.trim() == "true" {
                    for_removal = true;
                    break;
                }
            }
        }
        if for_removal {
            out |= Flags::DEPRECATED_REMOVAL.0;
        }
    }
    out
}

fn green_collect_suppressions(green: &rowan::GreenNodeData, out: &mut crate::lint::LintSet) {
    fn go(green: &rowan::GreenNodeData, out: &mut crate::lint::LintSet, depth: u32) {
        if depth != 0 && depth & 0xff == 0 {
            stacker::maybe_grow(RED_ZONE, STACK_SEGMENT, || go_inner(green, out, depth));
            return;
        }
        go_inner(green, out, depth);
    }
    fn go_inner(green: &rowan::GreenNodeData, out: &mut crate::lint::LintSet, depth: u32) {
        for child in green.children() {
            match child {
                rowan::NodeOrToken::Node(node) => go(node, out, depth + 1),
                rowan::NodeOrToken::Token(token) => {
                    if token.kind().0 == STRING_LITERAL as u16 {
                        let name = token.text().trim_matches('"');
                        if crate::lint::suppressible(name) {
                            *out |= crate::lint::category_bit(name);
                        }
                    }
                }
            }
        }
    }
    go(green, out, 0);
}

pub(crate) fn green_variable_suppressions_node(
    green: &rowan::GreenNodeData,
) -> crate::lint::LintSet {
    let mut out = 0;
    for child in green.children() {
        let Some(annotation) = child.as_node() else {
            continue;
        };
        if annotation.kind().0 != ANNOTATION as u16 {
            continue;
        }
        let Some(name) = green_child_of(annotation, NAME as u16) else {
            continue;
        };
        if !green_name_is(name, "SuppressWarnings")
            && !green_name_is(name, "java.lang.SuppressWarnings")
        {
            continue;
        }
        green_collect_suppressions(annotation, &mut out);
    }
    out
}

pub(crate) fn green_suppressions_node(green: &rowan::GreenNodeData) -> crate::lint::LintSet {
    let deprecated = if green_deprecation_flags_node(green) != 0 {
        crate::lint::WITHIN_DEPRECATED
    } else {
        0
    };
    deprecated | green_variable_suppressions_node(green)
}

pub fn deprecation_flags(mods: Option<&ast::Modifiers>) -> u32 {
    let Some(mods) = mods else {
        return 0;
    };
    let green = mods.syntax().green();
    green_deprecation_flags_node(&green)
}

pub fn decl_deprecation(decl: &SyntaxNode, mods: Option<&ast::Modifiers>, ecj: bool) -> u32 {
    let flags = deprecation_flags(mods);
    let documented = || match ecj {
        true => ecj_javadoc_deprecated(decl),
        false => javadoc_deprecated(decl),
    };
    if flags == 0 && documented() {
        Flags::DEPRECATED.0
    } else {
        flags
    }
}

pub(crate) fn ecj_javadoc_deprecated(decl: &SyntaxNode) -> bool {
    struct Walk {
        deprecated: bool,
        annotated: bool,
    }
    fn go(green: &rowan::GreenNodeData, modifiers: bool, walk: &mut Walk) -> bool {
        green.children().all(|child| match child {
            rowan::NodeOrToken::Node(node) if modifiers => {
                walk.annotated = true;
                go(node, true, walk)
            }
            rowan::NodeOrToken::Node(node) => go(node, node.kind().0 == MODIFIERS as u16, walk),
            rowan::NodeOrToken::Token(token) => {
                let kind = merapi_syntax::SyntaxKind::from_raw(token.kind().0);
                if kind == DOC_COMMENT {
                    walk.deprecated = doc_deprecated_ecj(token.text());
                }
                kind.is_trivia() || modifiers && walk.annotated
            }
        })
    }
    let mut walk = Walk {
        deprecated: false,
        annotated: false,
    };
    go(&decl.green(), false, &mut walk);
    walk.deprecated
}

fn green_leading_deprecated(green: &rowan::GreenNodeData) -> Option<bool> {
    fn go(green: &rowan::GreenNodeData, depth: u32) -> Option<bool> {
        if depth != 0 && depth & 0xff == 0 {
            return stacker::maybe_grow(RED_ZONE, STACK_SEGMENT, || go_inner(green, depth));
        }
        go_inner(green, depth)
    }
    fn go_inner(green: &rowan::GreenNodeData, depth: u32) -> Option<bool> {
        for child in green.children() {
            match child {
                rowan::NodeOrToken::Node(node) => {
                    if let Some(result) = go(node, depth + 1) {
                        return Some(result);
                    }
                }
                rowan::NodeOrToken::Token(token) => {
                    let kind = merapi_syntax::SyntaxKind::from_raw(token.kind().0);
                    if !kind.is_trivia() {
                        return Some(false);
                    }
                    if kind == DOC_COMMENT && doc_deprecated_javac(token.text()) {
                        return Some(true);
                    }
                }
            }
        }
        None
    }
    go(green, 0)
}

pub(crate) fn green_javadoc_deprecated_node(green: &rowan::GreenNodeData) -> bool {
    green_leading_deprecated(green).unwrap_or(false)
}

pub fn javadoc_deprecated(decl: &SyntaxNode) -> bool {
    let green = decl.green();
    green_javadoc_deprecated_node(&green)
}

fn doc_deprecated_javac(text: &str) -> bool {
    let Some(body) = text.strip_prefix("/**") else {
        return false;
    };
    if !body.contains("@deprecated") {
        return false;
    }
    let body = body.strip_suffix("*/").unwrap_or(body);
    body.split('\n').any(|line| {
        let line = line.trim_start().trim_start_matches('*').trim_start();
        line.strip_prefix("@deprecated")
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
    })
}

fn doc_deprecated_ecj(text: &str) -> bool {
    let decoded = merapi_syntax::unicode::decode_unicode_escapes(text);
    let Some(body) = decoded.strip_prefix("/**") else {
        return false;
    };
    let body = body.strip_suffix("*/").unwrap_or(body);
    for line in body.split('\n') {
        let bytes = line.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            match bytes[i] {
                b'*' | b' ' | b'\t' | b'\r' | 0x0c => i += 1,
                b'@' => {
                    if let Some(after) = line[i + 1..].strip_prefix("deprecated")
                        && after
                            .as_bytes()
                            .first()
                            .is_none_or(|c| c.is_ascii_whitespace() || *c == b'*')
                    {
                        return true;
                    }
                    i += 1;
                }
                _ => break,
            }
        }
    }
    false
}

pub fn has_annotation(mods: Option<&ast::Modifiers>, simple: &str) -> bool {
    mods.is_some_and(|m| {
        m.annotations().any(|a| {
            a.name().is_some_and(|n| {
                let t = n.text();
                t == simple || t.strip_prefix("java.lang.") == Some(simple)
            })
        })
    })
}

pub fn needs_signature(ty: &Type) -> bool {
    match ty {
        Type::Class(c) => !c.args.is_empty() || c.outer.as_ref().is_some_and(needs_signature),
        Type::Array(c) => needs_signature(c),
        Type::TypeVar(_) | Type::Wildcard(_) => true,
        _ => false,
    }
}

fn has_type_var(ty: &Type) -> bool {
    match ty {
        Type::TypeVar(_) => true,
        Type::Class(c) => c.args.iter().any(has_type_var),
        Type::Array(c) => has_type_var(c),
        Type::Wildcard(w) => match &**w {
            Wildcard::Unbounded => false,
            Wildcard::Extends(b) | Wildcard::Super(b) => has_type_var(b),
        },
        _ => false,
    }
}

impl Sources {
    pub(crate) fn is_unresolved_name(&self, class: ClassId) -> bool {
        self.unresolved_names.lock().contains(&class)
    }

    pub(crate) fn ecj_named_in_header(&self, model: &Model, ty: &Type) -> bool {
        fn collect(t: &Type, out: &mut FxHashSet<Type>) {
            match t {
                Type::Class(c) => {
                    c.args.iter().for_each(|a| collect(a, out));
                    if let Some(outer) = &c.outer {
                        collect(outer, out);
                    }
                    if needs_signature(t) {
                        out.insert(t.clone());
                    }
                }
                Type::Array(e) => collect(e, out),
                Type::Wildcard(w) => match &**w {
                    Wildcard::Unbounded => {}
                    Wildcard::Extends(b) | Wildcard::Super(b) => collect(b, out),
                },
                _ => {}
            }
        }
        let headers = self.ecj_header_types.get_or_init(|| {
            let mut out = FxHashSet::default();
            for class in self.classes() {
                if !matches!(class.kind, NestKind::Top | NestKind::Member) {
                    continue;
                }
                let Ok(info) = model.complete(class.id) else {
                    continue;
                };
                let params = info.type_params.iter();
                let bounds = params.filter_map(|&v| model.type_var_info(v));
                bounds.for_each(|v| v.bounds().for_each(|b| collect(b, &mut out)));
                let parents = info.superclass.iter().chain(info.interfaces.iter());
                parents.for_each(|t| collect(t, &mut out));
            }
            out
        });
        headers.contains(ty)
    }

    pub fn enum_constant_body(&self, index: usize) -> bool {
        let class = &self.classes()[index];
        class.kind == NestKind::Anonymous
            && class
                .outer
                .is_some_and(|o| self.classes()[o].node.kind == ENUM_DECL)
            && matches!(class_node_parent_kind(self, index), Some(ENUM_CONSTANT))
    }

    fn generic_local(&self, index: usize) -> bool {
        let class = &self.classes()[index];
        class.has_outer_this
            && class.outer.is_some_and(|o| match class.kind {
                NestKind::Local | NestKind::Anonymous => {
                    self.generic_local(o) || needs_signature(&self.source_this_type(o))
                }
                _ => self.generic_local(o),
            })
    }

    fn generic_local_type(&self, t: &Type) -> bool {
        match t {
            Type::Class(c) => self.class_index(c.class).is_some_and(|i| {
                self.generic_local(i)
                    && (!c.args.is_empty() || self.class_vars(i).is_empty())
                    && (self.classes()[i].kind != NestKind::Member
                        || match (&c.outer, self.classes()[i].outer) {
                            (Some(outer), _) => {
                                needs_signature(outer) || self.generic_local_type(outer)
                            }
                            (None, Some(o)) => {
                                self.generic_local_type(&Type::class(self.classes()[o].id))
                            }
                            (None, None) => false,
                        })
            }),
            Type::Array(e) => self.generic_local_type(e),
            _ => false,
        }
    }

    pub fn has_outer_instance(&self, model: &Model, class: ClassId) -> bool {
        match self.class_index(class) {
            Some(i) => self.classes()[i].has_outer_this,
            None => model.complete(class).is_ok_and(|info| {
                matches!(info.nesting, Nesting::Member { .. })
                    && !info.flags.intersects(Flags::STATIC | Flags::INTERFACE)
            }),
        }
    }

    pub fn instance_outer(&self, index: usize) -> Option<usize> {
        let class = &self.classes()[index];
        if class.early {
            class.outer.and_then(|o| self.instance_outer(o))
        } else {
            class.outer
        }
    }

    pub fn instance_outer_class(&self, model: &Model, class: ClassId) -> Option<ClassId> {
        match self.class_index(class) {
            Some(i) => self.instance_outer(i).map(|o| self.classes()[o].id),
            None => self.outer_class(model, class),
        }
    }

    pub fn outer_class(&self, model: &Model, class: ClassId) -> Option<ClassId> {
        match self.class_index(class) {
            Some(i) => self.classes()[i].outer.map(|o| self.classes()[o].id),
            None => match model.complete(class).ok()?.nesting {
                Nesting::TopLevel => None,
                Nesting::Member { outer } => Some(outer),
                Nesting::Local { enclosing } | Nesting::Anonymous { enclosing } => Some(enclosing),
            },
        }
    }

    pub fn source_as_super(&self, model: &Model, t: &Type, target: ClassId) -> Option<Type> {
        let mut seen = rustc_hash::FxHashSet::default();
        self.source_as_super_in(model, t, target, &mut seen)
    }

    fn drops_outer_arguments(&self, class: usize) -> bool {
        let outer = |&c: &usize| {
            let inner = self.classes()[c].has_outer_this;
            inner.then(|| self.instance_outer(c)).flatten()
        };
        std::iter::successors(outer(&class), outer).any(|o| !self.class_vars(o).is_empty())
    }

    fn class_file_as_super(
        &self,
        model: &Model,
        t: &Type,
        target: ClassId,
        seen: &mut rustc_hash::FxHashSet<ClassId>,
    ) -> Option<Type> {
        let Type::Class(ct) = t else {
            return None;
        };
        let info = model.complete(ct.class).ok()?;
        let types = Types::new(model, &self.syms);
        let raw = self.names_raw_class(model, ct);
        let (from, to) = match &ct.outer {
            Some(outer) => types.with_enclosing(ct, info, outer),
            None => (info.type_params.to_vec(), ct.args.to_vec()),
        };
        let mut supers = info.superclass.iter().chain(info.interfaces.iter());
        supers.find_map(|st| {
            let st = match raw {
                true => st.erasure(model),
                false => crate::generics::TypeOps::subst(&types, st, &from, &to),
            };
            let found = self.source_as_super_in(model, &st, target, seen)?;
            Some(if raw { found.erasure(model) } else { found })
        })
    }

    fn names_raw_class(&self, model: &Model, t: &merapi_model::ClassType) -> bool {
        let params = |c: ClassId| model.complete(c).map_or(0, |i| i.type_params.len());
        if params(t.class) != t.args.len() {
            return true;
        }
        if !self.has_outer_instance(model, t.class) {
            return false;
        }
        match &t.outer {
            Some(Type::Class(outer)) => self.names_raw_class(model, outer),
            _ => {
                let outer = |&c: &ClassId| {
                    let inner = self.has_outer_instance(model, c);
                    inner.then(|| self.outer_class(model, c)).flatten()
                };
                std::iter::successors(outer(&t.class), outer).any(|c| params(c) > 0)
            }
        }
    }

    fn source_as_super_in(
        &self,
        model: &Model,
        t: &Type,
        target: ClassId,
        seen: &mut rustc_hash::FxHashSet<ClassId>,
    ) -> Option<Type> {
        let c = t.class_id()?;
        if c == target {
            return Some(t.clone());
        }
        if !seen.insert(c) {
            return None;
        }
        let types = Types::new(model, &self.syms);
        let Some(i) = self.class_index(c) else {
            if self.options.ecj.active || target == self.syms.object {
                return crate::generics::TypeOps::as_super(&types, t, target);
            }
            return self.class_file_as_super(model, t, target, seen);
        };
        if self.entering(i) {
            return None;
        }
        let mut from = Vec::new();
        let mut to = Vec::new();
        let mut raw = false;
        let mut level = Some((t.clone(), i));
        while let Some((lt, li)) = level {
            let params = self.class_vars(li);
            let Type::Class(ct) = &lt else {
                break;
            };
            if !params.is_empty() {
                if ct.args.len() == params.len() {
                    from.extend(params.iter().map(|(_, v)| *v));
                    to.extend(ct.args.iter().cloned());
                } else {
                    raw = true;
                }
            }
            level = match (&ct.outer, self.classes()[li].has_outer_this) {
                (Some(o), true) => self.instance_outer(li).map(|oi| (o.clone(), oi)),
                (None, true) if !self.options.ecj.active => {
                    raw |= self.drops_outer_arguments(li);
                    None
                }
                _ => None,
            };
        }
        let s = self.supers(model, i);
        if s.superclass.is_none()
            && s.interfaces.is_empty()
            && self.classes()[i].kind == NestKind::Anonymous
            && self.classes()[i].anon_info().is_none()
            && let Some(early) = self.anon_type_super(i)
        {
            return self.source_as_super_in(model, &early, target, seen);
        }
        for st in s.superclass.iter().chain(s.interfaces.iter()) {
            let st = if raw {
                st.erasure(model)
            } else if from.is_empty() {
                st.clone()
            } else {
                crate::generics::TypeOps::subst(&types, st, &from, &to)
            };
            if let Some(found) = self.source_as_super_in(model, &st, target, seen) {
                return Some(match raw && !self.options.ecj.active {
                    true => found.erasure(model),
                    false => found,
                });
            }
        }
        None
    }

    pub fn source_this_type(&self, index: usize) -> Type {
        let class = &self.classes()[index];
        let args: Vec<Type> = self
            .class_vars(index)
            .iter()
            .map(|(_, v)| Type::TypeVar(*v))
            .collect();
        let outer = if class.has_outer_this {
            self.instance_outer(index)
                .map(|o| self.source_this_type(o))
                .filter(needs_signature)
        } else {
            None
        };
        if args.is_empty() && outer.is_none() {
            Type::class(class.id)
        } else {
            Type::parameterized(class.id, args, outer)
        }
    }
}

pub enum Lookup {
    Found(ClassId),
    TypeVar(TypeVarId, bool),
    Ambiguous(ClassId, ClassId),
    Erroneous,
    NotFound,
}

fn settled_supertypes() -> bool {
    SUPERS.with(|s| s.borrow().is_empty()) && IMPORTS.with(|s| s.borrow().is_empty())
}

pub(crate) fn is_class_level(node: &SyntaxNode) -> bool {
    let kind = node.kind();
    if class_decl_kind(kind) {
        return true;
    }
    if kind == COMPILATION_UNIT {
        return ast::CompilationUnit::cast(node.clone())
            .is_some_and(|c| c.is_implicitly_declared_class());
    }
    kind == CLASS_BODY
        && node
            .parent()
            .is_some_and(|p| matches!(p.kind(), NEW_EXPR | ENUM_CONSTANT))
}

pub(crate) fn type_param_named(node: &SyntaxNode, name: &str) -> bool {
    let green = node.green();
    let Some(tps) = green_child_of(&green, TYPE_PARAMETERS as u16) else {
        return false;
    };
    for child in tps.children() {
        let Some(param) = child.as_node() else {
            continue;
        };
        if param.kind().0 != TYPE_PARAMETER as u16 {
            continue;
        }
        for part in param.children() {
            if let rowan::NodeOrToken::Token(token) = part {
                let kind = merapi_syntax::SyntaxKind::from_raw(token.kind().0);
                if matches!(kind, IDENT | UNDERSCORE) {
                    if merapi_syntax::literals::identifier_text(token.text()).as_ref() == name {
                        return true;
                    }
                    break;
                }
            }
        }
    }
    false
}

enum ImportProblem {
    None,
    Hidden(usize),
    Error(usize, Box<Diagnostic>),
}

#[derive(Clone, Copy)]
pub(crate) enum MemberType {
    NotFound,
    Found(ClassId),
    Ambiguous(ClassId, ClassId),
}

struct MemberVisit {
    items: [std::mem::MaybeUninit<ClassId>; 65],
    len: usize,
}

impl MemberVisit {
    fn new() -> MemberVisit {
        MemberVisit {
            items: [const { std::mem::MaybeUninit::uninit() }; 65],
            len: 0,
        }
    }

    fn first(&self) -> ClassId {
        debug_assert!(self.len > 0);
        unsafe { self.items[0].assume_init() }
    }

    fn len(&self) -> usize {
        self.len
    }

    fn contains(&self, c: ClassId) -> bool {
        self.items[..self.len]
            .iter()
            .any(|x| unsafe { x.assume_init() } == c)
    }

    fn push(&mut self, c: ClassId) {
        self.items[self.len].write(c);
        self.len += 1;
    }
}

impl Sources {
    pub fn member_classes_named(&self, index: usize, name: Symbol) -> Option<ClassId> {
        self.classes()[index]
            .members
            .iter()
            .map(|&m| &self.classes()[m])
            .find(|m| m.simple_name == name && m.supported_or_defined())
            .map(|m| m.id)
    }

    pub fn find_member_type(&self, model: &Model, owner: ClassId, name: &str) -> Option<ClassId> {
        let mut visited = MemberVisit::new();
        self.member_type_in(model, owner, Symbol::intern(name), &mut visited, true, true)
    }

    pub fn find_member_type_doc(
        &self,
        model: &Model,
        owner: ClassId,
        name: &str,
    ) -> Option<ClassId> {
        let mut visited = MemberVisit::new();
        self.member_type_in(
            model,
            owner,
            Symbol::intern(name),
            &mut visited,
            true,
            false,
        )
    }

    fn superclass_of(&self, model: &Model, c: ClassId) -> Option<ClassId> {
        match self.class_index(c) {
            Some(i) => {
                if self.entering(i) {
                    return None;
                }
                let class = &self.classes()[i];
                if class.supers.get().is_none()
                    && IMPORTS.with(|s| s.borrow().contains(&self.supers_key(class.file)))
                {
                    return None;
                }
                self.supers(model, i)
                    .superclass
                    .as_ref()
                    .and_then(Type::class_id)
            }
            None => model.complete(c).ok()?.superclass_id(),
        }
    }

    fn package_member_inherited(&self, model: &Model, from: ClassId, owner: ClassId) -> bool {
        let package = model.class_package(owner);
        let mut sup = Some(from);
        let mut depth = 0;
        while let Some(c) = sup
            && c != owner
            && depth < 64
        {
            if model.class_package(c) != package {
                return false;
            }
            sup = self.superclass_of(model, c);
            depth += 1;
        }
        true
    }

    fn supertypes_of(&self, model: &Model, c: ClassId, f: &mut dyn FnMut(ClassId)) {
        let Some(i) = self.class_index(c) else {
            if let Ok(info) = model.complete(c) {
                info.supertype_ids().for_each(f);
            }
            return;
        };
        if self.entering(i) {
            return;
        }
        let class = &self.classes()[i];
        if class.supers.get().is_none() {
            if class.kind == NestKind::Anonymous && class.anon_info().is_none() {
                if let Some(sup) = self.anon_type_super(i).and_then(|sup| sup.class_id()) {
                    f(sup);
                }
                return;
            }
            if IMPORTS.with(|s| s.borrow().contains(&self.supers_key(class.file))) {
                return;
            }
        }
        let s = self.supers(model, i);
        s.superclass
            .iter()
            .chain(s.interfaces.iter())
            .filter_map(Type::class_id)
            .for_each(f);
    }

    fn direct_member_type(&self, model: &Model, owner: ClassId, name: Symbol) -> Option<ClassId> {
        match self.class_index(owner) {
            Some(i) => self.member_classes_named(i, name),
            None => {
                let info = model.complete(owner).ok()?;
                info.member_classes
                    .iter()
                    .zip(info.member_names.iter())
                    .find(|(_, n)| **n == Some(name))
                    .map(|(c, _)| *c)
            }
        }
    }

    fn inherited_member_type(
        &self,
        model: &Model,
        site: ClassId,
        owner: ClassId,
        name: Symbol,
        accessible: &dyn Fn(ClassId) -> bool,
        visited: &mut Vec<(ClassId, MemberType)>,
    ) -> MemberType {
        let mut best = MemberType::NotFound;
        self.supertypes_of(model, owner, &mut |sup| {
            if matches!(best, MemberType::Ambiguous(..)) || visited.len() > 512 {
                return;
            }
            let known = visited.iter().find(|(c, _)| *c == sup).map(|(_, m)| *m);
            let found = known.unwrap_or_else(|| {
                let slot = visited.len();
                visited.push((sup, MemberType::NotFound));
                let found = match self.direct_member_type(model, sup, name) {
                    Some(c) => {
                        let inherited = self.type_access_flags(model, c).is_some_and(|f| {
                            f.intersects(Flags(Flags::PUBLIC.0 | Flags::PROTECTED.0))
                                || !f.contains(Flags::PRIVATE)
                                    && self.package_member_inherited(model, site, sup)
                        });
                        if inherited && accessible(c) {
                            MemberType::Found(c)
                        } else {
                            MemberType::NotFound
                        }
                    }
                    None => self.inherited_member_type(model, site, sup, name, accessible, visited),
                };
                visited[slot].1 = found;
                found
            });
            best = match (best, found) {
                (MemberType::Found(a), MemberType::Found(b)) if a != b => {
                    MemberType::Ambiguous(a, b)
                }
                (MemberType::Found(a), MemberType::Ambiguous(b, _)) if self.options.ecj.active => {
                    MemberType::Ambiguous(a, b)
                }
                (MemberType::NotFound, other) => other,
                (current, _) => current,
            };
        });
        best
    }

    #[inline]
    pub(crate) fn checked_member_type(
        &self,
        model: &Model,
        owner: ClassId,
        name: Symbol,
        immediate: bool,
        accessible: &dyn Fn(ClassId) -> bool,
    ) -> MemberType {
        let mut visit = MemberVisit::new();
        let Some(c) = self.member_type_in(model, owner, name, &mut visit, immediate, true) else {
            return MemberType::NotFound;
        };
        if visit.len() == 1 {
            return MemberType::Found(c);
        }
        self.unique_member_type(model, owner, name, c, accessible)
    }

    #[inline(never)]
    fn unique_member_type(
        &self,
        model: &Model,
        owner: ClassId,
        name: Symbol,
        first: ClassId,
        accessible: &dyn Fn(ClassId) -> bool,
    ) -> MemberType {
        let search = |accessible: &dyn Fn(ClassId) -> bool| {
            let mut visited = vec![(owner, MemberType::NotFound)];
            self.inherited_member_type(model, owner, owner, name, accessible, &mut visited)
        };
        match search(&|_| true) {
            MemberType::Ambiguous(..) => match search(accessible) {
                MemberType::NotFound => MemberType::Found(first),
                found => found,
            },
            _ => MemberType::Found(first),
        }
    }

    pub(crate) fn type_ambiguity(
        &self,
        model: &Model,
        shown: &str,
        a: ClassId,
        b: ClassId,
    ) -> (merapi_diag::MessageKey, Vec<String>) {
        if self.options.ecj.active {
            return (messages::AMBIGUOUS_TYPE, vec![shown.to_string()]);
        }
        let name = shown.rsplit('.').next().unwrap_or(shown);
        (
            messages::REF_AMBIGUOUS,
            self.ambiguity_args(model, name, a, b),
        )
    }

    fn type_ambiguity_error(
        &self,
        model: &Model,
        shown: &str,
        a: ClassId,
        b: ClassId,
        at: Span,
    ) -> Diagnostic {
        let (key, args) = self.type_ambiguity(model, shown, a, b);
        args.into_iter()
            .fold(Diagnostic::error(key), Diagnostic::arg)
            .at(at)
    }

    fn member_type_in(
        &self,
        model: &Model,
        owner: ClassId,
        name: Symbol,
        visited: &mut MemberVisit,
        immediate: bool,
        visible_only: bool,
    ) -> Option<ClassId> {
        if visited.contains(owner) || visited.len() > 64 {
            return None;
        }
        visited.push(owner);
        if let Some(i) = self.class_index(owner) {
            if immediate && let Some(c) = self.member_classes_named(i, name) {
                if visited.len() == 1 {
                    return Some(c);
                }
                let mods = self
                    .class_index(c)
                    .and_then(|m| self.decl(m))
                    .as_ref()
                    .and_then(decl_modifiers);
                let has = |kw| mods.as_ref().is_some_and(|m| m.has(kw));
                let in_interface = matches!(
                    self.decl(i),
                    Some(ast::TypeDecl::InterfaceDecl(_) | ast::TypeDecl::AnnotationTypeDecl(_))
                );
                let inherited = !visible_only
                    || if has(PRIVATE_KW) {
                        false
                    } else if in_interface || has(PUBLIC_KW) || has(PROTECTED_KW) {
                        true
                    } else {
                        self.package_member_inherited(model, visited.first(), owner)
                    };
                return inherited.then_some(c);
            }
            if self.entering(i) {
                return None;
            }
            let class = &self.classes()[i];
            if class.supers.get().is_none()
                && class.kind == NestKind::Anonymous
                && class.anon_info().is_none()
            {
                return self
                    .anon_type_super(i)
                    .and_then(|sup| sup.class_id())
                    .and_then(|sup| {
                        self.member_type_in(model, sup, name, visited, true, visible_only)
                    });
            }
            if class.supers.get().is_none()
                && IMPORTS.with(|s| s.borrow().contains(&self.supers_key(class.file)))
            {
                return None;
            }
            let s = self.supers(model, i);
            return s
                .superclass
                .iter()
                .chain(s.interfaces.iter())
                .filter_map(Type::class_id)
                .find_map(|sup| {
                    self.member_type_in(model, sup, name, visited, true, visible_only)
                });
        }
        let Ok(info) = model.complete(owner) else {
            return None;
        };
        if immediate {
            let found = info
                .member_classes
                .iter()
                .zip(info.member_names.iter())
                .find(|(_, n)| **n == Some(name))
                .map(|(c, _)| *c);
            if let Some(c) = found {
                match model.complete(c) {
                    Ok(ci) => {
                        if matches!(ci.nesting, Nesting::Member { outer } if outer == owner) {
                            let f = ci.flags;
                            let accessible = !visible_only
                                || visited.len() == 1
                                || f.intersects(Flags(Flags::PUBLIC.0 | Flags::PROTECTED.0))
                                || (!f.contains(Flags::PRIVATE)
                                    && self.package_member_inherited(
                                        model,
                                        visited.first(),
                                        owner,
                                    ));
                            return accessible.then_some(c);
                        }
                    }
                    Err(e) => {
                        if e.detail.is_some()
                            || (!self.options.ecj.active
                                && matches!(model.source(c), ClassSource::Missing))
                        {
                            return Some(c);
                        }
                    }
                }
            }
        }
        info.supertype_ids()
            .find_map(|sup| self.member_type_in(model, sup, name, visited, true, visible_only))
    }

    fn method_type_var(
        &self,
        model: &Model,
        owner: usize,
        method: &SyntaxNode,
        name: &str,
    ) -> Option<TypeVarId> {
        let member = self
            .members(owner)
            .iter()
            .position(|m| m.syntax().text_range() == method.text_range())?;
        let info = model.complete(self.classes()[owner].id).ok()?;
        let header = self.header(model, owner)?;
        let mi = header
            .methods
            .iter()
            .position(|m| *m == MethodSource::Declared { member })?;
        info.methods[mi].type_params.iter().copied().find(|v| {
            model
                .type_var_info(*v)
                .is_some_and(|i| i.name.as_str() == name)
        })
    }
}

impl SourceClass {
    pub fn anon_info(&self) -> Option<AnonInfo> {
        self.anon.read().clone()
    }

    pub fn set_anon(&self, info: AnonInfo) -> bool {
        let mut slot = self.anon.write();
        let consistent = match (&*slot, self.supers.get()) {
            (Some(prev), Some(_)) => {
                prev.superclass == info.superclass && prev.interfaces == info.interfaces
            }
            _ => true,
        };
        *slot = Some(info);
        consistent
    }

    fn supported_or_defined(&self) -> bool {
        self.supported || self.kind != NestKind::Top
    }
}

pub fn annotation_arg(a: &ast::Annotation, element: &str) -> Option<SyntaxNode> {
    let args = a.args()?;
    let nodes: Vec<SyntaxNode> = args.syntax().children().collect();
    if let [single] = nodes.as_slice()
        && single.kind() != ANNOTATION_PAIR
    {
        return (element == "value").then(|| single.clone());
    }
    nodes.into_iter().find_map(|n| {
        let pair = ast::AnnotationPair::cast(n)?;
        let name = green_name_tok(pair.syntax())?;
        if name.as_str() != element {
            return None;
        }
        pair.syntax().children().last()
    })
}

pub fn last_ident(node: &SyntaxNode) -> Option<String> {
    fn walk(green: &rowan::GreenNodeData, depth: u32) -> Option<String> {
        if depth != 0 && depth & 0xff == 0 {
            return stacker::maybe_grow(RED_ZONE, STACK_SEGMENT, || walk_inner(green, depth));
        }
        walk_inner(green, depth)
    }
    fn walk_inner(green: &rowan::GreenNodeData, depth: u32) -> Option<String> {
        for child in green.children().rev() {
            match child {
                rowan::NodeOrToken::Node(n) => {
                    if let Some(found) = walk(n, depth + 1) {
                        return Some(found);
                    }
                }
                rowan::NodeOrToken::Token(t) => {
                    if matches!(
                        merapi_syntax::SyntaxKind::from_raw(t.kind().0),
                        IDENT | UNDERSCORE
                    ) {
                        return Some(
                            merapi_syntax::literals::identifier_text(t.text()).into_owned(),
                        );
                    }
                }
            }
        }
        None
    }
    let green = node.green();
    walk(&green, 0)
}

pub fn ident_segments(node: &SyntaxNode) -> Vec<String> {
    fn walk(green: &rowan::GreenNodeData, out: &mut Vec<String>, depth: u32) {
        if depth != 0 && depth & 0xff == 0 {
            stacker::maybe_grow(RED_ZONE, STACK_SEGMENT, || walk_inner(green, out, depth));
            return;
        }
        walk_inner(green, out, depth);
    }
    fn walk_inner(green: &rowan::GreenNodeData, out: &mut Vec<String>, depth: u32) {
        for child in green.children() {
            match child {
                rowan::NodeOrToken::Node(n) => walk(n, out, depth + 1),
                rowan::NodeOrToken::Token(t) => {
                    if matches!(
                        merapi_syntax::SyntaxKind::from_raw(t.kind().0),
                        IDENT | UNDERSCORE
                    ) {
                        out.push(merapi_syntax::literals::identifier_text(t.text()).into_owned());
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    let green = node.green();
    walk(&green, &mut out, 0);
    out
}

impl Sources {
    pub fn annotation_meta(
        &self,
        scope: &TypeScope<'_>,
        mods: Option<&ast::Modifiers>,
    ) -> merapi_model::AnnotationMeta {
        let mut meta = merapi_model::AnnotationMeta::default();
        let Some(mods) = mods else {
            return meta;
        };
        for a in mods.annotations() {
            let Some(name) = a.name() else {
                continue;
            };
            let segments = green_name_texts(name.syntax());
            let Some(c) = scope.resolve_dotted(&segments, a.syntax()) else {
                continue;
            };
            let values = |element: &str| -> Vec<SyntaxNode> {
                match annotation_arg(&a, element) {
                    Some(v) if v.kind() == ELEMENT_VALUE_ARRAY => v.children().collect(),
                    Some(v) => vec![v],
                    None => Vec::new(),
                }
            };
            match scope.model.class_name(c).as_str() {
                "java/lang/annotation/Retention" => {
                    meta.retention = values("value")
                        .first()
                        .and_then(last_ident)
                        .and_then(|n| merapi_model::Retention::from_name(&n));
                }
                "java/lang/annotation/Target" => {
                    meta.targets = Some(
                        values("value")
                            .iter()
                            .filter_map(last_ident)
                            .map(|n| Symbol::intern(&n))
                            .collect(),
                    );
                }
                "java/lang/annotation/Repeatable" => {
                    meta.repeatable_present = true;
                    meta.repeatable = values("value").first().and_then(|v| {
                        let lit = ast::ClassLiteral::cast(v.clone())?;
                        let ty = lit
                            .class_type()
                            .map(|t| t.syntax().clone())
                            .or_else(|| lit.ty().map(|t| t.syntax().clone()))?;
                        scope.resolve_dotted(&ident_segments(&ty), &ty)
                    });
                }
                "java/lang/annotation/Inherited" => meta.inherited = true,
                "java/lang/annotation/Documented" => meta.documented = true,
                _ => {}
            }
        }
        meta
    }
}

impl TypeScope<'_> {
    pub(crate) fn imported_in_error(&self, name: &str) -> bool {
        self.sources.options.javac >= 27
            && self
                .sources
                .scope(self.model, self.file_index)
                .erroneous
                .contains(&Symbol::intern(name))
    }

    pub(crate) fn names_type_var(&self, ct: &ast::ClassType) -> bool {
        let Some(name) = ct.name().filter(|_| ct.qualifier().is_none()) else {
            return false;
        };
        let found = self.lookup_type_in_scope(&ast::token_name(&name), ct.syntax());
        matches!(found, Lookup::TypeVar(..))
    }

    pub fn resolve_dotted(&self, segments: &[String], node: &SyntaxNode) -> Option<ClassId> {
        let first = segments.first()?;
        let (mut current, next) = match self.lookup_type(first, node) {
            Lookup::Found(c) => (c, 1),
            _ => (1..segments.len()).find_map(|i| {
                let internal = segments[..=i].join("/");
                self.sources
                    .find(self.model, self.file_index, &internal)
                    .or_else(|| {
                        self.sources
                            .class_named(self.sources.files[self.file_index].module, &internal)
                    })
                    .map(|c| (c, i + 1))
            })?,
        };
        for s in &segments[next..] {
            current = self.member_type(current, s)?;
        }
        Some(current)
    }

    pub(crate) fn ecj_unresolved_member_qualifier(&self, ty: &ast::Type) -> bool {
        let ast::Type::ClassType(ct) = ty else {
            return false;
        };
        if ct.qualifier().is_none() {
            return false;
        }
        let segments: Vec<String> = Self::qualified_type_name(ct)
            .split('.')
            .map(str::to_string)
            .collect();
        let Some(first) = segments.first() else {
            return false;
        };
        let (found, next) = match self.lookup_type_in_scope(first, ct.syntax()) {
            Lookup::Found(c) => (Some(c), 1),
            _ => (1..segments.len())
                .find_map(|i| {
                    let internal = segments[..=i].join("/");
                    self.sources
                        .find(self.model, self.file_index, &internal)
                        .or_else(|| {
                            self.sources
                                .class_named(self.sources.files[self.file_index].module, &internal)
                        })
                        .map(|c| (Some(c), i + 1))
                })
                .unwrap_or((None, segments.len())),
        };
        found.is_some() && next < segments.len()
    }

    pub fn file_id(&self) -> FileId {
        self.sources.files[self.file_index].file
    }

    pub fn find_type(&self, name: &str) -> Lookup {
        self.global_type(name)
    }

    pub(crate) fn static_type_error(class: ClassId) -> bool {
        STATIC_TYPE_ERROR.with(|e| e.get()) == Some(class)
    }

    pub fn lookup_type(&self, name: &str, node: &SyntaxNode) -> Lookup {
        let found = self.lookup_type_in_scope(name, node);
        if let Lookup::Found(c) = found {
            self.sources.record_use(
                crate::unused::Used::Class(c),
                self.file_id(),
                node.text_range().start(),
            );
        }
        found
    }

    fn enclosing_parameterized(&self, class: ClassId) -> bool {
        let mut current = self.sources.instance_outer_class(self.model, class);
        for _ in 0..64 {
            let Some(o) = current else {
                return false;
            };
            let generic = match self.sources.class_index(o) {
                Some(i) => !self.sources.class_vars(i).is_empty(),
                None => self
                    .model
                    .complete(o)
                    .is_ok_and(|i| !i.type_params.is_empty()),
            };
            if generic {
                return true;
            }
            current = self.sources.instance_outer_class(self.model, o);
        }
        false
    }

    fn ecj_method_scope_var(
        &self,
        node: &SyntaxNode,
        body: &SyntaxNode,
        name: &str,
        sym: Symbol,
        crossed: bool,
    ) -> Option<Lookup> {
        let method = method_declaring_var(body, name)?;
        let var = self.vars.iter().rev().find(|(n, _, c)| !*c && *n == sym);
        if let Some((_, v, _)) = var.filter(|_| !crossed) {
            return Some(Lookup::TypeVar(*v, false));
        }
        let owner = method
            .ancestors()
            .skip(1)
            .find(is_class_level)
            .and_then(|c| self.sources.class_at(self.file_index, &c))?;
        let var = self
            .sources
            .method_type_var(self.model, owner, &method, name)?;
        Some(Lookup::TypeVar(
            var,
            self.method_var_hidden(node, &method).0,
        ))
    }

    fn method_var_hidden(&self, node: &SyntaxNode, method: &SyntaxNode) -> (bool, bool) {
        let mut hidden = false;
        let mut left_class = false;
        let mut base_clause = None;
        let mut prev = node.clone();
        for anc in node.ancestors().skip(1) {
            if anc == *method {
                break;
            }
            match anc.kind() {
                METHOD_DECL => hidden |= ast::has_modifier(&anc, STATIC_KW),
                FIELD_DECL => {
                    hidden |= ast::has_modifier(&anc, STATIC_KW)
                        || anc.parent().and_then(|b| b.parent()).is_some_and(|c| {
                            matches!(c.kind(), INTERFACE_DECL | ANNOTATION_TYPE_DECL)
                        })
                }
                INITIALIZER => {
                    hidden |= ast::Initializer::cast(anc.clone()).is_some_and(|i| i.is_static())
                }
                LAMBDA_EXPR if self.sources.options.ecj.active => {
                    hidden |= anc
                        .ancestors()
                        .find(|a| {
                            matches!(a.kind(), METHOD_DECL | FIELD_DECL | INITIALIZER)
                                || is_class_level(a)
                        })
                        .is_some_and(|a| match a.kind() {
                            METHOD_DECL | FIELD_DECL => ast::has_modifier(&a, STATIC_KW),
                            INITIALIZER => ast::Initializer::cast(a).is_some_and(|i| i.is_static()),
                            _ => false,
                        })
                }
                _ if is_class_level(&anc) => {
                    let in_base = !matches!(prev.kind(), CLASS_BODY | ENUM_BODY | RECORD_HEADER)
                        && !matches!(anc.kind(), CLASS_BODY | COMPILATION_UNIT);
                    base_clause.get_or_insert(in_base);
                    if !in_base {
                        left_class = anc.kind() != CLASS_BODY;
                    }
                    hidden |= prev.kind() != MODIFIERS && declared_static(&anc);
                }
                _ => {}
            }
            prev = anc;
        }
        let hidden = hidden && (left_class || !self.sources.options.ecj.active);
        (hidden, base_clause == Some(true))
    }

    fn member_type_of(&self, index: usize, sym: Symbol) -> Option<Lookup> {
        if let Some(c) = self.sources.member_classes_named(index, sym) {
            return Some(Lookup::Found(c));
        }
        let class = self.sources.classes()[index].id;
        match self
            .sources
            .checked_member_type(self.model, class, sym, false, &|c| {
                self.member_class_accessible(c)
            }) {
            MemberType::Found(c) => Some(Lookup::Found(c)),
            MemberType::Ambiguous(a, b) => Some(Lookup::Ambiguous(a, b)),
            MemberType::NotFound => None,
        }
    }

    pub(crate) fn lookup_type_in_scope(&self, name: &str, node: &SyntaxNode) -> Lookup {
        let sources = self.sources;
        let sym = Symbol::intern(name);
        STATIC_TYPE_ERROR.with(|e| e.set(None));
        let mut static_only = false;
        let mut annotation_static = false;
        let mut member_base = false;
        let mut crossed = false;
        let mut base_of_local = false;
        let mut prev = node.clone();
        for anc in node.ancestors().skip(1) {
            match anc.kind() {
                BLOCK | SWITCH_GROUP | SWITCH_RULE
                    if self
                        .hidden_body
                        .is_some_and(|b| b.contains_range(anc.text_range())) => {}
                BLOCK
                    if sources.options.ecj.active
                        && let Some(found) =
                            self.ecj_method_scope_var(node, &anc, name, sym, crossed) =>
                {
                    return found;
                }
                BLOCK | SWITCH_GROUP | SWITCH_RULE
                    if !sources.files[self.file_index].has_local_classes => {}
                BLOCK | SWITCH_GROUP | SWITCH_RULE => {
                    let before = prev.text_range();
                    let mut offset = anc.text_range().start();
                    for child in anc.green().children() {
                        let Some(green) = child.as_node() else {
                            offset += child.as_token().map_or(0.into(), |t| t.text_len());
                            continue;
                        };
                        let range = TextRange::at(offset, green.text_len());
                        offset = range.end();
                        let kind = merapi_syntax::SyntaxKind::from_raw(green.kind().0);
                        if class_decl_kind(kind)
                            && let Some(stmt) = anc
                                .children()
                                .find(|c| c.text_range() == range && c.kind() == kind)
                            && decl_name_of(&stmt).is_some_and(|t| ast::token_name(&t) == name)
                            && let Some(i) = sources.class_at(self.file_index, &stmt)
                        {
                            return Lookup::Found(sources.classes()[i].id);
                        }
                        if range.contains_range(before) {
                            break;
                        }
                    }
                    if std::mem::take(&mut base_of_local)
                        && let Some(owner) = anc
                            .ancestors()
                            .find(is_class_level)
                            .and_then(|c| sources.class_at(self.file_index, &c))
                        && let Some(found) = self.member_type_of(owner, sym)
                    {
                        return found;
                    }
                }
                METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL => {
                    if type_param_named(&anc, name) {
                        if !crossed {
                            if let Some((_, v, _)) =
                                self.vars.iter().rev().find(|(n, _, c)| !*c && *n == sym)
                            {
                                return Lookup::TypeVar(*v, false);
                            }
                        } else if let Some(owner) = anc
                            .ancestors()
                            .skip(1)
                            .find(is_class_level)
                            .and_then(|c| sources.class_at(self.file_index, &c))
                            && let Some(v) = sources.method_type_var(self.model, owner, &anc, name)
                        {
                            let (hidden, base_clause) = self.method_var_hidden(node, &anc);
                            if !hidden
                                || base_clause
                                || sources.options.ecj.active
                                || sources.member_classes_named(owner, sym).is_none()
                            {
                                return Lookup::TypeVar(v, hidden);
                            }
                        }
                    }
                    let is_static = ast::has_modifier(&anc, STATIC_KW);
                    if is_static {
                        static_only = true;
                        annotation_static = false;
                    }
                }
                FIELD_DECL => {
                    let in_interface = anc
                        .parent()
                        .and_then(|b| b.parent())
                        .is_some_and(|c| matches!(c.kind(), INTERFACE_DECL | ANNOTATION_TYPE_DECL));
                    let is_static = in_interface || ast::has_modifier(&anc, STATIC_KW);
                    if is_static {
                        static_only = true;
                        annotation_static = false;
                    }
                }
                INITIALIZER => {
                    if ast::Initializer::cast(anc.clone()).is_some_and(|i| i.is_static()) {
                        static_only = true;
                        annotation_static = false;
                    }
                }
                COMPILATION_UNIT if !sources.has_implicit_class(self.file_index, &anc) => {}
                _ if is_class_level(&anc) => {
                    let Some(idx) = sources.class_at(self.file_index, &anc) else {
                        prev = anc;
                        continue;
                    };
                    let class = &sources.classes()[idx];
                    let failures = merapi_model::transient_failures();
                    let in_base = !matches!(prev.kind(), CLASS_BODY | ENUM_BODY | RECORD_HEADER)
                        && !matches!(anc.kind(), CLASS_BODY | COMPILATION_UNIT);
                    let tyvar = sources
                        .class_vars(idx)
                        .iter()
                        .find(|(n, _)| *n == sym)
                        .map(|(_, v)| *v);
                    let member = if in_base {
                        None
                    } else {
                        sources.member_classes_named(idx, sym)
                    };
                    if let Some(v) = tyvar
                        && (in_base || member.is_none())
                    {
                        return Lookup::TypeVar(v, static_only);
                    }
                    let found = match member {
                        Some(c) => Some(c),
                        None if in_base => None,
                        None if !self.model.completion_reads_tracked()
                            && class.absent_members.read().contains(&sym) =>
                        {
                            None
                        }
                        None => match sources.checked_member_type(
                            self.model,
                            class.id,
                            sym,
                            false,
                            &|c| self.member_class_accessible(c),
                        ) {
                            MemberType::Ambiguous(a, b) => return Lookup::Ambiguous(a, b),
                            MemberType::Found(c) => Some(c),
                            MemberType::NotFound => {
                                if class.kind != NestKind::Anonymous
                                    && settled_supertypes()
                                    && merapi_model::transient_failures() == failures
                                    && !self.model.completion_reads_tracked()
                                {
                                    class.absent_members.write().insert(sym);
                                }
                                None
                            }
                        },
                    };
                    if let Some(c) = found {
                        if static_only
                            && !member_base
                            && (!annotation_static || sources.options.ecj.active)
                            && sources.has_outer_instance(self.model, c)
                            && match sources.options.ecj.active {
                                true => !sources.class_vars(idx).is_empty(),
                                false => {
                                    sources.generic_with_outers(idx)
                                        && self.enclosing_parameterized(c)
                                }
                            }
                        {
                            STATIC_TYPE_ERROR.with(|e| e.set(Some(c)));
                        }
                        return Lookup::Found(c);
                    }
                    if sources.options.ecj.active
                        && class.kind == NestKind::Local
                        && class.simple_name == sym
                    {
                        return Lookup::Found(class.id);
                    }
                    base_of_local = !crossed
                        && in_base
                        && class.kind == NestKind::Local
                        && !sources.options.ecj.active;
                    crossed = true;
                    member_base = in_base
                        && !static_only
                        && prev.kind() != MODIFIERS
                        && class.kind == NestKind::Member
                        && !sources.options.ecj.active;
                    if class.static_ctx || prev.kind() == MODIFIERS && sources.options.ecj.active {
                        annotation_static =
                            prev.kind() == MODIFIERS && (annotation_static || !static_only);
                        static_only = true;
                    }
                }
                _ => {}
            }
            prev = anc;
        }
        self.global_type_sym(name, sym, Some(node))
    }

    fn global_type(&self, name: &str) -> Lookup {
        self.global_type_sym(name, Symbol::intern(name), None)
    }

    fn global_type_sym(&self, name: &str, sym: Symbol, node: Option<&SyntaxNode>) -> Lookup {
        let scope = self.sources.scope(self.model, self.file_index);
        let used = |key: crate::unused::ImportUse| {
            let file = self.file_id();
            self.sources.record_use(
                crate::unused::Used::Import(file, key),
                file,
                TextSize::from(0),
            );
        };
        if let Some(&c) = scope.single.get(&sym) {
            if let Some(&(_, other)) = scope
                .conflicting_single
                .iter()
                .find(|&&(n, id)| n == sym && id != c)
            {
                return Lookup::Ambiguous(c, other);
            }
            if self.sources.options.record_uses
                && !self.sources.files[self.file_index]
                    .classes
                    .iter()
                    .any(|&i| self.sources.classes()[i].id == c)
            {
                used(crate::unused::ImportUse::Single(sym));
            }
            return Lookup::Found(c);
        }
        let definitions = self.model.definitions();
        let tracked = self.model.completion_reads_tracked();
        if !tracked
            && let Some(&(at, c)) = scope.found.read().get(&sym)
            && at == definitions
        {
            return Lookup::Found(c);
        }
        if self.sources.options.javac >= 27 && scope.erroneous.contains(&sym)
            || scope.rejected.iter().any(|(n, _)| *n == sym)
        {
            return Lookup::Erroneous;
        }
        for &owner in scope
            .static_by_name
            .get(&sym)
            .map(Vec::as_slice)
            .unwrap_or(&[])
        {
            match self.static_imported_type(owner, sym) {
                MemberType::Found(c)
                    if (self.sources.static_member_type(self.model, c)
                        && self.sources.import_accessible(
                            self.model,
                            c,
                            self.sources.files[self.file_index].package,
                            self.sources.files[self.file_index].module,
                        ))
                        || is_bad_class_file(self.model, c)
                        || matches!(self.model.source(c), ClassSource::Missing) =>
                {
                    used(crate::unused::ImportUse::Static(owner, Some(sym)));
                    return Lookup::Found(c);
                }
                MemberType::Ambiguous(a, b) => return Self::ambiguous_import(a, b, node),
                _ => {}
            }
        }
        let stable = !self.sources.options.record_uses
            && !name.contains('$')
            && !scope.static_by_name.contains_key(&sym);
        let remember = |c: ClassId| {
            if stable && !self.model.completion_reads_tracked() {
                scope.found.write().insert(sym, (definitions, c));
            }
            Lookup::Found(c)
        };
        let package = self.sources.files[self.file_index].package;
        let mut internal = LookupBuf::take();
        internal.clear();
        let needed = package.as_str().len() + 1 + name.len();
        if internal.capacity() < needed {
            let extra = needed.saturating_sub(internal.len());
            internal.reserve_exact(extra);
        }
        if !package.as_str().is_empty() {
            internal.push_str(package.as_str());
            internal.push('/');
        }
        internal.push_str(name);
        let find = |internal: &str| self.sources.find(self.model, self.file_index, internal);
        if let Some(c) = find(&internal).filter(|&c| !self.javac_flat_name_rejected(c, name)) {
            return remember(c);
        }
        let module = self.sources.files[self.file_index].module;
        if self.model.source_requested(&internal) {
            return Lookup::Found(self.model.enter_class(module, &internal));
        }
        let mut find_in_package = |prefix: &str| {
            internal.clear();
            internal.push_str(prefix);
            internal.push('/');
            internal.push_str(name);
            find(&internal)
        };
        let importable = |c: &ClassId| {
            self.sources
                .import_accessible(self.model, *c, package, module)
        };
        let mut found: Option<ClassId> = None;
        let mut packages_only = true;
        for &(is_static, i) in &scope.star_order {
            let candidate = if is_static {
                packages_only = false;
                match self.static_imported_type(scope.static_on_demand[i], sym) {
                    MemberType::Ambiguous(a, b) => return Self::ambiguous_import(a, b, node),
                    MemberType::Found(c)
                        if self.sources.static_member_type(self.model, c)
                            || is_bad_class_file(self.model, c)
                            || matches!(self.model.source(c), ClassSource::Missing) =>
                    {
                        Some(c)
                    }
                    _ => None,
                }
            } else {
                let p = &scope.on_demand[i];
                match find(p.as_str()) {
                    Some(owner) => {
                        packages_only = false;
                        self.sources
                            .find_member_type(self.model, owner, name)
                            .filter(|&c| {
                                !matches!(self.model.source(c), ClassSource::Missing)
                                    && self
                                        .model
                                        .class_name(c)
                                        .as_str()
                                        .strip_prefix(self.model.class_name(owner).as_str())
                                        .and_then(|rest| rest.strip_prefix('$'))
                                        == Some(name)
                            })
                    }
                    None => find_in_package(p.as_str()),
                }
            };
            let candidate = match candidate {
                Some(c) => match self.sources.import_access(self.model, c, package, module) {
                    None => {
                        used(if is_static {
                            crate::unused::ImportUse::Static(scope.static_on_demand[i], None)
                        } else {
                            crate::unused::ImportUse::OnDemand(scope.on_demand[i])
                        });
                        return Lookup::Found(c);
                    }
                    Some(true) => Some(c),
                    Some(false) => None,
                },
                None => None,
            };
            if let Some(c) = candidate {
                used(if is_static {
                    crate::unused::ImportUse::Static(scope.static_on_demand[i], None)
                } else {
                    crate::unused::ImportUse::OnDemand(scope.on_demand[i])
                });
                match found {
                    Some(prev) if prev != c => return Lookup::Ambiguous(c, prev),
                    _ => found = Some(c),
                }
            }
        }
        if found.is_none() && !scope.ecj_module_packages.is_empty() {
            let class_in = |p: Symbol| {
                let internal = format!("{p}/{name}");
                self.sources
                    .find(self.model, self.file_index, &internal)
                    .filter(importable)
            };
            let used_import = |i: usize| {
                if let Some(start) = scope.ecj_module_imports[i] {
                    used(crate::unused::ImportUse::Module(start));
                }
            };
            match ecj_module_type(&scope.ecj_module_packages, class_in, used_import) {
                Lookup::Found(c) => found = Some(c),
                Lookup::NotFound => {}
                ambiguous => return ambiguous,
            }
        }
        if found.is_none() {
            for &(module, p) in &scope.module_packages {
                let internal = format!("{p}/{name}");
                if let Some(c) = self
                    .model
                    .find_class(module, &internal)
                    .filter(|c| importable(c))
                {
                    match found {
                        Some(prev) if prev != c => return Lookup::Ambiguous(c, prev),
                        _ => found = Some(c),
                    }
                }
            }
        }
        match found {
            Some(c) if packages_only => remember(c),
            Some(c) => Lookup::Found(c),
            None => Lookup::NotFound,
        }
    }

    pub fn member_type(&self, owner: ClassId, name: &str) -> Option<ClassId> {
        self.sources.find_member_type(self.model, owner, name)
    }

    pub(crate) fn checked_member_type(&self, owner: ClassId, name: &str) -> MemberType {
        self.sources
            .checked_member_type(self.model, owner, Symbol::intern(name), true, &|c| {
                self.member_class_accessible(c)
            })
    }

    pub(crate) fn rejected_import(&self, name: &str, at: Span) -> Option<Diagnostic> {
        let scope = self.sources.scope(self.model, self.file_index);
        let name = Symbol::intern(name);
        let (_, d) = scope.rejected.iter().find(|(n, _)| *n == name)?;
        d.clone().map(|d| d.at(at))
    }

    fn static_imported_type(&self, owner: ClassId, name: Symbol) -> MemberType {
        let file = &self.sources.files[self.file_index];
        self.sources
            .checked_member_type(self.model, owner, name, true, &|c| {
                self.sources.static_member_type(self.model, c)
                    && self
                        .sources
                        .import_accessible(self.model, c, file.package, file.module)
            })
    }

    fn ambiguous_import(a: ClassId, b: ClassId, node: Option<&SyntaxNode>) -> Lookup {
        let entered = node.is_some_and(|n| {
            n.ancestors()
                .any(|n| matches!(n.kind(), BLOCK | VARIABLE_DECLARATOR))
        });
        if entered {
            Lookup::Ambiguous(a, b)
        } else {
            Lookup::Ambiguous(b, a)
        }
    }

    fn member_class_accessible(&self, c: ClassId) -> bool {
        let Some(flags) = self.sources.type_access_flags(self.model, c) else {
            return true;
        };
        if flags.contains(Flags::PUBLIC) || self.same_package_class(c) {
            return true;
        }
        flags.contains(Flags::PROTECTED)
            && self
                .sources
                .outer_class(self.model, c)
                .is_some_and(|o| self.protected_type_accessible(o))
    }

    fn record_member_type_use(&self, found: ClassId, node: &SyntaxNode) {
        self.sources.record_use(
            crate::unused::Used::Class(found),
            self.file_id(),
            node.text_range().start(),
        );
    }

    fn protected_type_accessible(&self, declaring: ClassId) -> bool {
        let types = Types::new(self.model, &self.sources.syms);
        let mut current = if self.header {
            self.class
                .and_then(|x| self.sources.outer_class(self.model, x))
        } else {
            self.class
        };
        for _ in 0..64 {
            let Some(x) = current else { break };
            let interface = match self.sources.class_index(x) {
                Some(i) => self.sources.classes()[i].is_interface,
                None => types.is_interface(x),
            };
            if !interface {
                if types.is_subclass(x, declaring) {
                    return true;
                }
                let mut stack = vec![x];
                let mut seen: Vec<ClassId> = Vec::new();
                while let Some(c0) = stack.pop() {
                    if c0 == declaring {
                        return true;
                    }
                    if seen.contains(&c0) {
                        continue;
                    }
                    seen.push(c0);
                    match self.sources.class_index(c0) {
                        Some(i) => {
                            let sup = self.sources.supers(self.model, i);
                            if let Some(s) = sup.superclass.as_ref().and_then(|t| t.class_id()) {
                                stack.push(s);
                            }
                            stack.extend(sup.interfaces.iter().filter_map(|t| t.class_id()));
                        }
                        None => {
                            if let Ok(info) = self.model.complete(c0) {
                                if let Some(s) = info.superclass_id() {
                                    stack.push(s);
                                }
                                stack.extend(info.interfaces.iter().filter_map(|t| t.class_id()));
                            }
                        }
                    }
                }
            }
            current = self.sources.outer_class(self.model, x);
        }
        false
    }

    fn ecj_flat_name(&self, name: &str) -> Option<(bool, ClassId)> {
        if !name.contains('$') {
            return None;
        }
        let scope = self.sources.scope(self.model, self.file_index);
        if scope.single.contains_key(&Symbol::intern(name)) {
            return None;
        }
        let hit = |package: &str| {
            let internal = if package.is_empty() {
                name.to_string()
            } else {
                format!("{}/{name}", package.replace('.', "/"))
            };
            let c = self.sources.find(self.model, self.file_index, &internal)?;
            let kind = self.flat_name_nesting(c, name)?;
            Some((
                self.sources.class_index(c).is_none() || kind == NestKind::Member,
                c,
            ))
        };
        hit(self.sources.files[self.file_index].package.as_str())
            .or_else(|| scope.on_demand.iter().find_map(|p| hit(p.as_str())))
    }

    fn ecj_flat_name_error(&self, name: String, node: &SyntaxNode, at: Span) -> Diagnostic {
        if let Some((true, c)) = self.ecj_flat_name(&name) {
            self.ecj_missing_enclosing_member(c, node, at);
            Diagnostic::error(messages::ECJ_INTERNAL_TYPE_NAME)
                .arg(name)
                .at(at)
        } else {
            self.cant_resolve_unqualified(name, at)
        }
    }

    fn ecj_missing_enclosing_member(&self, c: ClassId, node: &SyntaxNode, at: Span) {
        if self.sources.class_index(c).is_some() {
            return;
        }
        let Some(outer) = self.model.complete(c).ok().and_then(|i| match i.nesting {
            merapi_model::Nesting::Member { outer } => Some(outer),
            _ => None,
        }) else {
            return;
        };
        if !self
            .model
            .complete(outer)
            .is_err_and(|e| e.kind == merapi_model::ErrorKind::NotFound && e.detail.is_none())
        {
            return;
        }
        let supertype = node.ancestors().any(|a| {
            matches!(
                a.kind(),
                EXTENDS_CLAUSE | IMPLEMENTS_CLAUSE | PERMITS_CLAUSE
            )
        });
        let order = (
            (u64::from(!self.header) << 60) | ((self.file_index as u64) << 32),
            0,
            TextSize::from(0),
            0,
            String::new(),
            at.range.start(),
        );
        let order = if supertype {
            order
        } else {
            ecj_member_order(node)
                .map_or((order.0, 1, order.2, 0, order.4, order.5), |(c, k, n)| {
                    (order.0, 0, c, k, n, order.5)
                })
        };
        let at = if supertype {
            at
        } else {
            Span::new(
                at.file,
                TextRange::new(TextSize::from(0), TextSize::from(0)),
            )
        };
        self.sources.ecj_indirect_first(
            outer,
            order,
            Diagnostic::error(messages::ECJ_INDIRECT_CLASS_FILES)
                .arg(self.model.class_name(outer).as_str().replace('/', "."))
                .at(at),
        );
    }

    fn javac_flat_name_rejected(&self, c: ClassId, name: &str) -> bool {
        if self.sources.options.ecj.active || !name.contains('$') {
            return false;
        }
        let Some(kind) = self.flat_name_nesting(c, name) else {
            return false;
        };
        if let Some(i) = self.sources.class_index(c) {
            let class = &self.sources.classes()[i];
            return kind != NestKind::Member
                || class.file < self.sources.options.explicit_files
                || self.sources.files[class.file].module != ModuleId::UNNAMED
                || !self
                    .model
                    .class_path_contains(self.model.class_name(c).as_str());
        }
        let Some(info) = self
            .model
            .complete(c)
            .ok()
            .filter(|_| kind == NestKind::Member)
        else {
            return false;
        };
        let merapi_model::Nesting::Member { outer } = info.nesting else {
            return false;
        };
        if self
            .model
            .missing_owners(c)
            .last()
            .is_none_or(|o| o.flat != self.model.class_name(outer))
        {
            return false;
        }
        if info.flags.contains(Flags::STATIC) {
            self.sources
                .probe_binary_dependencies
                .store(true, std::sync::atomic::Ordering::Relaxed);
            return false;
        }
        true
    }

    fn flat_name_nesting(&self, c: ClassId, name: &str) -> Option<NestKind> {
        let flat = self.model.class_name(c);
        if flat.as_str().rsplit('/').next() != Some(name) {
            return None;
        }
        let kind = match self.sources.class_index(c) {
            Some(i) => self.sources.classes()[i].kind,
            None => match self.model.complete(c).ok()?.nesting {
                merapi_model::Nesting::TopLevel => NestKind::Top,
                merapi_model::Nesting::Member { .. } => NestKind::Member,
                merapi_model::Nesting::Local { .. } => NestKind::Local,
                merapi_model::Nesting::Anonymous { .. } => NestKind::Anonymous,
            },
        };
        (kind != NestKind::Top).then_some(kind)
    }

    pub(crate) fn inaccessible_member_type(&self, t: &Type) -> bool {
        let c = match t {
            Type::Array(e) => return self.inaccessible_member_type(e),
            Type::Class(c) => c.class,
            _ => return false,
        };
        let Ok(info) = self.model.complete(c) else {
            return false;
        };
        let merapi_model::Nesting::Member { outer } = info.nesting else {
            return false;
        };
        let top = |mut x: ClassId| {
            for _ in 0..64 {
                match self.sources.outer_class(self.model, x) {
                    Some(o) => x = o,
                    None => break,
                }
            }
            x
        };
        let same_package = self.same_package_class(c);
        let accessible = if info.flags.contains(Flags::PRIVATE) {
            self.class.is_some_and(|here| top(here) == top(outer))
        } else if info.flags.contains(Flags::PROTECTED) {
            same_package || self.protected_type_accessible(outer)
        } else {
            info.flags.contains(Flags::PUBLIC) || same_package
        };
        !accessible
    }

    pub(crate) fn flat_name_access_error(&self, c: ClassId, at: Span) -> Option<Diagnostic> {
        let info = self.model.complete(c).ok()?;
        let types = Types::new(self.model, &self.sources.syms);
        let raw = self.sources.syms.raw;
        let (owner_class, method) = match info.nesting {
            merapi_model::Nesting::Member { outer } => (outer, None),
            merapi_model::Nesting::Local { enclosing }
            | merapi_model::Nesting::Anonymous { enclosing } => (
                enclosing,
                info.enclosing_method.as_ref().and_then(|m| m.method),
            ),
            merapi_model::Nesting::TopLevel => return None,
        };
        if self
            .model
            .complete(owner_class)
            .is_err_and(|e| e.detail.is_none())
        {
            return None;
        }
        let top = |mut x: ClassId| {
            for _ in 0..64 {
                match self.sources.outer_class(self.model, x) {
                    Some(o) => x = o,
                    None => break,
                }
            }
            x
        };
        let same_package = self.same_package_class(c);
        let accessible = if info.flags.contains(Flags::PRIVATE) {
            self.class.is_some_and(|here| top(here) == top(owner_class))
        } else if info.flags.contains(Flags::PROTECTED) {
            same_package || self.protected_type_accessible(owner_class)
        } else {
            info.flags.contains(Flags::PUBLIC) || same_package
        };
        if accessible {
            return None;
        }
        let shown_class = |x: ClassId| {
            if raw {
                self.sources.canonical_name(self.model, x)
            } else {
                types.class_display(x)
            }
        };
        let location = match method {
            Some((mname, mdesc)) => {
                let owner_info = self.model.complete(owner_class).ok()?;
                let m = owner_info
                    .methods
                    .iter()
                    .find(|m| m.name == mname && m.descriptor == mdesc)?;
                let shown = if mname.as_str() == "<init>" {
                    types.class_symbol(owner_class)
                } else {
                    mname.to_string()
                };
                let mut params = types.display_list(&m.params);
                if m.is_varargs() && params.ends_with("[]") {
                    params.truncate(params.len() - 2);
                    params.push_str("...");
                }
                format!(
                    "{}{shown}({params})",
                    crate::check::type_params_prefix(&types, &m.type_params)
                )
            }
            None => shown_class(owner_class),
        };
        let symbol = match info.nesting {
            merapi_model::Nesting::Anonymous { .. } => {
                let flat = info.name.as_str().replace('/', ".");
                if raw {
                    format!("compiler.misc.anonymous.class: {flat}")
                } else if method.is_none() {
                    format!("{}.", shown_class(owner_class))
                } else {
                    format!("<anonymous {flat}>")
                }
            }
            merapi_model::Nesting::Local { .. } if method.is_some() => info.simple_name.to_string(),
            merapi_model::Nesting::Local { .. } => {
                format!("{}.{}", shown_class(owner_class), info.simple_name)
            }
            _ => shown_class(c),
        };
        let key = if info.flags.contains(Flags::PRIVATE) {
            messages::PRIVATE_ACCESS
        } else if info.flags.contains(Flags::PROTECTED) {
            messages::PROTECTED_ACCESS
        } else {
            messages::CLASS_NOT_PUBLIC
        };
        Some(Diagnostic::error(key).arg(symbol).arg(location).at(at))
    }

    fn ambiguous_member_type(
        &self,
        ct: &ast::ClassType,
        a: ClassId,
        b: ClassId,
        at: Span,
    ) -> Diagnostic {
        let at = if self.sources.options.ecj.active {
            span(
                self.file_id(),
                Self::class_type_span_start(ct),
                Self::class_type_name_end(ct),
            )
        } else {
            at
        };
        self.sources
            .type_ambiguity_error(self.model, &Self::qualified_type_name(ct), a, b, at)
    }

    fn inherited_type_access_error(
        &self,
        here: ClassId,
        ct: &ast::ClassType,
        name: &str,
        at: Span,
    ) -> Option<Diagnostic> {
        let name = Symbol::intern(name);
        let mut enclosing = self.sources.outer_class(self.model, here);
        let mut visited = FxHashSet::default();
        while let Some(owner) = enclosing {
            let mut superclass = self.sources.superclass_of(self.model, owner);
            while let Some(parent) = superclass.filter(|&class| visited.insert(class)) {
                if let Some(member) = self.sources.direct_member_type(self.model, parent, name)
                    && let Some(error) =
                        self.member_type_access_error(ct, parent, member, at, false)
                {
                    return Some(error);
                }
                superclass = self.sources.superclass_of(self.model, parent);
            }
            enclosing = self.sources.outer_class(self.model, owner);
        }
        None
    }

    fn member_type_access_error(
        &self,
        ct: &ast::ClassType,
        owner: ClassId,
        c: ClassId,
        at: Span,
        via_type_var: bool,
    ) -> Option<Diagnostic> {
        let flags = self.sources.type_access_flags(self.model, c)?;
        if flags.contains(Flags::PUBLIC) {
            return None;
        }
        if flags.contains(Flags::PROTECTED) {
            if self.same_package_class(c) {
                return None;
            }
            let declaring = self.sources.outer_class(self.model, c).unwrap_or(owner);
            if self.protected_type_accessible(declaring) {
                return None;
            }
            let types = Types::new(self.model, &self.sources.syms);
            if self.sources.options.ecj.active {
                ECJ_INVISIBLE_CLASS.with(|slot| slot.set(Some(c)));
                return Some(
                    Diagnostic::error(messages::ECJ_TYPE_NOT_VISIBLE)
                        .arg(Self::qualified_type_name(ct))
                        .at(span(
                            self.file_id(),
                            Self::class_type_span_start(ct),
                            Self::class_type_name_end(ct),
                        )),
                );
            }
            let shown = |class| {
                if self.sources.syms.raw {
                    self.sources.canonical_name(self.model, class)
                } else {
                    types.class_display(class)
                }
            };
            return Some(
                Diagnostic::error(messages::PROTECTED_ACCESS)
                    .arg(shown(c))
                    .arg(shown(declaring))
                    .at(at),
            );
        }
        if !flags.contains(Flags::PRIVATE) {
            if self.same_package_class(c) {
                return None;
            }
            if self.sources.options.ecj.active {
                ECJ_INVISIBLE_CLASS.with(|slot| slot.set(Some(c)));
                return Some(
                    Diagnostic::error(messages::ECJ_TYPE_NOT_VISIBLE)
                        .arg(Self::qualified_type_name(ct))
                        .at(span(
                            self.file_id(),
                            Self::class_type_span_start(ct),
                            Self::class_type_name_end(ct),
                        )),
                );
            }
            let declaring = self.sources.outer_class(self.model, c).unwrap_or(owner);
            let types = Types::new(self.model, &self.sources.syms);
            let shown = |class| {
                if self.sources.syms.raw {
                    self.sources.canonical_name(self.model, class)
                } else {
                    types.class_display(class)
                }
            };
            return Some(
                Diagnostic::error(messages::CLASS_NOT_PUBLIC)
                    .arg(shown(c))
                    .arg(shown(declaring))
                    .at(at),
            );
        }
        let here = self.class?;
        let top = |mut x: ClassId| {
            for _ in 0..64 {
                match self.sources.outer_class(self.model, x) {
                    Some(o) => x = o,
                    None => break,
                }
            }
            x
        };
        let outside = self.header
            && self
                .sources
                .class_index(here)
                .is_some_and(|i| self.sources.classes()[i].kind == NestKind::Top)
            && (self.sources.options.ecj.active || !self.sources.class_is_cyclic(here));
        if top(here) == top(c) && !outside && !(via_type_var && !self.sources.options.ecj.active) {
            return None;
        }
        if self.ecj_cycle_ref(ct) {
            return None;
        }
        if self.sources.options.ecj.active {
            ECJ_INVISIBLE_CLASS.with(|slot| slot.set(Some(c)));
            return Some(
                Diagnostic::error(messages::ECJ_TYPE_NOT_VISIBLE)
                    .arg(Self::qualified_type_name(ct))
                    .at(span(
                        self.file_id(),
                        Self::class_type_span_start(ct),
                        Self::class_type_name_end(ct),
                    )),
            );
        }
        let types = crate::types::Types::new(self.model, &self.sources.syms);
        let shown = |x: ClassId| {
            if self.sources.syms.raw {
                self.sources.canonical_name(self.model, x)
            } else {
                types.class_display(x)
            }
        };
        Some(
            Diagnostic::error(messages::PRIVATE_ACCESS)
                .arg(shown(c))
                .arg(shown(owner))
                .at(at),
        )
    }

    fn ecj_cycle_ref(&self, ct: &ast::ClassType) -> bool {
        if !self.sources.options.ecj.active {
            return false;
        }
        let Some(index) = self.class.and_then(|c| self.sources.class_index(c)) else {
            return false;
        };
        self.sources.cycles.get().is_some_and(|cycles| {
            cycles
                .ecj_cycle_refs
                .contains(&(index, ct.syntax().text_range().start()))
        })
    }

    pub(crate) fn ecj_type_var_path(
        &self,
        segments: &[String],
        ranges: &[TextRange],
        node: &SyntaxNode,
    ) -> EcjTypeVarPath {
        self.ecj_type_var_path_inner(segments, ranges, node, false)
    }

    pub(crate) fn ecj_type_var_path_permits(
        &self,
        segments: &[String],
        ranges: &[TextRange],
        node: &SyntaxNode,
    ) -> EcjTypeVarPath {
        self.ecj_type_var_path_inner(segments, ranges, node, true)
    }

    fn ecj_type_var_path_inner(
        &self,
        segments: &[String],
        ranges: &[TextRange],
        node: &SyntaxNode,
        permits: bool,
    ) -> EcjTypeVarPath {
        if !self.sources.options.ecj.active
            || segments.len() < 2
            || segments.len() != ranges.len()
            || (!permits && node.ancestors().any(|a| a.kind() == PERMITS_CLAUSE))
        {
            return EcjTypeVarPath::Not;
        }
        let mut syntactic_unset = false;
        let var = match self.lookup_type_in_scope(&segments[0], node) {
            Lookup::TypeVar(var, static_error) => {
                if static_error {
                    return EcjTypeVarPath::Not;
                }
                Some(var)
            }
            _ => {
                let on_method_param = node
                    .ancestors()
                    .find_map(ast::TypeParameter::cast)
                    .is_some_and(|tp| {
                        !tp.bounds()
                            .iter()
                            .any(|b| b.syntax().text_range().contains_range(node.text_range()))
                            && tp.syntax().parent().and_then(|ps| ps.parent()).is_some_and(
                                |owner| {
                                    matches!(
                                        owner.kind(),
                                        METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL
                                    )
                                },
                            )
                    });
                if !on_method_param {
                    return EcjTypeVarPath::Not;
                }
                let Some((_, bounds)) = self.ecj_type_param_decl(&segments[0], node) else {
                    return EcjTypeVarPath::Not;
                };
                syntactic_unset = bounds.is_empty() || matches!(bounds[0], ast::Type::ArrayType(_));
                None
            }
        };
        if syntactic_unset
            || var.is_some_and(|var| self.ecj_type_var_first_bound_unset(var, &segments[0], node))
        {
            return EcjTypeVarPath::Unbounded(segments[0].clone());
        }
        let Some(mut current) = self.ecj_type_var_bound_types(&segments[0], node, 0) else {
            return EcjTypeVarPath::Not;
        };
        let erasure = current.first().and_then(Type::class_id);
        let mut last = None;
        let mut receiver: Option<ClassId> = None;
        for (i, name) in segments.iter().enumerate().skip(1) {
            let found = self.ecj_member_candidates(&current, name);
            if found.is_empty() {
                if self.ecj_raw_member_exists(&current, name) {
                    return EcjTypeVarPath::NotVisible {
                        shown: segments[..=i].join("."),
                        end: ranges[i].end(),
                        class: None,
                    };
                }
                return EcjTypeVarPath::Missing {
                    shown: segments[..=i].join("."),
                    end: ranges[i].end(),
                };
            }
            let typevar_receiver = receiver.is_none();
            let candidate = found.first().map(|(member, _)| *member);
            let visible: Vec<(ClassId, Type)> = found
                .into_iter()
                .filter(|(member, outer)| {
                    self.ecj_member_visible(*member, typevar_receiver, receiver, outer)
                })
                .collect();
            if visible.len() > 1 {
                return EcjTypeVarPath::Ambiguous {
                    shown: segments[..=i].join("."),
                    end: ranges[i].end(),
                };
            }
            if visible.is_empty() {
                return EcjTypeVarPath::NotVisible {
                    shown: segments[..=i].join("."),
                    end: ranges[i].end(),
                    class: candidate,
                };
            }
            let (next, outer) = visible.into_iter().next().unwrap();
            let direct = erasure.is_some() && self.sources.outer_class(self.model, next) == erasure;
            last = Some((next, outer.clone(), direct));
            receiver = Some(next);
            current = vec![self.ecj_member_type(next, outer)];
        }
        let ty = current.into_iter().next().unwrap();
        let shown = match last {
            Some((next, outer, direct)) => {
                self.ecj_annotation_member_name(next, &outer, direct, segments)
            }
            None => String::new(),
        };
        EcjTypeVarPath::Resolved(ty, shown)
    }

    pub(crate) fn ecj_permits_lookup(
        &self,
        name: &str,
        decl: &SyntaxNode,
        declaring: ClassId,
    ) -> Lookup {
        match self.lookup_type_in_scope(name, decl) {
            Lookup::TypeVar(var, _) if var.class == declaring => self.global_type(name),
            other => other,
        }
    }

    pub(crate) fn ecj_declaration_type_var(&self, name: &str, node: &SyntaxNode) -> bool {
        let sym = Symbol::intern(name);
        let mut first_class_level = true;
        let mut prev = node.clone();
        for anc in node.ancestors().skip(1) {
            match anc.kind() {
                BLOCK | SWITCH_GROUP | SWITCH_RULE => {
                    let before = prev.text_range();
                    let mut offset = anc.text_range().start();
                    for child in anc.green().children() {
                        let Some(green) = child.as_node() else {
                            offset += child.as_token().map_or(0.into(), |t| t.text_len());
                            continue;
                        };
                        let range = TextRange::at(offset, green.text_len());
                        offset = range.end();
                        let kind = merapi_syntax::SyntaxKind::from_raw(green.kind().0);
                        if class_decl_kind(kind)
                            && let Some(stmt) = anc
                                .children()
                                .find(|c| c.text_range() == range && c.kind() == kind)
                            && decl_name_of(&stmt).is_some_and(|t| ast::token_name(&t) == name)
                        {
                            return false;
                        }
                        if range.contains_range(before) {
                            break;
                        }
                    }
                }
                METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL => {
                    if type_param_named(&anc, name) {
                        return true;
                    }
                }
                _ if is_class_level(&anc) => {
                    let Some(idx) = self.sources.class_at(self.file_index, &anc) else {
                        prev = anc;
                        continue;
                    };
                    let has_var = self.sources.class_vars(idx).iter().any(|(n, _)| *n == sym);
                    if has_var {
                        return true;
                    }
                    if !first_class_level && self.sources.member_classes_named(idx, sym).is_some() {
                        return false;
                    }
                    first_class_level = false;
                }
                _ => {}
            }
            prev = anc;
        }
        false
    }

    fn ecj_annotation_member_name(
        &self,
        member: ClassId,
        owner: &Type,
        direct: bool,
        segments: &[String],
    ) -> String {
        if !direct {
            return self.ecj_short_class_name(member);
        }
        if self.param_count(member) > 0 {
            return segments.join(".");
        }
        if self.sources.has_outer_instance(self.model, member) {
            let types = Types::new(self.model, &self.sources.syms);
            format!("{}.{}", types.display(owner), types.simple_name(member))
        } else {
            self.ecj_short_class_name(member)
        }
    }

    fn ecj_member_candidates(&self, current: &[Type], name: &str) -> Vec<(ClassId, Type)> {
        let mut out = Vec::new();
        for outer in current {
            let Some(owner) = outer.class_id() else {
                continue;
            };
            let found = match self.checked_member_type(owner, name) {
                MemberType::NotFound => [None, None],
                MemberType::Found(c) => [Some(c), None],
                MemberType::Ambiguous(a, b) => [Some(a), Some(b)],
            };
            for next in found.into_iter().flatten() {
                if !out.iter().any(|(class, _)| *class == next) {
                    out.push((next, outer.clone()));
                }
            }
        }
        out
    }

    fn ecj_direct_member(&self, owner: ClassId, name: &str) -> Option<ClassId> {
        let sym = Symbol::intern(name);
        match self.sources.class_index(owner) {
            Some(i) => self.sources.member_classes_named(i, sym),
            None => {
                let info = self.model.complete(owner).ok()?;
                info.member_classes
                    .iter()
                    .zip(info.member_names.iter())
                    .find(|(_, n)| **n == Some(sym))
                    .map(|(c, _)| *c)
            }
        }
    }

    fn ecj_interface_ids(&self, owner: ClassId) -> Vec<ClassId> {
        match self.sources.class_index(owner) {
            Some(i) => {
                if self.sources.entering(i) {
                    return Vec::new();
                }
                self.sources
                    .supers(self.model, i)
                    .interfaces
                    .iter()
                    .filter_map(Type::class_id)
                    .collect()
            }
            None => match self.model.complete(owner) {
                Ok(info) => info.interfaces.iter().filter_map(Type::class_id).collect(),
                Err(_) => Vec::new(),
            },
        }
    }

    fn ecj_raw_member_exists(&self, current: &[Type], name: &str) -> bool {
        for outer in current {
            let Some(owner) = outer.class_id() else {
                continue;
            };
            let mut visited: Vec<ClassId> = Vec::new();
            let mut queue = vec![owner];
            while let Some(cur) = queue.pop() {
                if visited.contains(&cur) || visited.len() > 64 {
                    continue;
                }
                visited.push(cur);
                if self.ecj_direct_member(cur, name).is_some() {
                    return true;
                }
                if let Some(sup) = self.sources.superclass_of(self.model, cur) {
                    queue.push(sup);
                }
                queue.extend(self.ecj_interface_ids(cur));
            }
        }
        false
    }

    fn ecj_member_modifiers(&self, member: ClassId) -> (bool, bool, bool, bool) {
        let outer = self.sources.outer_class(self.model, member);
        let in_interface = outer.is_some_and(|o| match self.sources.class_index(o) {
            Some(i) => self.sources.classes()[i].is_interface,
            None => self
                .model
                .complete(o)
                .is_ok_and(|info| info.flags.contains(Flags::INTERFACE)),
        });
        match self.sources.class_index(member) {
            Some(i) => {
                let mods = self.sources.decl(i).as_ref().and_then(decl_modifiers);
                let has = |kw| mods.as_ref().is_some_and(|m| m.has(kw));
                let public =
                    has(PUBLIC_KW) || (in_interface && !has(PRIVATE_KW) && !has(PROTECTED_KW));
                (public, has(PRIVATE_KW), has(PROTECTED_KW), in_interface)
            }
            None => match self.model.complete(member) {
                Ok(info) => {
                    let f = info.flags;
                    (
                        f.contains(Flags::PUBLIC) || in_interface && !f.contains(Flags::PRIVATE),
                        f.contains(Flags::PRIVATE),
                        f.contains(Flags::PROTECTED),
                        in_interface,
                    )
                }
                Err(_) => (true, false, false, in_interface),
            },
        }
    }

    fn ecj_outermost(&self, class: ClassId) -> ClassId {
        let mut current = class;
        for _ in 0..64 {
            match self.sources.outer_class(self.model, current) {
                Some(o) => current = o,
                None => break,
            }
        }
        current
    }

    fn ecj_member_visible(
        &self,
        member: ClassId,
        typevar_receiver: bool,
        receiver: Option<ClassId>,
        outer: &Type,
    ) -> bool {
        let (public, private, protected, in_interface) = self.ecj_member_modifiers(member);
        if public || in_interface {
            return true;
        }
        let Some(invocation) = self.class else {
            return true;
        };
        let declaring = self.sources.outer_class(self.model, member);
        if private {
            if typevar_receiver {
                return false;
            }
            let recv = receiver.unwrap_or(member);
            if recv != member && Some(recv) != declaring {
                return false;
            }
            return self.ecj_outermost(invocation) == self.ecj_outermost(member);
        }
        if protected {
            if invocation == member {
                return true;
            }
            if self.model.class_package(invocation) == self.model.class_package(member) {
                return true;
            }
            let Some(decl) = declaring else {
                return false;
            };
            if decl == invocation {
                return true;
            }
            let mut cur = Some(invocation);
            for _ in 0..64 {
                let Some(c) = cur else {
                    break;
                };
                if c == decl
                    || self
                        .sources
                        .source_as_super(self.model, &Type::class(c), decl)
                        .is_some()
                {
                    return true;
                }
                cur = self.sources.outer_class(self.model, c);
            }
            return false;
        }
        if self.model.class_package(invocation) != self.model.class_package(member) {
            return false;
        }
        let target = declaring.unwrap_or(member);
        let mut cur = receiver.or_else(|| outer.class_id());
        for _ in 0..64 {
            let Some(c) = cur else {
                break;
            };
            if c == target {
                return true;
            }
            if self.model.class_package(c) != self.model.class_package(member) {
                return false;
            }
            cur = self.sources.superclass_of(self.model, c);
        }
        false
    }

    pub(crate) fn ecj_short_class_name(&self, class: ClassId) -> String {
        let types = Types::new(self.model, &self.sources.syms);
        let mut names = vec![types.simple_name(class)];
        let mut current = class;
        while match self.sources.class_index(current) {
            Some(i) => self.sources.classes()[i].kind == NestKind::Member,
            None => self
                .model
                .complete(current)
                .is_ok_and(|info| matches!(info.nesting, Nesting::Member { .. })),
        } && let Some(outer) = self.sources.outer_class(self.model, current)
        {
            names.push(types.simple_name(outer));
            current = outer;
        }
        names.reverse();
        names.join(".")
    }

    fn ecj_type_var_first_bound_unset(
        &self,
        var: TypeVarId,
        name: &str,
        node: &SyntaxNode,
    ) -> bool {
        let in_header = node
            .ancestors()
            .any(|a| matches!(a.kind(), EXTENDS_CLAUSE | IMPLEMENTS_CLAUSE));
        if in_header && self.header && Some(var.class) == self.class {
            return true;
        }
        if let Some(use_param) = node.ancestors().find_map(ast::TypeParameter::cast)
            && let Some(use_params) = use_param
                .syntax()
                .parent()
                .and_then(ast::TypeParameters::cast)
            && let Some((var_param, _)) = self.ecj_type_param_decl(name, node)
            && var_param
                .syntax()
                .parent()
                .is_some_and(|parent| parent == use_params.syntax().clone())
        {
            let params: Vec<ast::TypeParameter> = use_params.params().collect();
            let use_index = params.iter().position(|p| p.syntax() == use_param.syntax());
            let var_index = params.iter().position(|p| p.syntax() == var_param.syntax());
            if matches!((use_index, var_index), (Some(u), Some(v)) if v >= u) {
                return true;
            }
        }
        match self.ecj_type_param_decl(name, node) {
            Some((_param, bounds)) if !bounds.is_empty() => {
                matches!(bounds[0], ast::Type::ArrayType(_))
                    || bounds
                        .iter()
                        .any(|b| b.syntax().text_range().contains_range(node.text_range()))
            }
            _ => true,
        }
    }

    fn ecj_type_param_decl(
        &self,
        name: &str,
        node: &SyntaxNode,
    ) -> Option<(ast::TypeParameter, Vec<ast::Type>)> {
        for anc in node.ancestors() {
            let tps = match anc.kind() {
                CLASS_DECL
                | INTERFACE_DECL
                | ENUM_DECL
                | RECORD_DECL
                | ANNOTATION_TYPE_DECL
                | METHOD_DECL
                | CONSTRUCTOR_DECL
                | COMPACT_CONSTRUCTOR_DECL => anc.children().find_map(ast::TypeParameters::cast),
                _ => None,
            };
            let Some(tps) = tps else {
                continue;
            };
            for p in tps.params() {
                if p.name().is_some_and(|t| ast::token_name(&t) == name) {
                    let bounds = p.bounds();
                    return Some((p, bounds));
                }
            }
        }
        None
    }

    fn type_var_name(&self, var: TypeVarId) -> Option<String> {
        if let Some((name, _, _)) = self.vars.iter().rev().find(|(_, id, _)| *id == var) {
            return Some(name.as_str().to_string());
        }
        let index = self.sources.class_index(var.class)?;
        self.sources
            .class_vars(index)
            .iter()
            .find(|(_, id)| *id == var)
            .map(|(name, _)| name.as_str().to_string())
    }

    fn type_var_bound_unattributed(
        &self,
        var: TypeVarId,
        name: &str,
        node: &SyntaxNode,
    ) -> Option<bool> {
        if self.header
            && Some(var.class) == self.class
            && node.ancestors().any(|a| {
                matches!(
                    a.kind(),
                    EXTENDS_CLAUSE | IMPLEMENTS_CLAUSE | PERMITS_CLAUSE
                )
            })
        {
            return Some(false);
        }
        let use_param = node.ancestors().find_map(ast::TypeParameter::cast)?;
        if !use_param
            .bounds()
            .iter()
            .any(|b| b.syntax().text_range().contains_range(node.text_range()))
        {
            return None;
        }
        let use_params = use_param
            .syntax()
            .parent()
            .and_then(ast::TypeParameters::cast)?;
        let (var_param, _) = self.ecj_type_param_decl(name, node)?;
        if var_param.syntax().parent() != Some(use_params.syntax().clone()) {
            return None;
        }
        let params: Vec<ast::TypeParameter> = use_params.params().collect();
        let use_index = params.iter().position(|p| p.syntax() == use_param.syntax());
        let var_index = params.iter().position(|p| p.syntax() == var_param.syntax());
        match (use_index, var_index) {
            (Some(u), Some(v)) if v >= u => Some(v == u),
            _ => None,
        }
    }

    fn type_var_expanded_bounds(
        &self,
        var: TypeVarId,
        name: &str,
        node: &SyntaxNode,
        seen: &mut Vec<TypeVarId>,
        depth: u32,
    ) -> Vec<Type> {
        if depth > 16 || seen.contains(&var) {
            return Vec::new();
        }
        seen.push(var);
        if let Some(info) = self.model.type_var_info(var) {
            let bounds: Vec<Type> = info.bounds().cloned().collect();
            let mut out = Vec::new();
            for bound in bounds {
                match bound {
                    Type::TypeVar(next) => {
                        let next_name = self.type_var_name(next).unwrap_or_default();
                        out.extend(self.type_var_expanded_bounds(
                            next,
                            &next_name,
                            node,
                            seen,
                            depth + 1,
                        ));
                    }
                    other => out.push(other),
                }
            }
            return out;
        }
        self.ecj_type_var_bound_types(name, node, 0)
            .unwrap_or_default()
    }

    fn ecj_type_var_bound_types(
        &self,
        name: &str,
        node: &SyntaxNode,
        depth: u32,
    ) -> Option<Vec<Type>> {
        if depth > 16 {
            return None;
        }
        let (_param, bounds) = self.ecj_type_param_decl(name, node)?;
        if bounds.is_empty()
            || bounds
                .iter()
                .any(|b| b.syntax().text_range().contains_range(node.text_range()))
        {
            return Some(vec![self.sources.syms.object_type()]);
        }
        let mut out: Vec<Type> = Vec::new();
        for bound in &bounds {
            if matches!(bound, ast::Type::ArrayType(_)) {
                continue;
            }
            for ty in self.ecj_bound_ast_types(bound, depth + 1)? {
                if !out.contains(&ty) {
                    out.push(ty);
                }
            }
        }
        Some(out)
    }

    fn ecj_bound_ast_types(&self, ty: &ast::Type, depth: u32) -> Option<Vec<Type>> {
        if depth > 16 {
            return None;
        }
        let ast::Type::ClassType(ct) = ty else {
            return None;
        };
        let mut parts = Vec::new();
        let mut current = Some(ct.clone());
        while let Some(part) = current {
            current = part.qualifier();
            parts.push(part);
        }
        parts.reverse();
        let root = &parts[0];
        let tok = root.name()?;
        let name = ast::token_name(&tok).to_string();
        match self.lookup_type_in_scope(&name, root.syntax()) {
            Lookup::TypeVar(_, true) => None,
            Lookup::TypeVar(_, false) => {
                let mut current = self.ecj_type_var_bound_types(&name, root.syntax(), depth + 1)?;
                for part in &parts[1..] {
                    let name = part.name().map(|t| ast::token_name(&t).to_string())?;
                    let found = self.ecj_member_candidates(&current, &name);
                    if found.is_empty() {
                        return None;
                    }
                    current = found
                        .into_iter()
                        .map(|(class, outer)| {
                            self.ecj_bound_member_type(class, part.type_arguments(), outer)
                        })
                        .collect::<Option<Vec<Type>>>()?;
                }
                Some(current)
            }
            _ => self.ecj_bound_class_type(ct).map(|ty| vec![ty]),
        }
    }

    fn ecj_bound_class_type(&self, ct: &ast::ClassType) -> Option<Type> {
        let mut parts = Vec::new();
        let mut current = Some(ct.clone());
        while let Some(part) = current {
            current = part.qualifier();
            parts.push(part);
        }
        parts.reverse();
        let root = &parts[0];
        let tok = root.name()?;
        let name = ast::token_name(&tok).to_string();
        match self.lookup_type_in_scope(&name, root.syntax()) {
            Lookup::Found(class) => {
                let mut current = self.ecj_bound_parameterized(class, root.type_arguments())?;
                for part in &parts[1..] {
                    let owner = current.class_id()?;
                    let name = part.name().map(|t| ast::token_name(&t).to_string())?;
                    let next = self.member_type(owner, &name)?;
                    current = self.ecj_bound_member_type(next, part.type_arguments(), current)?;
                }
                Some(current)
            }
            Lookup::TypeVar(..) => None,
            _ => {
                let TypeOrPackage::Type(class) = self.type_or_package(ct, &mut Vec::new(), false)
                else {
                    return None;
                };
                self.ecj_bound_parameterized(class, ct.type_arguments())
            }
        }
    }

    fn ecj_bound_parameterized(
        &self,
        class: ClassId,
        args: Option<ast::TypeArguments>,
    ) -> Option<Type> {
        let args = match args {
            Some(args) => self.ecj_bound_type_args(&args)?,
            None => Vec::new(),
        };
        Some(if args.is_empty() {
            Type::class(class)
        } else {
            Type::parameterized(class, args, None)
        })
    }

    fn ecj_bound_member_type(
        &self,
        class: ClassId,
        args: Option<ast::TypeArguments>,
        outer: Type,
    ) -> Option<Type> {
        let args = match args {
            Some(args) => self.ecj_bound_type_args(&args)?,
            None => Vec::new(),
        };
        Some(if self.sources.has_outer_instance(self.model, class) {
            Type::parameterized(class, args, Some(outer))
        } else if args.is_empty() {
            Type::class(class)
        } else {
            Type::parameterized(class, args, None)
        })
    }

    fn ecj_bound_type_args(&self, args: &ast::TypeArguments) -> Option<Vec<Type>> {
        let mut out = Vec::new();
        for arg in args.args() {
            out.push(self.ecj_bound_type(&arg)?);
        }
        Some(out)
    }

    fn ecj_bound_type(&self, ty: &ast::Type) -> Option<Type> {
        match ty {
            ast::Type::PrimitiveType(p) => p.kind().and_then(primitive_of).map(Type::Primitive),
            ast::Type::ArrayType(a) => Some(Type::array(self.ecj_bound_type(&a.element()?)?)),
            ast::Type::WildcardType(w) => {
                let bound = match w.bound() {
                    Some(bound) => Some(self.ecj_bound_type(&bound)?),
                    None => None,
                };
                Some(Type::Wildcard(Arc::new(match (bound, w.bound_kind()) {
                    (Some(bound), Some(SUPER_KW)) => Wildcard::Super(bound),
                    (Some(bound), _) => Wildcard::Extends(bound),
                    (None, _) => Wildcard::Unbounded,
                })))
            }
            ast::Type::ClassType(ct) => {
                if ct.qualifier().is_none()
                    && let Some(tok) = ct.name()
                    && let Lookup::TypeVar(var, false) =
                        self.lookup_type_in_scope(&ast::token_name(&tok), ct.syntax())
                {
                    return Some(Type::TypeVar(var));
                }
                self.ecj_bound_class_type(ct)
            }
            _ => None,
        }
    }

    fn ecj_member_type(&self, class: ClassId, outer: Type) -> Type {
        if self.sources.has_outer_instance(self.model, class) && self.param_count(class) == 0 {
            Type::parameterized(class, Vec::new(), Some(outer))
        } else {
            Type::class(class)
        }
    }

    fn ecj_type_var_qualified_end(ct: &ast::ClassType) -> TextSize {
        let mut node = ct.syntax().clone();
        let mut end = node.text_range().end();
        while let Some(parent) = node.parent() {
            if parent.kind() == ARRAY_TYPE && parent.text_range().contains_range(node.text_range())
            {
                end = parent.text_range().end();
                node = parent;
            } else {
                break;
            }
        }
        end
    }

    fn qualified_type_name(ct: &ast::ClassType) -> String {
        let mut segments = Vec::new();
        let mut current = Some(ct.clone());
        while let Some(part) = current {
            segments.push(crate::cycles::class_type_name(&part).unwrap_or_default());
            current = part.qualifier();
        }
        segments.reverse();
        segments.join(".")
    }

    fn qualified_type_ranges(ct: &ast::ClassType) -> Vec<TextRange> {
        let mut ranges = Vec::new();
        let mut current = Some(ct.clone());
        while let Some(part) = current {
            let tok = part.name().or_else(|| {
                part.syntax()
                    .children()
                    .find_map(ast::NameExpr::cast)
                    .and_then(|n| n.name())
            });
            if let Some(tok) = tok {
                ranges.push(tok.text_range());
            }
            current = part.qualifier();
        }
        ranges.reverse();
        ranges
    }

    pub fn ecj_missing_type(&self, ct: &ast::ClassType) -> Option<(String, Span)> {
        let name = Self::qualified_type_name(ct);
        let segments: Vec<String> = name.split('.').map(str::to_string).collect();
        let ranges = Self::qualified_type_ranges(ct);
        self.ecj_missing_type_segments(&segments, &ranges, ct.syntax())
    }

    fn ecj_missing_type_segments(
        &self,
        segments: &[String],
        ranges: &[TextRange],
        node: &SyntaxNode,
    ) -> Option<(String, Span)> {
        let first = segments.first()?;
        if segments.len() != ranges.len() {
            return None;
        }
        let at = |i: usize| span(self.file_id(), ranges[0].start(), ranges[i].end());
        let current = match self.lookup_type(first, node) {
            Lookup::Found(c) => c,
            Lookup::TypeVar(..) | Lookup::Erroneous | Lookup::Ambiguous(..) => return None,
            Lookup::NotFound => return self.ecj_missing_package_type(segments, ranges),
        };
        let mut current = current;
        for (i, name) in segments.iter().enumerate().skip(1) {
            let Some(next) = self.member_type(current, name) else {
                return Some((segments[..=i].join("."), at(i)));
            };
            current = next;
        }
        None
    }

    fn ecj_missing_package_type(
        &self,
        segments: &[String],
        ranges: &[TextRange],
    ) -> Option<(String, Span)> {
        let file_data = &self.sources.files[self.file_index];
        let mut prefix = String::new();
        for (i, segment) in segments.iter().enumerate() {
            if i > 0 {
                prefix.push('.');
            }
            prefix.push_str(segment);
            let internal = prefix.replace('.', "/");
            if let Some(c) = self
                .sources
                .find(self.model, self.file_index, &internal)
                .or_else(|| self.sources.class_named(file_data.module, &internal))
            {
                let mut current = c;
                for (j, name) in segments.iter().enumerate().skip(i + 1) {
                    let Some(next) = self.member_type(current, name) else {
                        return Some((
                            segments[..=j].join("."),
                            span(self.file_id(), ranges[0].start(), ranges[j].end()),
                        ));
                    };
                    current = next;
                }
                return None;
            }
            let source_prefix = format!("{internal}/");
            let has_sources = self.sources.files.iter().any(|f| {
                f.module == file_data.module
                    && (f.package.as_str() == internal
                        || f.package.as_str().starts_with(&source_prefix))
            });
            if has_sources
                || self
                    .model
                    .package_prefix_exists(file_data.module, &internal)
            {
                continue;
            }
            return Some((
                prefix,
                span(self.file_id(), ranges[0].start(), ranges[i].end()),
            ));
        }
        let last = segments.len() - 1;
        Some((
            prefix,
            span(self.file_id(), ranges[0].start(), ranges[last].end()),
        ))
    }

    pub fn ecj_missing_annotation_type(
        &self,
        segments: &[String],
        ranges: &[TextRange],
        node: &SyntaxNode,
    ) -> Option<(String, Span)> {
        self.ecj_missing_type_segments(segments, ranges, node)
    }

    pub(crate) fn cant_resolve_unqualified(&self, name: String, at: Span) -> Diagnostic {
        if name == "var" && self.sources.options.ecj.active && self.sources.options.source >= 10 {
            return Diagnostic::error(messages::VAR_NOT_ALLOWED_HERE).at(at);
        }
        if self.header {
            let outer = self
                .class
                .and_then(|c| self.sources.class_index(c))
                .and_then(|i| self.sources.classes()[i].outer)
                .map(|o| {
                    self.sources
                        .location(self.model, self.sources.classes()[o].id)
                });
            return match outer {
                Some(location) => Diagnostic::error(messages::CANT_RESOLVE_TYPE)
                    .arg(name)
                    .arg(location)
                    .at(at),
                None => Diagnostic::error(messages::CANT_RESOLVE_TYPE_NO_LOCATION)
                    .arg(name)
                    .at(at),
            };
        }
        Diagnostic::error(messages::CANT_RESOLVE_TYPE)
            .arg(name)
            .arg(self.location())
            .at(at)
    }

    fn location(&self) -> String {
        match self.class {
            Some(c) => self.sources.site_location(self.model, c),
            None => String::new(),
        }
    }

    fn erroneous_applies(&self, class: ClassId) -> bool {
        match ANON_MODE.with(|m| m.get()) {
            ANON_BYPASS => return false,
            ANON_FORCE => return self.model.is_erroneous(class),
            _ => {}
        }
        if !self.model.is_erroneous(class) {
            return false;
        }
        let Some(trigger) = self.model.erroneous_trigger(class) else {
            return true;
        };
        let Some(current) = self.class.and_then(|c| self.sources.class_index(c)) else {
            return true;
        };
        if current < trigger {
            return false;
        }
        if current == trigger
            && let Some(&(file, pos)) = self.sources.anon_first_sites.lock().get(&class)
            && file == self.file_index
            && let Some((rfile, rpos)) = RESOLVE_POS.with(|p| p.get())
            && rfile == file
            && rpos < pos
        {
            return false;
        }
        true
    }

    fn single_imported(&self, name: &str) -> bool {
        let Some(scope) = self.sources.scope_if_resolved(self.file_index) else {
            return false;
        };
        scope.single.contains_key(&Symbol::intern(name))
    }

    fn erroneous_simple(&self, name: &str, class: ClassId) -> bool {
        self.erroneous_applies(class) && !self.single_imported(name)
    }

    fn same_package_class(&self, class: ClassId) -> bool {
        let file = &self.sources.files[self.file_index];
        self.model.class_package(class)
            == self
                .model
                .lookup_package(file.module, file.package.as_str())
    }

    fn resolve_super_type(&self, ty: &ast::Type, diagnostics: &mut Vec<Diagnostic>) -> Type {
        if self.sources.options.ecj.active {
            return self.resolve_type(ty, diagnostics);
        }
        SUPERTYPE_RAW_ARGS.with(|d| d.set(d.get() + 1));
        let t = self.resolve_type(ty, diagnostics);
        SUPERTYPE_RAW_ARGS.with(|d| d.set(d.get().saturating_sub(1)));
        t
    }

    fn resolve_supertype_header(
        &self,
        ty: &ast::Type,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Option<Type> {
        let ast::Type::ClassType(ct) = ty else {
            return None;
        };
        let range = ct.syntax().text_range();
        let key = (u32::from(range.start()), u32::from(range.end()));
        let prev = if ct.type_arguments().is_some() {
            SUPERTYPE_STRIP_ARGS.with(|s| s.replace(Some(key)))
        } else {
            SUPERTYPE_STRIP_ARGS.with(|s| s.get())
        };
        SUPERTYPE_BASE_PASS.with(|d| d.set(d.get() + 1));
        SUPERTYPE_RAW_ARGS.with(|d| d.set(d.get() + 1));
        let t = self.resolve_type(ty, diagnostics);
        SUPERTYPE_RAW_ARGS.with(|d| d.set(d.get().saturating_sub(1)));
        SUPERTYPE_BASE_PASS.with(|d| d.set(d.get().saturating_sub(1)));
        SUPERTYPE_STRIP_ARGS.with(|s| s.set(prev));
        Some(t)
    }

    pub fn resolve_type(&self, ty: &ast::Type, diagnostics: &mut Vec<Diagnostic>) -> Type {
        match ty {
            ast::Type::PrimitiveType(p) => match p.kind() {
                Some(k) => primitive_of(k).map_or(Type::Error, Type::Primitive),
                None => Type::Error,
            },
            ast::Type::VoidType(_) => Type::Void,
            ast::Type::ArrayType(a) => match a.element() {
                Some(e) => {
                    let inner = self.with_preserve(|| self.resolve_type(&e, diagnostics));
                    if matches!(inner, Type::Error) && !self.lenient_type_args_active() {
                        Type::Error
                    } else {
                        Type::array(inner)
                    }
                }
                None => Type::Error,
            },
            ast::Type::ClassType(c) => self.resolve_generic_class(c, diagnostics).0,
            ast::Type::WildcardType(w) => self.wildcard(w, diagnostics),
            other => {
                diagnostics.push(not_implemented(
                    self.file_id(),
                    other.syntax(),
                    "intersection and union types",
                ));
                Type::Error
            }
        }
    }

    pub fn find_type_var(&self, name: &str) -> Option<(TypeVarId, bool)> {
        self.vars
            .iter()
            .rev()
            .find(|(n, _, _)| n.as_str() == name)
            .map(|(_, v, c)| (*v, *c))
    }

    pub fn param_count(&self, class: ClassId) -> usize {
        match self.sources.class_index(class) {
            Some(i) => self.sources.class_vars(i).len(),
            None => self
                .model
                .complete(class)
                .map(|i| i.type_params.len())
                .unwrap_or(0),
        }
    }

    fn wildcard(&self, w: &ast::WildcardType, diagnostics: &mut Vec<Diagnostic>) -> Type {
        let Some(bound) = w.bound() else {
            return Type::Wildcard(std::sync::Arc::new(Wildcard::Unbounded));
        };
        let ty = self.with_preserve(|| self.resolve_type(&bound, diagnostics));
        if matches!(ty, Type::Error) && !self.lenient_type_args_active() {
            return Type::Error;
        }
        if !matches!(ty, Type::Error) && !ty.is_reference() {
            diagnostics.push(self.type_found_req(&ty, "reference", w.syntax()));
            return Type::Error;
        }
        Type::Wildcard(std::sync::Arc::new(match w.bound_kind() {
            Some(SUPER_KW) => Wildcard::Super(ty),
            _ => Wildcard::Extends(ty),
        }))
    }

    pub fn type_found_req(&self, found: &Type, required: &str, node: &SyntaxNode) -> Diagnostic {
        let types = Types::new(self.model, &self.sources.syms);
        let shown = match found {
            Type::TypeVar(v) if self.sources.syms.names => {
                let of_class = self.sources.class_index(v.class).is_some_and(|i| {
                    self.sources
                        .class_vars(i)
                        .iter()
                        .any(|(_, declared)| declared == v)
                });
                let attributed = match of_class {
                    true => !self.header,
                    false => self.model.is_completed(v.class),
                };
                let shown = match attributed {
                    true => types.display(found),
                    false => types.unattributed_type_var(*v),
                };
                format!("type parameter {shown}")
            }
            Type::TypeVar(v) => match self.vars.iter().find(|(_, id, _)| id == v) {
                Some((name, _, _)) => format!("type parameter {name}"),
                None => format!("type parameter {}", types.display(found)),
            },
            other if self.sources.options.ecj.active => types.display(other),
            other => self.display_in_scope(&types, other),
        };
        Diagnostic::error(messages::TYPE_FOUND_REQ)
            .arg(shown)
            .arg(required)
            .at(node_span(self.file_id(), crate::attr::start(node), node))
    }

    fn display_in_scope(&self, types: &Types<'_>, ty: &Type) -> String {
        match ty {
            Type::TypeVar(v) => self.type_var_name(*v).unwrap_or_else(|| types.display(ty)),
            Type::Array(e) => format!("{}[]", self.display_in_scope(types, e)),
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => "?".to_string(),
                Wildcard::Extends(b) => format!("? extends {}", self.display_in_scope(types, b)),
                Wildcard::Super(b) => format!("? super {}", self.display_in_scope(types, b)),
            },
            Type::Intersection(i) => i
                .components
                .iter()
                .map(|c| self.display_in_scope(types, c))
                .collect::<Vec<_>>()
                .join("&"),
            Type::Class(c) if !c.args.is_empty() || c.outer.is_some() => {
                let mut out = match &c.outer {
                    Some(o) => format!(
                        "{}.{}",
                        self.display_in_scope(types, o),
                        types.simple_name(c.class)
                    ),
                    None => types.display(&Type::class(c.class)),
                };
                if !c.args.is_empty() {
                    out.push('<');
                    for (i, a) in c.args.iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        out.push_str(&self.display_in_scope(types, a));
                    }
                    out.push('>');
                }
                out
            }
            other => types.display(other),
        }
    }

    fn preserve_active(&self) -> bool {
        FORCE_PRESERVE_UNRESOLVED.with(|d| d.get() > 0)
            || (!self.sources.options.ecj.active && PRESERVE_UNRESOLVED.with(|d| d.get() > 0))
    }

    fn with_preserve<R>(&self, f: impl FnOnce() -> R) -> R {
        PRESERVE_UNRESOLVED.with(|d| d.set(d.get() + 1));
        let r = f();
        PRESERVE_UNRESOLVED.with(|d| d.set(d.get().saturating_sub(1)));
        r
    }

    fn with_force_preserve<R>(&self, f: impl FnOnce() -> R) -> R {
        FORCE_PRESERVE_UNRESOLVED.with(|d| d.set(d.get() + 1));
        let r = f();
        FORCE_PRESERVE_UNRESOLVED.with(|d| d.set(d.get().saturating_sub(1)));
        r
    }

    pub fn ecj_missing_type_names(&self, ty: &ast::Type) -> (Box<[Symbol]>, bool) {
        if !self.sources.options.ecj.active {
            return (Box::new([]), false);
        }
        let problem = self.ecj_type_is_problem(ty);
        let preserved = self.with_force_preserve(|| self.resolve_type(ty, &mut Vec::new()));
        let mut out = Vec::new();
        if !problem {
            collect_missing_type_names(self.model, &preserved, &mut out);
        }
        (out.into_boxed_slice(), problem)
    }

    fn force_preserve_active(&self) -> bool {
        FORCE_PRESERVE_UNRESOLVED.with(|d| d.get() > 0)
    }

    fn ecj_type_is_problem(&self, ty: &ast::Type) -> bool {
        match ty {
            ast::Type::ClassType(ct) => self.ecj_class_is_problem(ct),
            ast::Type::ArrayType(a) => a.element().is_some_and(|e| self.ecj_type_is_problem(&e)),
            ast::Type::WildcardType(w) => w.bound().is_some_and(|b| self.ecj_type_is_problem(&b)),
            ast::Type::IntersectionType(i) => i.types().any(|t| self.ecj_type_is_problem(&t)),
            ast::Type::UnionType(u) => u.types().any(|t| self.ecj_type_is_problem(&t)),
            _ => false,
        }
    }

    fn ecj_class_is_problem(&self, ct: &ast::ClassType) -> bool {
        if let Some(q) = ct.qualifier()
            && (self.ecj_qualified_member_missing(ct, &q) || self.ecj_class_is_problem(&q))
        {
            return true;
        }
        if let Some(args) = ct.type_arguments()
            && !args.is_diamond()
            && args.args().any(|a| self.ecj_type_is_problem(&a))
        {
            return true;
        }
        false
    }

    fn ecj_qualified_member_missing(&self, ct: &ast::ClassType, q: &ast::ClassType) -> bool {
        let Some(name_tok) = ct.name().or_else(|| {
            ct.syntax()
                .children()
                .find_map(ast::NameExpr::cast)
                .and_then(|n| n.name())
        }) else {
            return false;
        };
        let name = ast::token_name(&name_tok).to_string();
        matches!(
            self.type_or_package(q, &mut Vec::new(), true),
            TypeOrPackage::Type(owner)
                if !self.is_unresolved_class(owner)
                    && !is_bad_class_file(self.model, owner)
                    && self.member_type(owner, &name).is_none()
        )
    }

    pub fn ecj_preserved_type(&self, ty: &ast::Type) -> Type {
        self.with_force_preserve(|| self.resolve_type(ty, &mut Vec::new()))
    }

    fn is_unresolved_class(&self, class: ClassId) -> bool {
        is_unresolved_class(self.model, class)
    }

    fn unresolved_class_id(&self, name: &str) -> Option<ClassId> {
        if !self.preserve_active() {
            return None;
        }
        let file = &self.sources.files[self.file_index];
        let internal = if file.package.as_str().is_empty() {
            name.to_string()
        } else {
            format!("{}/{}", file.package, name)
        };
        if self.model.source_requested(&internal) {
            return None;
        }
        let class = self.model.enter_class(file.module, &internal);
        self.is_unresolved_class(class).then(|| {
            self.sources.unresolved_names.lock().insert(class);
            class
        })
    }

    fn missing_throws_class(&self, name: &str) -> Option<ClassId> {
        let file = &self.sources.files[self.file_index];
        let internal = if !name.contains('.') && !file.package.as_str().is_empty() {
            format!("{}/{}", file.package, name)
        } else {
            name.replace('.', "/")
        };
        if self.model.source_requested(&internal) {
            return None;
        }
        let class = self.model.enter_class(file.module, &internal);
        self.is_unresolved_class(class).then(|| {
            self.sources.unresolved_names.lock().insert(class);
            class
        })
    }

    fn missing_throws_arg(&self, ty: &ast::Type) -> Option<Type> {
        match ty {
            ast::Type::ArrayType(a) => Some(Type::array(self.missing_throws_arg(&a.element()?)?)),
            ast::Type::WildcardType(w) => {
                let bound = w.bound()?;
                let inner = self.missing_throws_arg(&bound)?;
                Some(Type::Wildcard(Arc::new(match w.bound_kind() {
                    Some(SUPER_KW) => Wildcard::Super(inner),
                    _ => Wildcard::Extends(inner),
                })))
            }
            ast::Type::ClassType(ct) => {
                if ct.type_arguments().is_some() {
                    return None;
                }
                let mut root = ct.clone();
                while let Some(q) = root.qualifier() {
                    root = q;
                }
                if root.name().is_some_and(|tok| {
                    matches!(
                        self.lookup_type(&ast::token_name(&tok), root.syntax()),
                        Lookup::TypeVar(..)
                    )
                }) {
                    return None;
                }
                let name = Self::qualified_type_name(ct);
                if name.is_empty() {
                    return None;
                }
                let segments: Vec<String> = name.split('.').map(str::to_string).collect();
                for i in 1..segments.len() {
                    if self.resolve_dotted(&segments[..i], ct.syntax()).is_some() {
                        return None;
                    }
                }
                let class = self.missing_throws_class(&name)?;
                Some(Type::class(class))
            }
            _ => None,
        }
    }

    fn type_mentions_unresolved(&self, t: &Type) -> bool {
        mentions_unresolved_class(self.model, t)
    }

    fn lenient_type_args_active(&self) -> bool {
        self.sources.options.ecj.active && LENIENT_TYPE_ARGS.with(|d| d.get() > 0)
    }

    pub fn type_args_ecj_lenient(
        &self,
        args: &ast::TypeArguments,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Option<Vec<Type>> {
        with_lenient_type_args(|| {
            let mut out = Vec::new();
            let mut ok = true;
            for a in args.args() {
                let t = self.ecj_lenient_type(&a, diagnostics);
                if matches!(t, Type::Error) {
                    ok = false;
                }
                out.push(t);
            }
            ok.then_some(out)
        })
    }

    fn ecj_lenient_type(&self, ty: &ast::Type, diagnostics: &mut Vec<Diagnostic>) -> Type {
        match ty {
            ast::Type::ArrayType(a) => match a.element() {
                Some(e) => {
                    let inner = if matches!(e, ast::Type::PrimitiveType(_) | ast::Type::VoidType(_))
                    {
                        self.with_force_preserve(|| self.resolve_type(&e, diagnostics))
                    } else {
                        self.ecj_lenient_type(&e, diagnostics)
                    };
                    if matches!(inner, Type::Error) {
                        Type::Error
                    } else {
                        Type::array(inner)
                    }
                }
                None => Type::Error,
            },
            ast::Type::WildcardType(w) => {
                let Some(bound) = w.bound() else {
                    return Type::Wildcard(std::sync::Arc::new(Wildcard::Unbounded));
                };
                let t = self.ecj_lenient_type(&bound, diagnostics);
                if matches!(t, Type::Error) {
                    return Type::Error;
                }
                if !t.is_reference() {
                    diagnostics.push(self.type_found_req(&t, "reference", w.syntax()));
                    return Type::Error;
                }
                Type::Wildcard(std::sync::Arc::new(match w.bound_kind() {
                    Some(SUPER_KW) => Wildcard::Super(t),
                    _ => Wildcard::Extends(t),
                }))
            }
            ast::Type::ClassType(_) => {
                self.with_force_preserve(|| self.resolve_type(ty, diagnostics))
            }
            other => {
                let t = self.resolve_type(other, diagnostics);
                if !matches!(t, Type::Error) && !t.is_reference() {
                    diagnostics.push(self.type_found_req(&t, "reference", other.syntax()));
                    Type::Error
                } else {
                    t
                }
            }
        }
    }

    pub fn type_args(
        &self,
        args: &ast::TypeArguments,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Option<Vec<Type>> {
        let (out, ok) = self.type_args_inner(args, diagnostics);
        ok.then_some(out)
    }

    fn type_args_inner(
        &self,
        args: &ast::TypeArguments,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> (Vec<Type>, bool) {
        let mut out = Vec::new();
        let mut ok = true;
        for a in args.args() {
            if self.sources.options.ecj.active && ECJ_THROWS_ARGS.with(|d| d.get() > 0) {
                let _ = ECJ_INVISIBLE_CLASS.with(|slot| slot.take());
            }
            let diag_start = diagnostics.len();
            let t = match &a {
                ast::Type::WildcardType(w) => self.wildcard(w, diagnostics),
                other => {
                    let t = self.resolve_type(other, diagnostics);
                    if !matches!(t, Type::Error) && !t.is_reference() {
                        diagnostics.push(self.type_found_req(&t, "reference", other.syntax()));
                        Type::Error
                    } else {
                        t
                    }
                }
            };
            let t = if matches!(t, Type::Error)
                && self.sources.options.ecj.active
                && ECJ_THROWS_ARGS.with(|d| d.get() > 0)
            {
                if let Some(c) = ECJ_INVISIBLE_CLASS.with(|slot| slot.take()) {
                    recover_throws_arg(&a, c)
                } else if !diagnostics[diag_start..].is_empty()
                    && diagnostics[diag_start..].iter().all(|d| {
                        d.key == messages::CANT_RESOLVE_TYPE
                            || d.key == messages::CANT_RESOLVE_TYPE_NO_LOCATION
                    })
                {
                    self.missing_throws_arg(&a).unwrap_or(t)
                } else {
                    t
                }
            } else {
                t
            };
            if matches!(t, Type::Error) {
                ok = false;
            }
            out.push(t);
        }
        (out, ok)
    }

    pub fn resolve_generic_class(
        &self,
        ct: &ast::ClassType,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> (Type, bool) {
        let mut denied = false;
        self.resolve_generic_class_denied(ct, diagnostics, &mut denied)
    }

    fn resolve_generic_class_denied(
        &self,
        ct: &ast::ClassType,
        diagnostics: &mut Vec<Diagnostic>,
        denied: &mut bool,
    ) -> (Type, bool) {
        let _pos_guard =
            ResolvePosGuard::new(self.file_index, u32::from(ct.syntax().text_range().start()));
        let token = green_name_tok(ct.syntax());
        if !self.sources.options.ecj.active
            && self.sources.options.source >= 10
            && ct.qualifier().is_none()
            && let Some(tok) = token.as_ref().filter(|tok| tok.as_str() == "var")
            && matches!(self.lookup_type("var", ct.syntax()), Lookup::Found(_))
        {
            diagnostics.push(
                Diagnostic::error(messages::ILLEGAL_REF_TO_RESTRICTED_TYPE)
                    .arg("var")
                    .at(node_span(self.file_id(), tok.range.start(), ct.syntax())),
            );
            return (Type::Error, false);
        }
        let resolved = self.resolve_generic_class_inner(ct, token.as_ref(), diagnostics, denied);
        if !self.sources.options.ecj.active
            && let Some(class) = resolved.0.class_id()
            && is_unresolved_class(self.model, class)
            && member_owner(self.model, class).is_some()
        {
            let file = self.file_id();
            let at = match (ct.qualifier(), first_token(ct.syntax(), DOT)) {
                (Some(_), Some(dot)) => token_span(file, &dot),
                _ => {
                    let name = ct.name().or_else(|| {
                        ct.syntax()
                            .children()
                            .find_map(ast::NameExpr::cast)
                            .and_then(|n| n.name())
                    });
                    name.map_or_else(
                        || Span::new(file, without_arguments(ct.syntax())),
                        |name| token_span(file, &name),
                    )
                }
            };
            diagnostics.push(self.missing_member_class_file(class, at));
            return (Type::Error, false);
        }
        self.report_indirect_missing(ct, &resolved.0);
        let name = token.as_ref().map(|t| t.as_str());
        let restricted = match name {
            Some("yield") => self.sources.options.source >= 14 && !self.sources.options.ecj.active,
            Some("var") => self.sources.options.source >= 10,
            _ => false,
        };
        let warn = !restricted
            && !self.sources.options.ecj.active
            && resolved.0.class_id().is_some()
            && name == Some("yield");
        let unresolved = |c| self.sources.options.ecj.active && self.is_unresolved_class(c);
        if (restricted || warn)
            && resolved.0.class_id().is_some_and(|c| !unresolved(c))
            && let Some(tok) = token.as_ref()
        {
            let pos = match ct.qualifier() {
                Some(_) => first_token(ct.syntax(), DOT).map(|d| d.text_range().start()),
                None => None,
            }
            .unwrap_or_else(|| tok.range.start());
            if warn {
                diagnostics.push(
                    Diagnostic::warning(messages::ILLEGAL_REF_TO_RESTRICTED_TYPE_WARN)
                        .arg("yield")
                        .at(node_span(self.file_id(), pos, ct.syntax())),
                );
                return resolved;
            }
            diagnostics.push(
                Diagnostic::error(messages::ILLEGAL_REF_TO_RESTRICTED_TYPE)
                    .arg(tok.as_str().to_string())
                    .at(node_span(self.file_id(), pos, ct.syntax())),
            );
            return (Type::Error, false);
        }
        resolved
    }

    fn supertype_context(&self, ct: &ast::ClassType) -> Option<(SyntaxNode, Span)> {
        let mut top: Option<ast::ClassType> = None;
        for anc in ct.syntax().ancestors() {
            if matches!(
                anc.kind(),
                EXTENDS_CLAUSE | IMPLEMENTS_CLAUSE | PERMITS_CLAUSE
            ) {
                let top = top?;
                let span = self.supertype_name_span(&top);
                return Some((top.syntax().clone(), span));
            }
            if ast::ClassType::cast(anc.clone()).is_some() {
                top = ast::ClassType::cast(anc);
            } else if ast::TypeDecl::cast(anc).is_some() {
                break;
            }
        }
        None
    }

    fn class_type_span_start(ct: &ast::ClassType) -> TextSize {
        if let Some(q) = ct.qualifier() {
            return Self::class_type_span_start(&q);
        }
        ct.syntax()
            .children_with_tokens()
            .filter_map(|e| e.into_token())
            .find(|t| !t.kind().is_trivia())
            .map_or_else(
                || ct.syntax().text_range().start(),
                |t| t.text_range().start(),
            )
    }

    fn class_type_name_end(ct: &ast::ClassType) -> TextSize {
        if let Some(tok) = ct.name() {
            return tok.text_range().end();
        }
        if let Some(node) = ct.syntax().children().find_map(ast::NameExpr::cast)
            && let Some(tok) = node.name()
        {
            return tok.text_range().end();
        }
        let args = ct
            .syntax()
            .children()
            .find(|c| c.kind() == TYPE_ARGUMENTS)
            .map(|a| a.text_range().start());
        ct.syntax()
            .children_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| !t.kind().is_trivia())
            .filter(|t| args.is_none_or(|s| t.text_range().end() <= s))
            .last()
            .map_or_else(|| ct.syntax().text_range().end(), |t| t.text_range().end())
    }

    fn supertype_name_span(&self, top: &ast::ClassType) -> Span {
        let start = Self::class_type_span_start(top);
        let end = Self::class_type_name_end(top).max(start);
        Span::new(self.file_id(), TextRange::new(start, end))
    }

    fn report_indirect_missing(&self, ct: &ast::ClassType, ty: &Type) {
        if !self.sources.options.ecj.active || crate::find::active() {
            return;
        }
        let Some(class) = ty.class_id() else {
            return;
        };
        if !is_binary_class(self.model, class) {
            return;
        }
        let context = self.supertype_context(ct);
        let is_top = context
            .as_ref()
            .is_some_and(|(top, _)| *top == *ct.syntax());
        if ct.type_arguments().is_none() && !is_top {
            return;
        }
        let span = Span::new(
            self.file_id(),
            TextRange::new(TextSize::from(0), TextSize::from(0)),
        );
        let mut missing = Vec::new();
        if ct.type_arguments().is_some() || is_top {
            collect_bound_missing(self.model, class, &mut missing);
        }
        if missing.is_empty() {
            return;
        }
        let types = Types::new(self.model, &self.sources.syms);
        for missing in missing {
            let diagnostic = Diagnostic::error(messages::INDIRECTLY_REFERENCED_MISSING_TYPE)
                .arg(types.raw_class_name(missing))
                .arg(types.raw_class_name(class))
                .at(span);
            self.sources.ecj_indirect_report(missing, diagnostic);
        }
    }

    fn ecj_diamond_exempt(ct: &ast::ClassType) -> bool {
        if ct.syntax().parent().is_some_and(|p| p.kind() == CLASS_TYPE) {
            return false;
        }
        ct.syntax()
            .ancestors()
            .skip(1)
            .find(|a| a.kind() != CLASS_TYPE)
            .is_some_and(|a| a.kind() == NEW_EXPR)
    }

    fn ecj_arg_name(&self, ty: &Type) -> String {
        match ty {
            Type::Class(c) => {
                let mut out = match &c.outer {
                    Some(o) => format!(
                        "{}.{}",
                        self.ecj_arg_name(o),
                        Types::new(self.model, &self.sources.syms).simple_name(c.class)
                    ),
                    None if self.sources.class_index(c.class).is_some() => {
                        self.ecj_short_class_name(c.class)
                    }
                    None => crate::unused::Short(self.model).raw_short(c.class),
                };
                if !c.args.is_empty() {
                    out.push('<');
                    out.push_str(
                        &c.args
                            .iter()
                            .map(|a| self.ecj_arg_name(a))
                            .collect::<Vec<_>>()
                            .join(","),
                    );
                    out.push('>');
                }
                out
            }
            Type::Array(e) => format!("{}[]", self.ecj_arg_name(e)),
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => "?".to_string(),
                Wildcard::Extends(b) => format!("? extends {}", self.ecj_arg_name(b)),
                Wildcard::Super(b) => format!("? super {}", self.ecj_arg_name(b)),
            },
            other => self.ecj_diamond_outer(other),
        }
    }

    fn ecj_diamond_outer(&self, ty: &Type) -> String {
        let types = Types::new(self.model, &self.sources.syms);
        match ty {
            Type::Class(c) => {
                let mut out = match &c.outer {
                    Some(o) => format!(
                        "{}.{}",
                        self.ecj_diamond_outer(o),
                        types.simple_name(c.class)
                    ),
                    None => types.simple_name(c.class),
                };
                if !c.args.is_empty() {
                    out.push('<');
                    out.push_str(
                        &c.args
                            .iter()
                            .map(|a| self.ecj_diamond_outer(a))
                            .collect::<Vec<_>>()
                            .join(","),
                    );
                    out.push('>');
                }
                out
            }
            Type::TypeVar(v) => self
                .vars
                .iter()
                .rev()
                .find(|(_, id, _)| id == v)
                .map(|(n, _, _)| n.as_str().to_string())
                .or_else(|| {
                    self.sources
                        .class_index(v.class)
                        .and_then(|i| self.sources.class_vars(i).get(v.index as usize))
                        .map(|(n, _)| n.as_str().to_string())
                })
                .or_else(|| {
                    self.model
                        .type_var_info(*v)
                        .map(|info| info.name.to_string())
                })
                .unwrap_or_else(|| "?".to_string()),
            Type::Array(e) => format!("{}[]", self.ecj_diamond_outer(e)),
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => "?".to_string(),
                Wildcard::Extends(b) => format!("? extends {}", self.ecj_diamond_outer(b)),
                Wildcard::Super(b) => format!("? super {}", self.ecj_diamond_outer(b)),
            },
            Type::Primitive(p) => p.keyword().to_string(),
            Type::Void => "void".to_string(),
            other => types.display(other),
        }
    }

    fn ecj_diamond_name(
        &self,
        ct: &ast::ClassType,
        class: ClassId,
        outer: &Option<Type>,
        vars: &[String],
    ) -> String {
        let types = Types::new(self.model, &self.sources.syms);
        let formals = self.param_count(class);
        if let Some(outer) = outer {
            let mut name = format!(
                "{}.{}",
                self.ecj_diamond_outer(outer),
                types.simple_name(class)
            );
            if ct.qualifier().is_none() && formals != 0 {
                name.push_str(&format!("<{}>", vars.join(",")));
            }
            name
        } else if self.sources.class_index(class).is_some() {
            let mut name = self.ecj_short_class_name(class);
            if formals != 0 {
                name.push_str(&format!("<{}>", vars.join(",")));
            }
            name
        } else {
            crate::unused::Short(self.model).short_class(class)
        }
    }

    fn ecj_diamond_diag(
        &self,
        ct: &ast::ClassType,
        class: ClassId,
        outer: &Option<Type>,
        shown_args: String,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        let formals = self.param_count(class);
        let vars: Vec<String> = if let Some(index) = self.sources.class_index(class) {
            self.sources
                .class_vars(index)
                .iter()
                .map(|(n, _)| n.as_str().to_string())
                .collect()
        } else {
            self.model
                .complete(class)
                .map(|info| {
                    info.type_params
                        .iter()
                        .filter_map(|v| self.model.type_var_info(*v))
                        .map(|info| info.name.to_string())
                        .collect()
                })
                .unwrap_or_default()
        };
        let name = self.ecj_diamond_name(ct, class, outer, &vars);
        let error = if formals == 0 {
            Diagnostic::error(messages::TYPE_DOESNT_TAKE_PARAMS)
                .arg(name)
                .arg(shown_args)
        } else {
            Diagnostic::error(messages::WRONG_NUMBER_TYPE_ARGS)
                .arg(formals.to_string())
                .arg(name)
                .arg(shown_args)
        };
        let start = if formals != 0 || ct.qualifier().is_none() {
            ct.syntax().text_range().start()
        } else {
            Self::class_type_span_start(ct)
        };
        let end = Self::class_type_name_end(ct).max(start);
        diagnostics.push(error.at(Span::new(self.file_id(), TextRange::new(start, end))));
    }

    fn ecj_error_missing_type_name(&self, names: &[String], ct: &ast::ClassType) -> String {
        let Some(first) = names.first() else {
            return String::new();
        };
        if let Lookup::Found(mut current) = self.lookup_type_in_scope(first, ct.syntax()) {
            for (idx, name) in names.iter().enumerate().skip(1) {
                match self.member_type(current, name) {
                    Some(c) => current = c,
                    None => return names[..=idx].join("."),
                }
            }
            return first.clone();
        }
        let module = self.sources.files[self.file_index].module;
        for i in 1..names.len() {
            let internal = names[..=i].join("/");
            if let Some(mut current) = self
                .sources
                .find(self.model, self.file_index, &internal)
                .or_else(|| self.sources.class_named(module, &internal))
            {
                for (idx, name) in names.iter().enumerate().skip(i + 1) {
                    match self.member_type(current, name) {
                        Some(c) => current = c,
                        None => return names[..=idx].join("."),
                    }
                }
                return names[..=i].join(".");
            }
        }
        let mut pkg_len = 0;
        for i in 1..=names.len() {
            let package = names[..i].join("/");
            if self.model.package_prefix_exists(module, &package) {
                pkg_len = i;
            } else {
                break;
            }
        }
        if pkg_len > 0 && names.len() > pkg_len {
            return names[..=pkg_len].join(".");
        }
        first.clone()
    }

    fn ecj_error_first_bound(&self, ty: &ast::Type, ct: &ast::ClassType) -> EcjFirstBound {
        if ct.qualifier().is_none()
            && let Some(tok) = ct.name()
            && let Some(args) = ct.type_arguments()
            && args.is_diamond()
        {
            let name = ast::token_name(&tok).to_string();
            let found = matches!(
                self.lookup_type_in_scope(&name, ct.syntax()),
                Lookup::Found(_) | Lookup::TypeVar(..)
            );
            if !found {
                return EcjFirstBound::Missing(format!("{name}<>"));
            }
            return EcjFirstBound::Omit;
        }
        match self.ecj_error_arg_type(ty) {
            Some(bound) => EcjFirstBound::Type(bound),
            None => EcjFirstBound::Omit,
        }
    }

    fn ecj_error_missing_type(&self, internal: &str) -> Type {
        let module = self.sources.files[self.file_index].module;
        Type::class(self.model.enter_class(module, internal))
    }

    fn ecj_error_arg_type(&self, ty: &ast::Type) -> Option<Type> {
        let resolved = self.resolve_type(ty, &mut Vec::new());
        if !matches!(resolved, Type::Error) {
            if matches!(resolved, Type::Primitive(_) | Type::Void) {
                return None;
            }
            return Some(resolved);
        }
        match ty {
            ast::Type::ArrayType(a) => {
                let elem = a.element()?;
                let inner = match elem {
                    ast::Type::PrimitiveType(_) | ast::Type::VoidType(_) => {
                        self.resolve_type(&elem, &mut Vec::new())
                    }
                    _ => self.ecj_error_arg_type(&elem)?,
                };
                Some(Type::array(inner))
            }
            ast::Type::WildcardType(w) => {
                let Some(bound) = w.bound() else {
                    return Some(Type::Wildcard(std::sync::Arc::new(Wildcard::Unbounded)));
                };
                let bound = self.ecj_error_arg_type(&bound)?;
                let wildcard = match w.bound_kind() {
                    Some(SUPER_KW) => Wildcard::Super(bound),
                    _ => Wildcard::Extends(bound),
                };
                Some(Type::Wildcard(std::sync::Arc::new(wildcard)))
            }
            ast::Type::ClassType(ct) => self.ecj_error_arg_class_type(ct),
            _ => None,
        }
    }

    fn ecj_error_arg_class_type(&self, ct: &ast::ClassType) -> Option<Type> {
        let mut chain = vec![ct.clone()];
        while let Some(q) = chain.last().and_then(|c| c.qualifier()) {
            chain.push(q);
        }
        chain.reverse();
        let mut names = Vec::with_capacity(chain.len());
        for seg in &chain {
            let tok = seg.name()?;
            names.push(ast::token_name(&tok).to_string());
        }
        let has_args = chain.iter().any(|seg| seg.type_arguments().is_some());
        let module = self.sources.files[self.file_index].module;
        if chain.len() == 1 {
            let seg = &chain[0];
            return match self.lookup_type_in_scope(&names[0], ct.syntax()) {
                Lookup::Found(class) => {
                    let args = self.ecj_error_segment_args(seg, class)?;
                    let outer = if self.sources.has_outer_instance(self.model, class) {
                        self.implicit_outer(class, ct.syntax(), true)
                    } else {
                        None
                    };
                    Some(Type::parameterized(class, args, outer))
                }
                Lookup::TypeVar(..) => None,
                _ => {
                    let imported = {
                        let scope = self.sources.scope(self.model, self.file_index);
                        scope.on_demand.iter().find_map(|pkg| {
                            let internal = format!("{}/{}", pkg.as_str(), names[0]);
                            self.sources.find(self.model, self.file_index, &internal)
                        })
                    };
                    if let Some(class) = imported {
                        let outer = if self.sources.has_outer_instance(self.model, class) {
                            self.implicit_outer(class, ct.syntax(), true)
                        } else {
                            None
                        };
                        let Some(args) = seg.type_arguments() else {
                            return Some(match outer {
                                Some(o) => Type::parameterized(class, Vec::new(), Some(o)),
                                None => Type::class(class),
                            });
                        };
                        if args.is_diamond() {
                            return None;
                        }
                        let mut out = Vec::new();
                        for arg in args.args() {
                            out.push(self.ecj_error_arg_type(&arg)?);
                        }
                        if out.len() != self.param_count(class) {
                            return None;
                        }
                        return Some(Type::parameterized(class, out, outer));
                    }
                    let class = self.ecj_error_missing_type(&names[0]).class_id()?;
                    let Some(args) = seg.type_arguments() else {
                        return Some(Type::class(class));
                    };
                    if args.is_diamond() {
                        return Some(Type::class(class));
                    }
                    let mut out = Vec::new();
                    for arg in args.args() {
                        out.push(self.ecj_error_arg_type(&arg)?);
                    }
                    if out.is_empty() {
                        Some(Type::class(class))
                    } else {
                        Some(Type::parameterized(class, out, None))
                    }
                }
            };
        }
        let first_is_type = matches!(
            self.lookup_type_in_scope(&names[0], ct.syntax()),
            Lookup::Found(_) | Lookup::TypeVar(..)
        );
        let mut pkg_len = 0usize;
        if !first_is_type {
            for i in 1..=names.len() {
                if self
                    .model
                    .package_prefix_exists(module, &names[..i].join("/"))
                {
                    pkg_len = i;
                } else {
                    break;
                }
            }
        }
        let class_start = if first_is_type {
            let Lookup::Found(class) = self.lookup_type_in_scope(&names[0], ct.syntax()) else {
                return None;
            };
            Some((0usize, class))
        } else if pkg_len > 0 && pkg_len < names.len() {
            (pkg_len + 1..=names.len()).find_map(|k| {
                let internal = names[..k].join("/");
                self.sources
                    .find(self.model, self.file_index, &internal)
                    .or_else(|| self.sources.class_named(module, &internal))
                    .map(|class| (k - 1, class))
            })
        } else {
            None
        };
        match class_start {
            Some((start, first)) => {
                if !has_args {
                    return None;
                }
                let segs: Vec<ast::ClassType> = chain[start..].to_vec();
                let mut classes = vec![first];
                for seg in segs.iter().skip(1) {
                    let tok = seg.name()?;
                    let seg_name = ast::token_name(&tok).to_string();
                    let class = self.member_type(*classes.last()?, &seg_name)?;
                    classes.push(class);
                }
                let seg_refs: Vec<&ast::ClassType> = segs.iter().collect();
                self.ecj_error_segment_type_opt(&seg_refs, &classes, true)
            }
            None => {
                if has_args || pkg_len == names.len() {
                    return None;
                }
                Some(self.ecj_error_missing_type(&names.join("/")))
            }
        }
    }

    fn ecj_error_segment_args(&self, seg: &ast::ClassType, class: ClassId) -> Option<Vec<Type>> {
        let args = seg.type_arguments()?;
        if args.is_diamond() {
            return None;
        }
        let nodes: Vec<ast::Type> = args.args().collect();
        if nodes.is_empty() || nodes.len() != self.param_count(class) {
            return None;
        }
        let mut out = Vec::with_capacity(nodes.len());
        for node in &nodes {
            out.push(self.ecj_error_arg_type(node)?);
        }
        Some(out)
    }

    fn ecj_error_segment_type_opt(
        &self,
        segs: &[&ast::ClassType],
        classes: &[ClassId],
        strict: bool,
    ) -> Option<Type> {
        let mut current = Type::Error;
        for (idx, seg) in segs.iter().enumerate() {
            let class = classes[idx];
            let outer = if idx > 0 && self.sources.has_outer_instance(self.model, class) {
                let adjusted = match self.sources.outer_class(self.model, class) {
                    Some(o) if Some(o) != current.class_id() => {
                        let types = Types::new(self.model, &self.sources.syms);
                        crate::generics::TypeOps::as_super(&types, &current, o)
                            .unwrap_or(current.clone())
                    }
                    _ => current.clone(),
                };
                Some(adjusted)
            } else {
                None
            };
            let args = match self.ecj_error_segment_args(seg, class) {
                Some(args) => args,
                None => {
                    if strict && seg.type_arguments().is_some() {
                        return None;
                    }
                    Vec::new()
                }
            };
            current = match (args.is_empty(), outer) {
                (true, None) => Type::class(class),
                (false, None) => Type::parameterized(class, args, None),
                (true, Some(o)) => Type::parameterized(class, Vec::new(), Some(o)),
                (false, Some(o)) => Type::parameterized(class, args, Some(o)),
            };
        }
        Some(current)
    }

    fn ecj_error_segment_type(&self, segs: &[&ast::ClassType], classes: &[ClassId]) -> Type {
        self.ecj_error_segment_type_opt(segs, classes, false)
            .unwrap_or(Type::Error)
    }

    fn ecj_error_display_base(&self, class: ClassId, outer: &Option<Type>) -> String {
        if let Some(outer) = outer {
            let types = Types::new(self.model, &self.sources.syms);
            format!(
                "{}.{}",
                self.ecj_diamond_outer(outer),
                types.simple_name(class)
            )
        } else if self.sources.class_index(class).is_some() {
            self.ecj_short_class_name(class)
        } else {
            crate::unused::Short(self.model).raw_short(class)
        }
    }

    fn ecj_error_shown(
        &self,
        ct: &ast::ClassType,
        class: ClassId,
        outer: &Option<Type>,
        vars: &[String],
        ty: &Type,
    ) -> String {
        if let Some(c) = ty.as_class().filter(|c| !c.args.is_empty()) {
            let base = self.ecj_error_display_base(class, outer);
            let short = crate::unused::Short(self.model);
            let args: Vec<String> = c.args.iter().map(|a| short.short_type(a)).collect();
            format!("{base}<{}>", args.join(","))
        } else {
            self.ecj_diamond_name(ct, class, outer, vars)
        }
    }

    fn ecj_error_class_type(&self, ct: &ast::ClassType) -> Option<(Type, String, bool)> {
        let name_tok = ct.name()?;
        let name = ast::token_name(&name_tok).to_string();
        if ct.qualifier().is_none() {
            return match self.lookup_type_in_scope(&name, ct.syntax()) {
                Lookup::TypeVar(var, _) => {
                    let shown = self.type_var_name(var).unwrap_or(name);
                    Some((Type::TypeVar(var), shown, false))
                }
                Lookup::Found(class) => {
                    let outer = if self.sources.has_outer_instance(self.model, class) {
                        self.implicit_outer(class, ct.syntax(), true)
                    } else {
                        None
                    };
                    let vars: Vec<String> = if let Some(index) = self.sources.class_index(class) {
                        self.sources
                            .class_vars(index)
                            .iter()
                            .map(|(n, _)| n.as_str().to_string())
                            .collect()
                    } else {
                        self.model
                            .complete(class)
                            .map(|info| {
                                info.type_params
                                    .iter()
                                    .filter_map(|v| self.model.type_var_info(*v))
                                    .map(|info| info.name.to_string())
                                    .collect()
                            })
                            .unwrap_or_default()
                    };
                    let args = self.ecj_error_segment_args(ct, class).unwrap_or_default();
                    let ty = if !args.is_empty() {
                        match &outer {
                            Some(o) if self.sources.has_outer_instance(self.model, class) => {
                                Type::parameterized(class, args, Some(o.clone()))
                            }
                            _ => Type::parameterized(class, args, None),
                        }
                    } else {
                        match &outer {
                            Some(o) if self.sources.has_outer_instance(self.model, class) => {
                                Type::parameterized(class, Vec::new(), Some(o.clone()))
                            }
                            _ => Type::class(class),
                        }
                    };
                    let shown = self.ecj_error_shown(ct, class, &outer, &vars, &ty);
                    Some((ty, shown, false))
                }
                _ => Some((Type::Error, name, true)),
            };
        }
        let mut chain = vec![ct.clone()];
        while let Some(q) = chain.last().and_then(|s| s.qualifier()) {
            chain.push(q);
        }
        let outer_first: Vec<ast::ClassType> = chain.into_iter().rev().collect();
        let mut names = Vec::with_capacity(outer_first.len());
        for seg in &outer_first {
            let tok = seg.name()?;
            names.push(ast::token_name(&tok).to_string());
        }
        let Some(full_class) = self.resolve_dotted(&names, ct.syntax()) else {
            let shown = self.ecj_error_missing_type_name(&names, ct);
            return Some((Type::Error, shown, true));
        };
        let pkg = self
            .model
            .package_name(self.model.class_package(full_class));
        let pkg_parts: Vec<&str> = pkg
            .as_str()
            .split(['.', '/'])
            .filter(|p| !p.is_empty())
            .collect();
        let pkg_len = if !pkg_parts.is_empty()
            && names.len() > pkg_parts.len()
            && names[..pkg_parts.len()]
                .iter()
                .zip(pkg_parts.iter())
                .all(|(a, b)| a == b)
        {
            pkg_parts.len()
        } else {
            0
        };
        let type_segs: Vec<&ast::ClassType> = outer_first.iter().skip(pkg_len).collect();
        if type_segs.is_empty() {
            let shown = self.ecj_error_missing_type_name(&names, ct);
            return Some((Type::Error, shown, true));
        }
        let first_class = self.resolve_dotted(&names[..=pkg_len], ct.syntax())?;
        let mut classes = Vec::with_capacity(type_segs.len());
        classes.push(first_class);
        for seg in type_segs.iter().skip(1) {
            let tok = seg.name()?;
            let seg_name = ast::token_name(&tok).to_string();
            let c = self.member_type(*classes.last()?, &seg_name)?;
            classes.push(c);
        }
        let leaf = *classes.last()?;
        let mut ty = self.ecj_error_segment_type(&type_segs, &classes);
        let mut outer = match &ty {
            Type::Class(c) => c.outer.clone(),
            _ => None,
        };
        if self.sources.has_outer_instance(self.model, leaf)
            && type_segs.len() == 1
            && ct.qualifier().is_none()
        {
            outer = self.implicit_outer(leaf, ct.syntax(), true);
            if outer.is_some() {
                ty = Type::parameterized(leaf, Vec::new(), outer.clone());
            }
        }
        let vars: Vec<String> = if let Some(index) = self.sources.class_index(leaf) {
            self.sources
                .class_vars(index)
                .iter()
                .map(|(n, _)| n.as_str().to_string())
                .collect()
        } else {
            self.model
                .complete(leaf)
                .map(|info| {
                    info.type_params
                        .iter()
                        .filter_map(|v| self.model.type_var_info(*v))
                        .map(|info| info.name.to_string())
                        .collect()
                })
                .unwrap_or_default()
        };
        let shown = self.ecj_error_shown(ct, leaf, &outer, &vars, &ty);
        Some((ty, shown, false))
    }

    pub(crate) fn ecj_error_type(&self, ty: &ast::Type) -> Option<(Type, String, bool)> {
        match ty {
            ast::Type::ArrayType(a) => {
                let elem = a.element()?;
                let (inner, shown, missing) = self.ecj_error_type(&elem)?;
                Some((Type::array(inner), format!("{shown}[]"), missing))
            }
            ast::Type::ClassType(ct) => self.ecj_error_class_type(ct),
            _ => None,
        }
    }

    fn resolve_javac_error_args(
        &self,
        ct: &ast::ClassType,
        diagnostics: &mut Vec<Diagnostic>,
        strip_args: bool,
    ) {
        if self.sources.options.ecj.active || strip_args {
            return;
        }
        if let Some(args) = ct.type_arguments()
            && !args.is_diamond()
        {
            let _ = self.type_args(&args, diagnostics);
        }
    }

    fn missing_member_class_file(&self, class: ClassId, at: Span) -> Diagnostic {
        let mut d = missing_class_file(self.model, class, at);
        if let Some(outer) = member_owner(self.model, class) {
            let (simple, _) = class_file_names(self.model, class);
            d.fallback.push(
                Diagnostic::error(messages::CANT_RESOLVE_TYPE)
                    .arg(simple)
                    .arg(self.sources.location(self.model, outer))
                    .at(at),
            );
        }
        d
    }

    fn flat_qualified_class(&self, ct: &ast::ClassType) -> Option<ClassId> {
        if self.sources.options.ecj.active
            || ct.qualifier().is_none()
            || ct.type_arguments().is_some()
        {
            return None;
        }
        let full = Self::qualified_type_name(ct);
        let segments: Vec<&str> = full.split('.').filter(|s| !s.is_empty()).collect();
        if segments.len() < 2 {
            return None;
        }
        let module = self.sources.files[self.file_index].module;
        let mut pkg_len = 0;
        for i in 1..segments.len() {
            let prefix = segments[..i].join("/");
            if self
                .model
                .package_exists(self.model.lookup_package(module, &prefix))
            {
                pkg_len = i;
            } else {
                break;
            }
        }
        if pkg_len == 0 || pkg_len >= segments.len() {
            return None;
        }
        let pkg_internal = segments[..pkg_len].join("/");
        let mut all_available = true;
        for k in pkg_len + 1..segments.len() {
            let prefix = format!("{}/{}", pkg_internal, segments[pkg_len..k].join("$"));
            if self
                .sources
                .find(self.model, self.file_index, &prefix)
                .is_none()
            {
                let id = self.model.enter_class(module, &prefix);
                if k > pkg_len + 1 {
                    let parent_name =
                        format!("{}/{}", pkg_internal, segments[pkg_len..k - 1].join("$"));
                    if let Some(parent) =
                        self.sources.find(self.model, self.file_index, &parent_name)
                        && self
                            .model
                            .complete(parent)
                            .is_ok_and(|info| info.member_classes.contains(&id))
                    {
                        return None;
                    }
                }
                all_available = false;
                break;
            }
        }
        if all_available {
            return None;
        }
        let flat = format!("{}/{}", pkg_internal, segments[pkg_len..].join("$"));
        let class = self.sources.find(self.model, self.file_index, &flat)?;
        let mut current = class;
        for _ in 0..64 {
            let Ok(info) = self.model.complete(current) else {
                return None;
            };
            match info.nesting {
                Nesting::Member { outer } => {
                    if matches!(self.model.source(outer), ClassSource::Missing) {
                        return Some(class);
                    }
                    current = outer;
                }
                _ => break,
            }
        }
        None
    }

    fn resolve_generic_class_inner(
        &self,
        ct: &ast::ClassType,
        token: Option<&NameTok>,
        diagnostics: &mut Vec<Diagnostic>,
        denied: &mut bool,
    ) -> (Type, bool) {
        let qualifier = ct.qualifier();
        let type_args = ct.type_arguments();
        let strip_args = SUPERTYPE_STRIP_ARGS.with(|s| {
            s.get().is_some_and(|(start, end)| {
                let range = ct.syntax().text_range();
                start == u32::from(range.start()) && end == u32::from(range.end())
            })
        });
        if !self.sources.options.ecj.active
            && !strip_args
            && qualifier.is_some()
            && let Some(class) = self.flat_qualified_class(ct)
            && let Ok(info) = self.model.complete(class)
            && let Nesting::Member { outer } = info.nesting
        {
            let types = Types::new(self.model, &self.sources.syms);
            let shown = types.class_display(class);
            let location = types.class_symbol(outer);
            let file = self.file_id();
            let at = first_token(ct.syntax(), DOT)
                .map(|dot| token_span(file, &dot))
                .unwrap_or_else(|| Span::new(file, without_arguments(ct.syntax())));
            diagnostics.push(
                Diagnostic::error(messages::NOT_DEF_ACCESS_CLASS_INTF)
                    .arg(shown)
                    .arg(location)
                    .at(at),
            );
            return (Type::Error, false);
        }
        if self.sources.options.ecj.active
            && qualifier.clone().is_some()
            && !ct.syntax().ancestors().any(|a| a.kind() == PERMITS_CLAUSE)
        {
            let mut parameterized = false;
            let mut part = Some(ct.clone());
            while let Some(current) = part {
                if current.type_arguments().is_some() {
                    parameterized = true;
                }
                part = current.qualifier();
            }
            if !parameterized {
                let segments: Vec<String> = Self::qualified_type_name(ct)
                    .split('.')
                    .map(str::to_string)
                    .collect();
                let ranges = Self::qualified_type_ranges(ct);
                match self.ecj_type_var_path(&segments, &ranges, ct.syntax()) {
                    EcjTypeVarPath::Not => {}
                    EcjTypeVarPath::Unbounded(name) => {
                        diagnostics.push(
                            Diagnostic::error(messages::ILLEGAL_ACCESS_FROM_TYPE_VARIABLE)
                                .arg(name)
                                .at(span(
                                    self.file_id(),
                                    crate::attr::start(ct.syntax()),
                                    Self::ecj_type_var_qualified_end(ct),
                                )),
                        );
                        return (Type::Error, false);
                    }
                    EcjTypeVarPath::Missing { shown, end } => {
                        diagnostics.push(
                            Diagnostic::error(messages::CANT_RESOLVE_TYPE)
                                .arg(shown)
                                .at(span(self.file_id(), crate::attr::start(ct.syntax()), end)),
                        );
                        return (Type::Error, false);
                    }
                    EcjTypeVarPath::Ambiguous { shown, end } => {
                        diagnostics.push(
                            Diagnostic::error(messages::AMBIGUOUS_TYPE)
                                .arg(shown)
                                .at(span(self.file_id(), crate::attr::start(ct.syntax()), end)),
                        );
                        return (Type::Error, false);
                    }
                    EcjTypeVarPath::NotVisible { shown, end, class } => {
                        if let Some(class) = class {
                            ECJ_INVISIBLE_CLASS.with(|slot| slot.set(Some(class)));
                        }
                        diagnostics.push(
                            Diagnostic::error(messages::ECJ_TYPE_NOT_VISIBLE)
                                .arg(shown)
                                .at(span(self.file_id(), crate::attr::start(ct.syntax()), end)),
                        );
                        return (Type::Error, false);
                    }
                    EcjTypeVarPath::Resolved(ty, _) => return (ty, false),
                }
            }
        }
        let fallback_name;
        let name_tok = match token {
            Some(tok) => Some(tok),
            None => {
                fallback_name = green_name_expr_tok(ct.syntax());
                fallback_name.as_ref()
            }
        };
        let mut explicit_outer = None;
        let class = match qualifier.clone() {
            None => {
                let Some(tok) = name_tok else {
                    return (Type::Error, false);
                };
                let name = tok.as_str();
                match self.lookup_type(name, ct.syntax()) {
                    Lookup::TypeVar(var, static_error) => {
                        if static_error {
                            diagnostics.push(
                                Diagnostic::error(messages::NON_STATIC_TYPE_VAR)
                                    .arg(name)
                                    .at(Span::new(self.file_id(), tok.range)),
                            );
                            self.resolve_javac_error_args(ct, diagnostics, strip_args);
                            return (Type::Error, false);
                        }
                        if !strip_args && let Some(args) = type_args.clone() {
                            let shown_args = args
                                .syntax()
                                .children()
                                .map(|n| n.text().to_string().trim().replace(", ", ","))
                                .collect::<Vec<_>>()
                                .join(", ");
                            diagnostics.push(match self.sources.options.ecj.active {
                                true => Diagnostic::error(messages::TYPE_DOESNT_TAKE_PARAMS)
                                    .arg(name)
                                    .arg(shown_args)
                                    .at(Span::new(self.file_id(), tok.range)),
                                false => {
                                    self.type_found_req(&Type::TypeVar(var), "class", ct.syntax())
                                }
                            });
                            self.resolve_javac_error_args(ct, diagnostics, strip_args);
                            return (Type::Error, false);
                        }
                        return (Type::TypeVar(var), false);
                    }
                    Lookup::Found(c)
                        if STATIC_TYPE_ERROR.with(|e| e.get()) != Some(c)
                            && self.erroneous_simple(name, c) =>
                    {
                        if !self.same_package_class(c) {
                            diagnostics.push(self.cant_resolve_unqualified(
                                tok.as_str().to_string(),
                                Span::new(self.file_id(), tok.range),
                            ));
                        }
                        self.resolve_javac_error_args(ct, diagnostics, strip_args);
                        return (Type::Error, false);
                    }
                    Lookup::Found(_)
                        if self.sources.options.ecj.active
                            && self.ecj_flat_name(name).is_some() =>
                    {
                        diagnostics.push(self.ecj_flat_name_error(
                            tok.as_str().to_string(),
                            ct.syntax(),
                            Span::new(self.file_id(), tok.range),
                        ));
                        return (Type::Error, false);
                    }
                    Lookup::Found(c) if self.javac_flat_name_rejected(c, name) => {
                        diagnostics.push(self.cant_resolve_unqualified(
                            tok.as_str().to_string(),
                            Span::new(self.file_id(), tok.range),
                        ));
                        self.resolve_javac_error_args(ct, diagnostics, strip_args);
                        return (Type::Error, false);
                    }
                    Lookup::Found(c) if STATIC_TYPE_ERROR.with(|e| e.get()) != Some(c) => c,
                    Lookup::Erroneous => {
                        let at = Span::new(self.file_id(), tok.range);
                        diagnostics.extend(self.rejected_import(name, at));
                        self.resolve_javac_error_args(ct, diagnostics, strip_args);
                        return (Type::Error, false);
                    }
                    _ => match self.type_or_package(ct, diagnostics, false) {
                        TypeOrPackage::Type(c) => c,
                        _ => match self.unresolved_class_id(name) {
                            Some(c) => c,
                            None => {
                                if self.sources.options.ecj.active
                                    && !self.force_preserve_active()
                                    && let Some(args) = type_args.clone()
                                    && !args.is_diamond()
                                {
                                    let _ = self.type_args(&args, diagnostics);
                                }
                                self.resolve_javac_error_args(ct, diagnostics, strip_args);
                                return (Type::Error, false);
                            }
                        },
                    },
                }
            }
            Some(q)
                if q.type_arguments().is_some()
                    || self.inner_of_parameterized(&q)
                    || (q.qualifier().is_none()
                        && q.name().is_some_and(|t| {
                            matches!(
                                self.lookup_type(&ast::token_name(&t), q.syntax()),
                                Lookup::TypeVar(..)
                            )
                        })) =>
            {
                let mut qual_denied = false;
                let (qt, _) = self.with_preserve(|| {
                    self.resolve_generic_class_denied(&q, diagnostics, &mut qual_denied)
                });
                if qual_denied {
                    *denied = true;
                    self.resolve_javac_error_args(ct, diagnostics, strip_args);
                    return (Type::Error, false);
                }
                let Some(tok) = name_tok else {
                    self.resolve_javac_error_args(ct, diagnostics, strip_args);
                    return (Type::Error, false);
                };
                let name = tok.as_str();
                let via_type_var = matches!(qt, Type::TypeVar(_));
                let qual_name = q
                    .name()
                    .map(|t| ast::token_name(&t).to_string())
                    .or_else(|| match &qt {
                        Type::TypeVar(v) => self.type_var_name(*v),
                        _ => None,
                    })
                    .unwrap_or_default();
                if let Type::TypeVar(v) = &qt
                    && let Some(own) = self.type_var_bound_unattributed(*v, &qual_name, ct.syntax())
                {
                    let at = match first_token(ct.syntax(), DOT) {
                        Some(d) => span(
                            self.file_id(),
                            d.text_range().start(),
                            ct.syntax().text_range().end(),
                        ),
                        None => Span::new(self.file_id(), tok.range),
                    };
                    if own && !self.sources.options.ecj.active {
                        let none = if self.sources.syms.raw {
                            "compiler.misc.type.none"
                        } else {
                            "<none>"
                        };
                        diagnostics.push(Diagnostic::error(messages::CANT_DEREF).arg(none).at(at));
                    } else {
                        diagnostics.push(Diagnostic::error(messages::CANT_DEREF_TYPE_VAR).at(at));
                    }
                    self.resolve_javac_error_args(ct, diagnostics, strip_args);
                    return (Type::Error, false);
                }
                let qt = match &qt {
                    Type::TypeVar(v) => {
                        let mut seen = Vec::new();
                        let bounds: Vec<Type> = self.type_var_expanded_bounds(
                            *v,
                            &qual_name,
                            ct.syntax(),
                            &mut seen,
                            0,
                        );
                        let found: Vec<ClassId> = bounds
                            .iter()
                            .filter_map(|b| b.class_id().and_then(|c| self.member_type(c, name)))
                            .collect();
                        if let Some(&other) = found.iter().find(|&&c| c != found[0]) {
                            let d = self
                                .sources
                                .ambiguity_args(self.model, name, found[0], other)
                                .into_iter()
                                .fold(Diagnostic::error(messages::REF_AMBIGUOUS), Diagnostic::arg);
                            let pos = first_token(ct.syntax(), DOT)
                                .map_or_else(|| tok.range.start(), |d| d.text_range().start());
                            diagnostics.push(d.at(span(self.file_id(), pos, pos)));
                            self.resolve_javac_error_args(ct, diagnostics, strip_args);
                            return (Type::Error, false);
                        }
                        bounds
                            .iter()
                            .find(|b| {
                                b.class_id()
                                    .is_some_and(|c| self.member_type(c, name).is_some())
                            })
                            .or(bounds.first())
                            .cloned()
                            .unwrap_or(Type::Error)
                    }
                    _ => qt,
                };
                let Some(owner) = qt.class_id() else {
                    self.resolve_javac_error_args(ct, diagnostics, strip_args);
                    return match self.unresolved_class_id(name) {
                        Some(c) => (Type::class(c), false),
                        None => (Type::Error, false),
                    };
                };
                let member = match self.checked_member_type(owner, name) {
                    MemberType::NotFound => None,
                    MemberType::Found(c) => Some(c),
                    MemberType::Ambiguous(a, b) => {
                        let start = first_token(ct.syntax(), DOT)
                            .map_or_else(|| tok.range.start(), |d| d.text_range().start());
                        let at = span(self.file_id(), start, ct.syntax().text_range().end());
                        diagnostics.push(self.ambiguous_member_type(ct, a, b, at));
                        self.resolve_javac_error_args(ct, diagnostics, strip_args);
                        return (Type::Error, false);
                    }
                };
                match member {
                    Some(c) if is_bad_class_file(self.model, c) => {
                        self.record_member_type_use(c, ct.syntax());
                        c
                    }
                    Some(c) => {
                        let mut access_denied = false;
                        if let Some(dot) = first_token(ct.syntax(), DOT)
                            && let Some(d) = self.member_type_access_error(
                                ct,
                                owner,
                                c,
                                span(
                                    self.file_id(),
                                    dot.text_range().start(),
                                    ct.syntax().text_range().end(),
                                ),
                                via_type_var,
                            )
                        {
                            diagnostics.push(d);
                            if !self.sources.options.ecj.active {
                                self.resolve_javac_error_args(ct, diagnostics, strip_args);
                                return (Type::Error, false);
                            }
                            access_denied = true;
                            *denied = true;
                        }
                        if !access_denied {
                            self.record_member_type_use(c, ct.syntax());
                        }
                        if self.sources.has_outer_instance(self.model, c) {
                            let declared = self.sources.outer_class(self.model, c);
                            let qt = match declared {
                                Some(o) if Some(o) != qt.class_id() && self.sources.syms.ecj => {
                                    let found = self.sources.source_as_super(self.model, &qt, o);
                                    found.unwrap_or(qt)
                                }
                                Some(o) if Some(o) != qt.class_id() => {
                                    let types = Types::new(self.model, &self.sources.syms);
                                    crate::generics::TypeOps::as_super(&types, &qt, o).unwrap_or(qt)
                                }
                                _ => qt,
                            };
                            explicit_outer = Some(qt);
                        } else if !access_denied
                            && !via_type_var
                            && (strip_args
                                || self.sources.options.ecj.active
                                || type_args.clone().is_none()
                                || ct.annotations().next().is_none())
                            && !(self.sources.syms.ecj && q.type_arguments().is_none())
                            && !(!self.sources.options.ecj.active
                                && SUPERTYPE_BASE_PASS.with(|d| d.get() > 0))
                        {
                            if !self.sources.options.ecj.active
                                && let Some(args) = type_args.clone()
                                && !args.is_diamond()
                            {
                                let _ = self.with_preserve(|| self.type_args(&args, diagnostics));
                            }
                            let types = Types::new(self.model, &self.sources.syms);
                            let diag = Diagnostic::error(
                                messages::CANT_SELECT_STATIC_CLASS_FROM_PARAM_TYPE,
                            )
                            .arg(match self.sources.options.ecj.active {
                                true => crate::unused::Short(self.model).short_class(c),
                                false => {
                                    format!("{}.{}", types.display(&types.erasure(&qt)), name)
                                }
                            })
                            .arg(types.display(&qt))
                            .at(
                                match first_token(ct.syntax(), DOT)
                                    .filter(|_| !self.sources.syms.ecj)
                                {
                                    Some(d) => {
                                        let pos = d.text_range().start();
                                        span(self.file_id(), pos, pos)
                                    }
                                    None => {
                                        Span::new(self.file_id(), without_arguments(ct.syntax()))
                                    }
                                },
                            );
                            if !self.sources.options.ecj.active
                                && SUPERTYPE_STATIC_SELECT.with(|s| s.borrow().is_some())
                            {
                                SUPERTYPE_STATIC_SELECT.with(|s| {
                                    if let Some(v) = s.borrow_mut().as_mut() {
                                        v.push(diag);
                                    }
                                });
                            } else {
                                diagnostics.push(diag);
                            }
                            if self.preserve_active() && self.type_mentions_unresolved(&qt) {
                                return (Type::class(c), false);
                            }
                            return (Type::Error, false);
                        }
                        c
                    }
                    None => {
                        if self.preserve_active() && self.type_mentions_unresolved(&qt) {
                            if let Some(args) = type_args.clone()
                                && !args.is_diamond()
                            {
                                let _ = self.with_preserve(|| self.type_args(&args, diagnostics));
                            }
                            return match self.unresolved_class_id(name) {
                                Some(c) => (Type::class(c), false),
                                None => (Type::Error, false),
                            };
                        }
                        if self.sources.options.ecj.active {
                            if !self.ecj_cycle_ref(ct) {
                                let end = Self::class_type_name_end(ct);
                                diagnostics.push(
                                    Diagnostic::error(messages::CANT_RESOLVE_TYPE)
                                        .arg(Self::qualified_type_name(ct))
                                        .arg(self.sources.location(self.model, owner))
                                        .at(span(
                                            self.file_id(),
                                            Self::class_type_span_start(ct),
                                            end,
                                        )),
                                );
                            }
                            if !self.force_preserve_active()
                                && let Some(args) = type_args.clone()
                                && !args.is_diamond()
                            {
                                let _ = self.type_args(&args, diagnostics);
                            }
                        } else {
                            let at = match first_token(ct.syntax(), DOT) {
                                Some(d) => span(
                                    self.file_id(),
                                    d.text_range().start(),
                                    ct.syntax().text_range().end(),
                                ),
                                None => Span::new(self.file_id(), tok.range),
                            };
                            diagnostics.push(
                                Diagnostic::error(messages::CANT_RESOLVE_TYPE)
                                    .arg(name)
                                    .arg(self.qualifier_location(&q, &qt, owner))
                                    .at(at),
                            );
                        }
                        self.resolve_javac_error_args(ct, diagnostics, strip_args);
                        return (Type::Error, false);
                    }
                }
            }
            Some(q) => {
                let mut chain = vec![q.clone()];
                while let Some(next) = chain.last().and_then(|x| x.qualifier()) {
                    chain.push(next);
                }
                for x in chain.iter().rev() {
                    if x.qualifier().is_some_and(|y| y.type_arguments().is_some())
                        && let TypeOrPackage::Type(c) =
                            self.type_or_package(x, &mut Vec::new(), false)
                        && !self.sources.has_outer_instance(self.model, c)
                    {
                        if !self.sources.options.ecj.active
                            && SUPERTYPE_BASE_PASS.with(|d| d.get() > 0)
                        {
                            continue;
                        }
                        if !self.sources.options.ecj.active
                            && let Some(args) = type_args.clone()
                            && !args.is_diamond()
                        {
                            let _ = self.with_preserve(|| self.type_args(&args, diagnostics));
                        }
                        let at = if self.sources.syms.ecj {
                            Span::new(self.file_id(), without_arguments(x.syntax()))
                        } else {
                            let pos = first_token(x.syntax(), DOT).map_or_else(
                                || crate::attr::start(x.syntax()),
                                |d| d.text_range().start(),
                            );
                            span(self.file_id(), pos, pos)
                        };
                        let site = x.qualifier().map_or(Type::Error, |y| {
                            self.resolve_generic_class(&y, &mut Vec::new()).0
                        });
                        let types = Types::new(self.model, &self.sources.syms);
                        let member = match self.sources.options.ecj.active {
                            true => crate::unused::Short(self.model).short_class(c),
                            false => format!(
                                "{}.{}",
                                types.display(&types.erasure(&site)),
                                x.name()
                                    .map(|t| ast::token_name(&t).to_string())
                                    .unwrap_or_default()
                            ),
                        };
                        let diag =
                            Diagnostic::error(messages::CANT_SELECT_STATIC_CLASS_FROM_PARAM_TYPE)
                                .arg(member)
                                .arg(types.display(&site))
                                .at(at);
                        if !self.sources.options.ecj.active
                            && SUPERTYPE_STATIC_SELECT.with(|s| s.borrow().is_some())
                        {
                            SUPERTYPE_STATIC_SELECT.with(|s| {
                                if let Some(v) = s.borrow_mut().as_mut() {
                                    v.push(diag);
                                }
                            });
                        } else {
                            diagnostics.push(diag);
                        }
                        return (Type::Error, false);
                    }
                }
                match self.type_or_package(ct, diagnostics, false) {
                    TypeOrPackage::Type(c) => {
                        explicit_outer = self
                            .qualified_member_outer(&q, c)
                            .or_else(|| self.raw_enclosing(c));
                        c
                    }
                    TypeOrPackage::Denied(c, leaf) => {
                        *denied = true;
                        if !leaf {
                            self.resolve_javac_error_args(ct, diagnostics, strip_args);
                            return (Type::Error, false);
                        }
                        explicit_outer = self.raw_enclosing(c);
                        c
                    }
                    _ => {
                        let leaf = ct
                            .name()
                            .or_else(|| {
                                ct.syntax()
                                    .children()
                                    .find_map(ast::NameExpr::cast)
                                    .and_then(|n| n.name())
                            })
                            .map(|t| ast::token_name(&t).to_string())
                            .and_then(|n| self.unresolved_class_id(&n));
                        match leaf {
                            Some(c) => c,
                            None => {
                                if self.sources.options.ecj.active
                                    && !self.force_preserve_active()
                                    && let Some(args) = type_args.clone()
                                    && !args.is_diamond()
                                {
                                    let _ = self.type_args(&args, diagnostics);
                                }
                                self.resolve_javac_error_args(ct, diagnostics, strip_args);
                                return (Type::Error, false);
                            }
                        }
                    }
                }
            }
        };
        let missing = self.preserve_active() && self.is_unresolved_class(class);
        let bad = if let Some(d) = self.bad_class_access(ct, class) {
            diagnostics.push(d);
            true
        } else {
            false
        };
        let outer = explicit_outer.or_else(|| {
            if qualifier.clone().is_none() {
                self.implicit_outer(
                    class,
                    ct.syntax(),
                    !strip_args && type_args.clone().is_some(),
                )
            } else {
                None
            }
        });
        let Some(args) = type_args.clone().filter(|_| !strip_args) else {
            if bad || missing {
                return (Type::class(class), false);
            }
            return match outer {
                Some(o) if self.param_count(class) == 0 => {
                    (Type::parameterized(class, Vec::new(), Some(o)), false)
                }
                _ => (Type::class(class), false),
            };
        };
        if args.is_diamond() {
            if self.sources.options.ecj.active
                && !*denied
                && !bad
                && !missing
                && !self.is_unresolved_class(class)
                && !Self::ecj_diamond_exempt(ct)
            {
                self.ecj_diamond_diag(ct, class, &outer, String::new(), diagnostics);
                return (Type::Error, false);
            }
            return (Type::class(class), true);
        }
        let (actuals, actuals_ok) = if self.lenient_type_args_active() {
            match self.with_force_preserve(|| self.type_args_ecj_lenient(&args, diagnostics)) {
                Some(actuals) => (actuals, true),
                None => (Vec::new(), false),
            }
        } else {
            self.with_preserve(|| self.type_args_inner(&args, diagnostics))
        };
        if !actuals_ok {
            if !self.sources.options.ecj.active && SUPERTYPE_RAW_ARGS.with(|d| d.get() > 0) {
                let formals = self.param_count(class);
                if actuals.len() == formals {
                    return (Type::parameterized(class, actuals, outer), false);
                }
                let at = node_span(
                    self.file_id(),
                    args.syntax().text_range().start(),
                    ct.syntax(),
                );
                let d = if formals != 0 {
                    Diagnostic::error(messages::WRONG_NUMBER_TYPE_ARGS).arg(formals.to_string())
                } else {
                    Diagnostic::error(messages::TYPE_DOESNT_TAKE_PARAMS)
                        .arg(self.sources.class_symbol(self.model, class))
                };
                diagnostics.push(d.at(at));
            } else if !self.sources.options.ecj.active {
                let formals = self.param_count(class);
                if !*denied && !bad && !missing && args.args().count() != formals {
                    let from = args.syntax().text_range().start();
                    let d = match formals {
                        0 => Diagnostic::error(messages::TYPE_DOESNT_TAKE_PARAMS)
                            .arg(self.sources.class_symbol(self.model, class)),
                        _ => Diagnostic::error(messages::WRONG_NUMBER_TYPE_ARGS)
                            .arg(formals.to_string()),
                    };
                    diagnostics.push(d.at(node_span(self.file_id(), from, ct.syntax())));
                }
            } else if self.sources.options.ecj.active && !*denied && !bad && !missing {
                let syntax_args: Vec<ast::Type> = args.args().collect();
                if syntax_args.len() != self.param_count(class) {
                    let naming = ECJ_NAMING_ARGS.with(|n| n.replace(true));
                    let shown = match naming {
                        true => String::new(),
                        false => syntax_args
                            .iter()
                            .map(|a| {
                                self.ecj_error_arg_type(a)
                                    .map(|t| self.ecj_arg_name(&t))
                                    .unwrap_or_else(|| a.syntax().text().to_string())
                            })
                            .collect::<Vec<_>>()
                            .join(", "),
                    };
                    ECJ_NAMING_ARGS.with(|n| n.set(naming));
                    self.ecj_diamond_diag(ct, class, &outer, shown, diagnostics);
                }
            }
            return (Type::Error, false);
        }
        if bad {
            return (Type::class(class), false);
        }
        if missing {
            if self.force_preserve_active() {
                return (Type::parameterized(class, actuals, outer), false);
            }
            return (Type::class(class), false);
        }
        let formals = self.param_count(class);
        if actuals.len() != formals {
            if *denied {
                return (Type::parameterized(class, actuals, outer), false);
            }
            if self.sources.options.ecj.active
                && args
                    .syntax()
                    .children()
                    .any(|c| c.kind() == merapi_syntax::SyntaxKind::ERROR)
            {
                return (Type::Error, false);
            }
            if self.sources.options.ecj.active {
                let shown = actuals
                    .iter()
                    .map(|a| self.ecj_arg_name(a))
                    .collect::<Vec<_>>()
                    .join(", ");
                self.ecj_diamond_diag(ct, class, &outer, shown, diagnostics);
                return (Type::Error, false);
            }
            let at = node_span(
                self.file_id(),
                args.syntax().text_range().start(),
                ct.syntax(),
            );
            let d = if formals != 0 {
                Diagnostic::error(messages::WRONG_NUMBER_TYPE_ARGS).arg(formals.to_string())
            } else {
                Diagnostic::error(messages::TYPE_DOESNT_TAKE_PARAMS)
                    .arg(self.sources.class_symbol(self.model, class))
            };
            diagnostics.push(d.at(at));
            return (Type::Error, false);
        }
        (Type::parameterized(class, actuals, outer), false)
    }

    fn inner_of_parameterized(&self, q: &ast::ClassType) -> bool {
        let mut cur = q.qualifier();
        let mut parameterized = false;
        while let Some(c) = cur {
            if c.type_arguments().is_some() {
                parameterized = true;
                break;
            }
            cur = c.qualifier();
        }
        parameterized
            && matches!(
                self.type_or_package(q, &mut Vec::new(), false),
                TypeOrPackage::Type(c) if self.sources.has_outer_instance(self.model, c)
            )
    }

    pub(crate) fn raw_enclosing(&self, class: ClassId) -> Option<Type> {
        if !self.sources.has_outer_instance(self.model, class) {
            return None;
        }
        let outer = self.sources.outer_class(self.model, class)?;
        let enclosing = self.raw_enclosing(outer);
        (self.param_count(outer) != 0 || enclosing.is_some())
            .then(|| Type::parameterized(outer, Vec::new(), enclosing))
    }

    fn qualified_member_outer(&self, q: &ast::ClassType, class: ClassId) -> Option<Type> {
        if !self.sources.has_outer_instance(self.model, class) {
            return None;
        }
        let declared = self.sources.outer_class(self.model, class)?;
        let TypeOrPackage::Type(site) = self.type_or_package(q, &mut Vec::new(), false) else {
            return None;
        };
        if site == declared {
            let resolved = self.resolve_generic_class(q, &mut Vec::new()).0;
            return resolved.is_parameterized().then_some(resolved);
        }
        if !self.sources.options.ecj.active {
            let qualifier = self.resolve_generic_class(q, &mut Vec::new()).0;
            return self
                .sources
                .source_as_super(self.model, &qualifier, declared)
                .filter(Type::is_parameterized);
        }
        if self.param_count(site) != 0 || self.sources.has_outer_instance(self.model, site) {
            let this = match self.sources.class_index(site) {
                Some(index) => self.sources.source_this_type(index),
                None => {
                    let info = self.model.complete(site).ok()?;
                    let vars = info.type_params.iter().map(|&v| Type::TypeVar(v));
                    Type::parameterized(site, vars.collect(), None)
                }
            };
            let outer = self.sources.source_as_super(self.model, &this, declared);
            return outer.filter(|t| t.is_parameterized() && !has_type_var(t));
        }
        self.sources
            .source_as_super(self.model, &Type::class(site), declared)
            .filter(Type::is_parameterized)
    }

    pub fn implicit_outer(
        &self,
        class: ClassId,
        node: &SyntaxNode,
        keep_raw: bool,
    ) -> Option<Type> {
        let sources = self.sources;
        if !sources.has_outer_instance(self.model, class)
            || sources
                .class_index(class)
                .is_some_and(|i| sources.classes()[i].kind != NestKind::Member)
        {
            return None;
        }
        let outer = sources.instance_outer_class(self.model, class)?;
        let mut static_only = false;
        for anc in node.ancestors().skip(1) {
            if !is_class_level(&anc) {
                if matches!(anc.kind(), METHOD_DECL | FIELD_DECL)
                    && anc
                        .children()
                        .find_map(ast::Modifiers::cast)
                        .is_some_and(|m| m.has(STATIC_KW))
                {
                    static_only = true;
                }
                continue;
            }
            let idx = sources.class_at(self.file_index, &anc)?;
            let c = &sources.classes()[idx];
            if c.id == outer {
                if static_only {
                    return None;
                }
                let t = sources.source_this_type(idx);
                return needs_signature(&t).then_some(t);
            }
            if !sources.entering(idx) {
                let this = sources.source_this_type(idx);
                if let Some(t) = sources.source_as_super(self.model, &this, outer) {
                    if static_only && needs_signature(&this) {
                        return None;
                    }
                    let raw = keep_raw
                        && matches!(&t, Type::Class(c) if c.args.is_empty() && self.param_count(c.class) != 0);
                    return (raw || needs_signature(&t)).then_some(t);
                }
            }
            if !c.has_outer_this {
                static_only = true;
            }
        }
        None
    }
    fn resolve_class_without_args(&self, ct: &ast::ClassType) -> Option<ClassId> {
        ct.type_arguments()?;
        let range = ct.syntax().text_range();
        let key = (u32::from(range.start()), u32::from(range.end()));
        let prev = SUPERTYPE_STRIP_ARGS.with(|s| s.replace(Some(key)));
        let class = self.resolve_class_type(ct, &mut Vec::new());
        SUPERTYPE_STRIP_ARGS.with(|s| s.set(prev));
        class
    }

    pub fn resolve_class_type(
        &self,
        ct: &ast::ClassType,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Option<ClassId> {
        self.resolve_generic_class(ct, diagnostics).0.class_id()
    }

    pub fn bad_class_access(&self, ct: &ast::ClassType, class: ClassId) -> Option<Diagnostic> {
        let platform_fail = matches!(
            self.model.source(class),
            merapi_model::ClassSource::Platform | merapi_model::ClassSource::Bytes(_)
        ) && self.model.completion_fails(class);
        if !matches!(
            self.model.source(class),
            merapi_model::ClassSource::ClassPath(_)
        ) && !platform_fail
            && self.model.bad_source(class).is_none()
        {
            return None;
        }
        if self.model.bad_source(class).is_none()
            && let Some(bad) = self.model.completed_bad(class)
        {
            self.model.record_read_if_needed(class);
            if !bad {
                return None;
            }
        }
        let file = self.file_id();
        let mut simple = None;
        let at = match (ct.qualifier(), first_token(ct.syntax(), DOT)) {
            (Some(_), Some(dot)) => token_span(file, &dot),
            _ => {
                let name = ct.name().or_else(|| {
                    ct.syntax()
                        .children()
                        .find_map(ast::NameExpr::cast)
                        .and_then(|n| n.name())
                })?;
                simple = Some(Symbol::intern(&ast::token_name(&name)));
                token_span(file, &name)
            }
        };
        if platform_fail {
            let (name, _) = class_file_names(self.model, class);
            if ct.qualifier().is_none() {
                return Some(
                    Diagnostic::error(messages::CANT_RESOLVE_TYPE)
                        .arg(name)
                        .arg(self.location())
                        .at(at),
                );
            }
            let internal = self.model.class_name(class);
            if !internal.as_str().contains('$') {
                let pkg = internal
                    .as_str()
                    .rsplit_once('/')
                    .map_or_else(String::new, |(p, _)| p.replace('/', "."));
                return Some(
                    Diagnostic::error(messages::CANT_RESOLVE_TYPE)
                        .arg(name)
                        .arg(format!("package {pkg}"))
                        .at(at),
                );
            }
        }
        if ct.qualifier().is_some() {
            return bad_member_class_file(
                self.model,
                class,
                at,
                messages::CANT_RESOLVE_TYPE,
                |outer| self.sources.location(self.model, outer),
            );
        }
        let single = simple.is_some_and(|name| {
            self.sources
                .scope(self.model, self.file_index)
                .single
                .get(&name)
                == Some(&class)
        });
        if !single {
            let mut d = bad_class_file(self.model, class, at)?;
            let (name, _) = class_file_names(self.model, class);
            d.fallback = vec![self.cant_resolve_unqualified(name.to_string(), at)];
            return Some(d);
        }
        bad_class_file(self.model, class, at)
    }

    fn qualifier_location(&self, q: &ast::ClassType, qt: &Type, owner: ClassId) -> String {
        let location = self.sources.location(self.model, owner);
        if qt.class_id() != Some(owner)
            || !q
                .syntax()
                .descendants()
                .any(|n| n.kind() == merapi_syntax::SyntaxKind::TYPE_ARGUMENTS)
        {
            return location;
        }
        let kind = location.split(' ').next().unwrap_or_default();
        let shown = if self.sources.syms.raw {
            self.sources.raw_site(self.model, qt)
        } else {
            let shown = Types::new(self.model, &self.sources.syms).display(qt);
            match self.class {
                Some(own) if self.header && self.sources.syms.names => {
                    merapi_diag::names::unattribute(&shown, own.index())
                }
                _ => shown,
            }
        };
        format!("{kind} {shown}")
    }

    fn annotated_as_type(&self, ct: &ast::ClassType) -> bool {
        let options = &self.sources.options;
        options.javac < 27
            && !options.ecj.active
            && (crate::annotate::annotated(ct.syntax())
                && !(options.javac < 26 && crate::annotate::annotates_reference(ct.syntax()))
                || crate::annotate::tested_type_annotations(ct.syntax())
                    .next()
                    .is_some())
    }

    fn type_or_package(
        &self,
        ct: &ast::ClassType,
        diagnostics: &mut Vec<Diagnostic>,
        allow_package: bool,
    ) -> TypeOrPackage {
        let file = self.file_id();
        let Some(name_tok) =
            green_name_tok(ct.syntax()).or_else(|| green_name_expr_tok(ct.syntax()))
        else {
            return TypeOrPackage::Missing;
        };
        let name = name_tok.as_str();
        let name_span = Span::new(file, name_tok.range);
        match ct.qualifier() {
            None => match self.lookup_type(name, ct.syntax()) {
                Lookup::Found(c) if STATIC_TYPE_ERROR.with(|e| e.take()) == Some(c) => {
                    diagnostics.push(
                        Diagnostic::error(messages::NON_STATIC_CLASS)
                            .arg(if self.sources.options.ecj.active {
                                name.to_string()
                            } else {
                                self.sources.canonical_name(self.model, c)
                            })
                            .at(name_span),
                    );
                    TypeOrPackage::Missing
                }
                Lookup::Found(c) if self.erroneous_simple(name, c) => {
                    if !self.same_package_class(c) {
                        diagnostics
                            .push(self.cant_resolve_unqualified(name.to_string(), name_span));
                    }
                    TypeOrPackage::Missing
                }
                Lookup::Found(_) | Lookup::NotFound
                    if self.sources.options.ecj.active && self.ecj_flat_name(name).is_some() =>
                {
                    diagnostics.push(self.ecj_flat_name_error(
                        name.to_string(),
                        ct.syntax(),
                        name_span,
                    ));
                    TypeOrPackage::Missing
                }
                Lookup::Found(c) if self.javac_flat_name_rejected(c, name) => {
                    diagnostics.push(self.cant_resolve_unqualified(name.to_string(), name_span));
                    TypeOrPackage::Missing
                }
                Lookup::Found(c) => TypeOrPackage::Type(c),
                Lookup::Erroneous
                    if allow_package && self.rejected_import(name, name_span).is_some() =>
                {
                    TypeOrPackage::Package(name.to_string())
                }
                Lookup::Erroneous => {
                    diagnostics.extend(self.rejected_import(name, name_span));
                    TypeOrPackage::Missing
                }
                Lookup::NotFound if allow_package && !self.annotated_as_type(ct) => {
                    TypeOrPackage::Package(name.to_string())
                }
                Lookup::Ambiguous(a, b) => {
                    diagnostics.push(
                        self.sources
                            .type_ambiguity_error(self.model, name, a, b, name_span),
                    );
                    TypeOrPackage::Missing
                }
                Lookup::NotFound
                    if self.header
                        && !self.sources.options.ecj.active
                        && self
                            .class
                            .and_then(|c| self.sources.class_index(c))
                            .and_then(|i| self.sources.classes()[i].outer)
                            .is_some_and(|outer| self.sources.class_erroneous(outer)) =>
                {
                    TypeOrPackage::Missing
                }
                missing => {
                    if matches!(missing, Lookup::NotFound)
                        && self.header
                        && !self.sources.options.ecj.active
                        && let Some(here) = self.class
                        && let Some(d) = self.inherited_type_access_error(here, ct, name, name_span)
                    {
                        diagnostics.push(d);
                        return TypeOrPackage::Missing;
                    }
                    diagnostics.push(self.cant_resolve_unqualified(name.to_string(), name_span));
                    TypeOrPackage::Missing
                }
            },
            Some(q) => {
                let dot = green_token_range(ct.syntax(), |k| k == DOT);
                let at = match dot {
                    Some(d) => span(file, d.start(), ct.syntax().text_range().end()),
                    None => name_span,
                };
                match self.type_or_package(&q, diagnostics, true) {
                    TypeOrPackage::Denied(owner, _) => TypeOrPackage::Denied(owner, false),
                    TypeOrPackage::Type(owner) if self.erroneous_applies(owner) => {
                        TypeOrPackage::Missing
                    }
                    TypeOrPackage::Type(owner)
                        if let Some(d) = self.bad_class_access(&q, owner) =>
                    {
                        diagnostics.push(d);
                        TypeOrPackage::Missing
                    }
                    TypeOrPackage::Type(owner) => {
                        let found = match self.checked_member_type(owner, name) {
                            MemberType::NotFound => None,
                            MemberType::Found(c) => Some(c),
                            MemberType::Ambiguous(a, b) => {
                                diagnostics.push(self.ambiguous_member_type(ct, a, b, at));
                                return TypeOrPackage::Missing;
                            }
                        };
                        if let Some(c) = found
                            && self.erroneous_applies(c)
                        {
                            self.record_member_type_use(c, ct.syntax());
                        }
                        match found.filter(|&c| !self.erroneous_applies(c)) {
                            Some(c) => {
                                if !self.sources.options.ecj.active
                                    && is_unresolved_class(self.model, c)
                                    && member_owner(self.model, c).is_some()
                                {
                                    diagnostics.push(self.missing_member_class_file(c, at));
                                    return TypeOrPackage::Missing;
                                }
                                if let Some(d) =
                                    self.member_type_access_error(ct, owner, c, at, false)
                                {
                                    diagnostics.push(d);
                                    if self.sources.options.ecj.active {
                                        return TypeOrPackage::Denied(c, true);
                                    }
                                    return TypeOrPackage::Missing;
                                }
                                self.record_member_type_use(c, ct.syntax());
                                TypeOrPackage::Type(c)
                            }
                            None => {
                                if self.sources.options.ecj.active {
                                    if !self.ecj_cycle_ref(ct) {
                                        diagnostics.push(
                                            Diagnostic::error(messages::CANT_RESOLVE_TYPE)
                                                .arg(Self::qualified_type_name(ct))
                                                .arg(self.sources.location(self.model, owner))
                                                .at(span(
                                                    file,
                                                    Self::class_type_span_start(ct),
                                                    name_tok.range.end(),
                                                )),
                                        );
                                    }
                                } else {
                                    diagnostics.push(
                                        Diagnostic::error(messages::CANT_RESOLVE_TYPE)
                                            .arg(name)
                                            .arg(self.sources.location(self.model, owner))
                                            .at(at),
                                    );
                                }
                                TypeOrPackage::Missing
                            }
                        }
                    }
                    TypeOrPackage::Package(p) => {
                        let internal = format!("{}/{}", p.replace('.', "/"), name);
                        let file_data = &self.sources.files[self.file_index];
                        let found = self.sources.find(self.model, self.file_index, &internal);
                        if found.is_none()
                            && self.model.has_bad_source_name(&internal)
                            && let Some(d) = bad_class_file(
                                self.model,
                                self.model.enter_class(file_data.module, &internal),
                                at,
                            )
                        {
                            diagnostics.push(d);
                            return TypeOrPackage::Missing;
                        }
                        let nested = found.is_some_and(|c| match self.sources.class_index(c) {
                            Some(i) => self.sources.classes()[i].kind != NestKind::Top,
                            None => self.model.complete(c).is_ok_and(|i| {
                                !matches!(i.nesting, merapi_model::Nesting::TopLevel)
                            }),
                        });
                        if nested
                            && !self.sources.options.ecj.active
                            && let Some(c) = found
                            && let Some(d) = self.flat_name_access_error(c, at)
                        {
                            diagnostics.push(d);
                            return TypeOrPackage::Missing;
                        }
                        if nested && self.sources.options.ecj.active {
                            let at_name =
                                span(file, q.syntax().text_range().start(), name_tok.range.end());
                            let missing_outer = found
                                .filter(|&c| self.sources.class_index(c).is_none())
                                .and_then(|c| self.model.complete(c).ok())
                                .and_then(|i| match i.nesting {
                                    merapi_model::Nesting::Local { enclosing }
                                    | merapi_model::Nesting::Anonymous { enclosing } => {
                                        Some(enclosing)
                                    }
                                    merapi_model::Nesting::TopLevel
                                    | merapi_model::Nesting::Member { .. } => None,
                                })
                                .filter(|&o| {
                                    self.model.complete(o).is_err_and(|e| {
                                        e.kind == merapi_model::ErrorKind::NotFound
                                            && e.detail.is_none()
                                    })
                                });
                            if let Some(outer) = missing_outer {
                                diagnostics.push(
                                    Diagnostic::error(messages::ECJ_INDIRECT_CLASS_FILES)
                                        .arg(
                                            self.model.class_name(outer).as_str().replace('/', "."),
                                        )
                                        .at(at_name),
                                );
                            }
                            let source_local = found
                                .and_then(|c| self.sources.class_index(c))
                                .is_some_and(|i| {
                                    matches!(
                                        self.sources.classes()[i].kind,
                                        NestKind::Local | NestKind::Anonymous
                                    )
                                });
                            if let Some(c) = found {
                                self.ecj_missing_enclosing_member(c, ct.syntax(), at_name);
                            }
                            diagnostics.push(if source_local {
                                Diagnostic::error(messages::CANT_RESOLVE_TYPE)
                                    .arg(format!("{p}.{name}"))
                                    .arg(p.clone())
                                    .at(at_name)
                            } else {
                                Diagnostic::error(messages::ECJ_INTERNAL_TYPE_NAME)
                                    .arg(format!("{p}.{name}"))
                                    .at(at_name)
                            });
                            return TypeOrPackage::Missing;
                        }
                        if let Some(c) = found.filter(|_| !nested) {
                            let erroneous = self.erroneous_applies(c);
                            if erroneous
                                && self.model.is_completed(c)
                                && self
                                    .model
                                    .complete(c)
                                    .is_ok_and(|i| i.flags.contains(Flags::PUBLIC))
                            {
                                return TypeOrPackage::Missing;
                            }
                            if erroneous
                                || !self.sources.class_visible(
                                    self.model,
                                    c,
                                    file_data.module,
                                    file_data.package,
                                )
                            {
                                let ecj = self.sources.options.ecj.active;
                                if ecj && !erroneous {
                                    ECJ_INVISIBLE_CLASS.with(|slot| slot.set(Some(c)));
                                }
                                let at = if ecj {
                                    span(
                                        file,
                                        q.syntax().text_range().start(),
                                        name_tok.range.end(),
                                    )
                                } else {
                                    at
                                };
                                diagnostics.push(
                                    Diagnostic::error(messages::CLASS_NOT_PUBLIC)
                                        .arg(if self.sources.syms.raw || ecj {
                                            format!("{p}.{name}")
                                        } else {
                                            name.to_string()
                                        })
                                        .arg(p)
                                        .at(at),
                                );
                                return TypeOrPackage::Missing;
                            }
                            return TypeOrPackage::Type(c);
                        }
                        if allow_package {
                            return TypeOrPackage::Package(format!("{p}.{name}"));
                        }
                        let package = p.replace('.', "/");
                        let pid = self.model.lookup_package(file_data.module, &package);
                        let has_sources =
                            self.sources.files.iter().any(|f| {
                                f.package.as_str() == package && f.module == file_data.module
                            });
                        let package_at = match green_token_range(q.syntax(), |k| k == DOT) {
                            Some(d) => span(file, d.start(), q.syntax().text_range().end()),
                            None => span(
                                file,
                                q.syntax().text_range().start(),
                                q.syntax().text_range().end(),
                            ),
                        };
                        let ecj_site = self.sources.options.ecj.active.then(|| {
                            let ranges = Self::qualified_type_ranges(ct);
                            crate::modules::PackageSite {
                                kind: crate::modules::PackageSiteKind::Type,
                                full: Self::qualified_type_name(ct),
                                ranges,
                                file,
                                west: None,
                                east: None,
                            }
                        });
                        let invisible = crate::modules::invisible_package(
                            self.model,
                            file_data.module,
                            &package,
                            package_at,
                            true,
                            ecj_site,
                        );
                        let unread_missing = !self.sources.options.ecj.active
                            && matches!(
                                self.model.package_access(file_data.module, &package),
                                Some(merapi_model::PackageAccess::DoesNotRead(owner))
                                    if owner != merapi_model::ModuleId::UNNAMED
                                        && self.model.find_class(owner, &internal).is_none()
                            );
                        if unread_missing {
                            diagnostics.push(
                                Diagnostic::error(messages::PACKAGE_DOES_NOT_EXIST)
                                    .arg(p)
                                    .at(package_at),
                            );
                        } else if let Some(d) = invisible {
                            diagnostics.push(d);
                        } else if self.sources.options.ecj.active {
                            if let Some((name, at)) = self.ecj_missing_type(ct) {
                                diagnostics.push(
                                    Diagnostic::error(messages::CANT_RESOLVE_TYPE_NO_LOCATION)
                                        .arg(name)
                                        .at(at),
                                );
                            } else {
                                diagnostics.push(
                                    Diagnostic::error(messages::CANT_RESOLVE_TYPE)
                                        .arg(Self::qualified_type_name(ct))
                                        .arg(format!("package {p}"))
                                        .at(span(
                                            file,
                                            Self::class_type_span_start(ct),
                                            name_tok.range.end(),
                                        )),
                                );
                            }
                        } else if !self.model.package_exists(pid)
                            && !has_sources
                            && !self.sources.encloses_package(&package)
                        {
                            diagnostics.push(
                                Diagnostic::error(messages::PACKAGE_DOES_NOT_EXIST)
                                    .arg(p)
                                    .at(at),
                            );
                        } else {
                            diagnostics.push(
                                Diagnostic::error(messages::CANT_RESOLVE_TYPE)
                                    .arg(name)
                                    .arg(format!("package {p}"))
                                    .at(at),
                            );
                        }
                        TypeOrPackage::Missing
                    }
                    TypeOrPackage::Missing => TypeOrPackage::Missing,
                }
            }
        }
    }
}

pub(crate) fn method_declaring_var(body: &SyntaxNode, name: &str) -> Option<SyntaxNode> {
    body.parent().filter(|m| {
        matches!(
            m.kind(),
            METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL
        ) && type_param_named(m, name)
    })
}

fn ecj_member_order(node: &SyntaxNode) -> Option<(TextSize, u8, String)> {
    let mut member: Option<(u8, String)> = None;
    for a in node.ancestors() {
        match a.kind() {
            BLOCK | INITIALIZER | NEW_EXPR | VARIABLE_DECLARATOR | ENUM_CONSTANT => return None,
            FIELD_DECL => {
                member = a
                    .children()
                    .filter_map(ast::VariableDeclarator::cast)
                    .filter_map(|v| v.name())
                    .map(|t| ast::token_name(&t).into_owned())
                    .min()
                    .map(|n| (0, n));
            }
            RECORD_COMPONENT | METHOD_DECL => {
                let name = a
                    .children_with_tokens()
                    .filter_map(|e| e.into_token())
                    .find(|t| t.kind() == IDENT)
                    .map(|t| ast::token_name(&t).into_owned())
                    .unwrap_or_default();
                member = Some((u8::from(a.kind() == METHOD_DECL), name));
            }
            CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL => {
                member = Some((1, "<init>".to_string()));
            }
            CLASS_DECL | INTERFACE_DECL | ENUM_DECL | RECORD_DECL | ANNOTATION_TYPE_DECL => {
                let (kind, name) = member?;
                let local = a.ancestors().any(|b| {
                    matches!(
                        b.kind(),
                        BLOCK | INITIALIZER | NEW_EXPR | VARIABLE_DECLARATOR | ENUM_CONSTANT
                    )
                });
                return (!local).then(|| (a.text_range().start(), kind, name));
            }
            _ => {}
        }
    }
    None
}

fn class_file_names(model: &Model, class: ClassId) -> (String, String) {
    if let Some(outer) = member_owner(model, class) {
        let (_, qualified) = class_file_names(model, outer);
        let name = model.class_name(class);
        let name = name.as_str().rsplit_once('$').map_or("", |(_, n)| n);
        return (name.to_string(), format!("{qualified}.{name}"));
    }
    let internal = model.class_name(class);
    let internal = internal.as_str();
    let simple = internal.rsplit('/').next().unwrap_or(internal);
    (simple.to_string(), internal.replace('/', "."))
}

fn member_owner(model: &Model, class: ClassId) -> Option<ClassId> {
    let internal = model.class_name(class);
    let (outer, _) = internal.as_str().rsplit_once('$')?;
    let outer = model.find_class(model.class_module(class), outer)?;
    model
        .complete(outer)
        .is_ok_and(|info| info.member_classes.contains(&class))
        .then_some(outer)
}

pub fn bad_member_class_file(
    model: &Model,
    class: ClassId,
    at: Span,
    key: merapi_diag::MessageKey,
    location: impl Fn(ClassId) -> String,
) -> Option<Diagnostic> {
    let mut d = bad_class_file_fresh(model, class, at)?;
    if let Some(outer) = member_owner(model, class) {
        let (simple, _) = class_file_names(model, class);
        d.fallback = vec![
            Diagnostic::error(key)
                .arg(simple)
                .arg(location(outer))
                .at(at),
        ];
    }
    Some(d)
}

pub fn bad_scope_class_file(
    model: &Model,
    class: ClassId,
    at: Span,
    key: merapi_diag::MessageKey,
    location: String,
) -> Option<Diagnostic> {
    let mut d = bad_class_file(model, class, at)?;
    let (simple, _) = class_file_names(model, class);
    d.fallback = vec![Diagnostic::error(key).arg(simple).arg(location).at(at)];
    Some(d)
}

fn ecj_malformed_param_extends(list: Option<ast::ParameterList>) -> bool {
    list.is_some_and(|l| {
        l.syntax().descendants().any(|n| {
            n.kind() == ERROR
                && n.first_token()
                    .is_some_and(|t| t.kind() == merapi_syntax::SyntaxKind::EXTENDS_KW)
        })
    })
}

pub fn is_unresolved_class(model: &Model, class: ClassId) -> bool {
    model.is_missing(class) && !model.source_requested(model.class_name(class).as_str())
}

pub fn is_binary_origin_class(model: &Model, class: ClassId) -> bool {
    matches!(
        model.source(class),
        ClassSource::ClassPath(_) | ClassSource::Bytes(_) | ClassSource::Platform
    )
}

pub(crate) fn collect_unresolved_classes(model: &Model, t: &Type, out: &mut Vec<ClassId>) {
    match t {
        Type::Class(c) => {
            if is_unresolved_class(model, c.class) {
                out.push(c.class);
            }
            if let Some(o) = &c.outer {
                collect_unresolved_classes(model, o, out);
            }
            for a in &c.args {
                collect_unresolved_classes(model, a, out);
            }
        }
        Type::Array(e) => collect_unresolved_classes(model, e, out),
        Type::Wildcard(w) => match &**w {
            Wildcard::Extends(b) | Wildcard::Super(b) => collect_unresolved_classes(model, b, out),
            Wildcard::Unbounded => {}
        },
        Type::Intersection(i) => {
            for c in &i.components {
                collect_unresolved_classes(model, c, out);
            }
        }
        _ => {}
    }
}

fn without_arguments(node: &SyntaxNode) -> merapi_span::TextRange {
    let whole = crate::unused::trimmed_range(node);
    let mut children = node.children();
    let arguments = children.find(|n| n.kind() == merapi_syntax::SyntaxKind::TYPE_ARGUMENTS);
    let end = arguments.and_then(|n| n.first_token()).and_then(|t| {
        let mut before = std::iter::successors(t.prev_token(), |t| t.prev_token());
        before.find(|t| !t.kind().is_trivia())
    });
    let end = end.map_or(whole.end(), |t| t.text_range().end());
    merapi_span::TextRange::new(whole.start(), end)
}

fn bound_display(types: &Types<'_>, t: &Type, vars: &[TypeVarInfo], ids: &[TypeVarId]) -> String {
    let shown = |t: &Type| bound_display(types, t, vars, ids);
    match t {
        Type::Array(e) => format!("{}[]", shown(e)),
        Type::TypeVar(id) => ids
            .iter()
            .position(|candidate| candidate == id)
            .and_then(|pos| vars.get(pos))
            .map_or_else(|| "?".to_string(), |info| info.name.to_string()),
        Type::Wildcard(w) => match &**w {
            merapi_model::Wildcard::Unbounded => "?".to_string(),
            merapi_model::Wildcard::Extends(b) => format!("? extends {}", shown(b)),
            merapi_model::Wildcard::Super(b) => format!("? super {}", shown(b)),
        },
        Type::Class(c) if !c.args.is_empty() => {
            let raw = Type::parameterized(c.class, Vec::new(), c.outer.clone());
            let args: Vec<String> = c.args.iter().map(shown).collect();
            format!("{}<{}>", types.display(&raw), args.join(","))
        }
        _ => types.display(t),
    }
}

#[inline(always)]
pub(crate) fn hierarchy_complete(model: &Model, class: ClassId) -> bool {
    model.hierarchy_known_complete(class) || first_hierarchy_check(model, class)
}

#[cold]
#[inline(never)]
fn first_hierarchy_check(model: &Model, class: ClassId) -> bool {
    if is_binary_class(model, class) {
        return model.hierarchy_read_complete(class);
    }
    model.mark_hierarchy_complete(class);
    true
}

pub(crate) fn is_binary_class(model: &Model, class: ClassId) -> bool {
    matches!(
        model.source(class),
        ClassSource::ClassPath(_) | ClassSource::Bytes(_)
    )
}

fn collect_bound_missing(model: &Model, class: ClassId, out: &mut Vec<ClassId>) {
    let Ok(info) = model.complete(class) else {
        return;
    };
    for &v in info.type_params.iter().rev() {
        let Some(info) = model.type_var_info(v) else {
            continue;
        };
        if let Some(b) = &info.class_bound {
            collect_unresolved_classes(model, b, out);
        }
        for b in info.interface_bounds.iter() {
            collect_unresolved_classes(model, b, out);
        }
    }
}

pub fn javac_method_lookup_missing(model: &Model, site: ClassId) -> Vec<ClassId> {
    let mut out = Vec::new();
    if !is_binary_class(model, site) {
        return out;
    }
    let mut chain = FxHashSet::default();
    let mut closed = FxHashSet::default();
    let mut current = Some(site);
    while let Some(c) = current {
        if !chain.insert(c) {
            break;
        }
        if is_unresolved_class(model, c) {
            out.push(c);
            break;
        }
        let Ok(info) = model.complete(c) else {
            break;
        };
        if matches!(info.nesting, Nesting::Member { .. }) {
            let owners = model.missing_owners(c);
            if !owners.is_empty() {
                let module = model.class_module(c);
                for owner in owners {
                    out.push(model.enter_class(module, owner.flat.as_str()));
                }
                break;
            }
        }
        for i in info.interfaces.iter().filter_map(Type::class_id) {
            interface_closure_missing(model, i, &mut out, &mut closed);
        }
        current = info.superclass_id();
    }
    out
}

pub(crate) fn javac_subtype_missing(
    model: &Model,
    from: ClassId,
    to: Option<ClassId>,
) -> Option<ClassId> {
    fn walk(
        model: &Model,
        class: ClassId,
        to: Option<ClassId>,
        interface: bool,
        seen: &mut FxHashSet<ClassId>,
    ) -> Option<Option<ClassId>> {
        if Some(class) == to {
            return Some(None);
        }
        if !seen.insert(class) {
            return None;
        }
        if is_unresolved_class(model, class) {
            return Some(Some(class));
        }
        let info = model.complete(class).ok()?;
        if let Some(superclass) = info.superclass_id()
            && let Some(found) = walk(model, superclass, to, interface, seen)
        {
            return Some(found);
        }
        if !interface {
            return None;
        }
        info.interfaces
            .iter()
            .filter_map(Type::class_id)
            .find_map(|i| walk(model, i, to, interface, seen))
    }
    let interface = to.is_some_and(|t| model.complete(t).is_ok_and(|i| i.is_interface()));
    walk(model, from, to, interface, &mut FxHashSet::default()).flatten()
}

pub(crate) fn javac_noncyclic_missing(model: &Model, class: ClassId) -> Vec<ClassId> {
    let mut out = Vec::new();
    if !model.header_known_complete(class) && is_binary_class(model, class) {
        let mut seen = FxHashSet::default();
        noncyclic_missing(model, class, &mut out, &mut seen);
        if out.is_empty() {
            model.mark_headers_complete(seen);
        }
    }
    out
}

fn noncyclic_missing(
    model: &Model,
    class: ClassId,
    out: &mut Vec<ClassId>,
    seen: &mut FxHashSet<ClassId>,
) {
    if !seen.insert(class) {
        return;
    }
    if is_unresolved_class(model, class) {
        out.push(class);
        return;
    }
    if !is_binary_class(model, class) {
        return;
    }
    let Ok(info) = model.complete(class) else {
        return;
    };
    for interface in info.interfaces.iter().filter_map(Type::class_id) {
        noncyclic_missing(model, interface, out, seen);
    }
    if let Some(superclass) = info.superclass_id() {
        noncyclic_missing(model, superclass, out, seen);
    }
    if let merapi_model::Nesting::Member { outer } = info.nesting {
        noncyclic_missing(model, outer, out, seen);
    }
}

fn imported_supertypes_missing(model: &Model, class: ClassId) -> Vec<ClassId> {
    let mut out = Vec::new();
    superclass_first_missing(model, class, &mut out, &mut FxHashSet::default(), false);
    out
}

fn superclass_first_missing(
    model: &Model,
    class: ClassId,
    out: &mut Vec<ClassId>,
    seen: &mut FxHashSet<ClassId>,
    owners: bool,
) {
    if !seen.insert(class) {
        return;
    }
    if is_unresolved_class(model, class) {
        out.push(class);
        return;
    }
    if !is_binary_class(model, class) {
        return;
    }
    let Ok(info) = model.complete(class) else {
        return;
    };
    for supertype in info.supertype_ids() {
        superclass_first_missing(model, supertype, out, seen, owners);
    }
    if owners && let merapi_model::Nesting::Member { outer } = info.nesting {
        superclass_first_missing(model, outer, out, seen, owners);
    }
}

fn interface_closure_missing(
    model: &Model,
    class: ClassId,
    out: &mut Vec<ClassId>,
    closed: &mut FxHashSet<ClassId>,
) {
    if !closed.insert(class) {
        return;
    }
    if is_unresolved_class(model, class) {
        out.push(class);
        return;
    }
    let Ok(info) = model.complete(class) else {
        return;
    };
    for i in info.interfaces.iter().filter_map(Type::class_id) {
        interface_closure_missing(model, i, out, closed);
    }
}

pub fn javac_field_lookup_missing(model: &Model, site: ClassId, name: &str) -> Vec<ClassId> {
    let mut out = Vec::new();
    if is_binary_class(model, site) {
        let name = Symbol::intern(name);
        let mut visited = FxHashSet::default();
        field_lookup_missing(model, site, name, &mut out, &mut visited);
    }
    out
}

fn field_lookup_missing(
    model: &Model,
    class: ClassId,
    name: Symbol,
    out: &mut Vec<ClassId>,
    visited: &mut FxHashSet<ClassId>,
) {
    if !visited.insert(class) {
        return;
    }
    if is_unresolved_class(model, class) {
        out.push(class);
        return;
    }
    let Ok(info) = model.complete(class) else {
        return;
    };
    if info
        .fields
        .iter()
        .any(|f| f.name == name && !f.flags.contains(Flags::SYNTHETIC))
    {
        return;
    }
    for sup in info.supertype_ids() {
        field_lookup_missing(model, sup, name, out, visited);
    }
}

pub fn missing_lookup_access(model: &Model, missing: &[ClassId], at: Span) -> Option<Diagnostic> {
    let owners: Vec<merapi_model::MissingOwner> = missing
        .iter()
        .map(|&c| {
            let flat = model.class_name(c);
            let full = flat.as_str().replace(['/', '$'], ".");
            let simple = full.rsplit('.').next().unwrap_or(&full).to_string();
            merapi_model::MissingOwner {
                flat,
                full,
                simple,
                bad_source: None,
            }
        })
        .collect();
    let completed = owners.first()?.flat;
    missing_outer_access(&owners, completed, at)
}

pub fn ecj_superclass_missing(model: &Model, from: ClassId) -> Option<(ClassId, ClassId)> {
    let mut seen = FxHashSet::default();
    let mut current = from;
    while seen.insert(current) {
        let sup = model.complete(current).ok()?.superclass_id()?;
        if is_unresolved_class(model, sup) {
            return Some((sup, current));
        }
        current = sup;
    }
    None
}

fn collect_missing_type_names(model: &Model, t: &Type, out: &mut Vec<Symbol>) {
    match t {
        Type::Class(c) => {
            if is_unresolved_class(model, c.class) {
                if let Some(o) = &c.outer {
                    collect_missing_type_names(model, o, out);
                }
                let internal = model.class_name(c.class);
                let simple = internal.as_str().rsplit('/').next().unwrap_or("");
                let simple = simple.rsplit('$').next().unwrap_or(simple);
                out.push(Symbol::intern(simple));
                for a in &c.args {
                    collect_missing_type_names(model, a, out);
                }
            } else {
                if let Some(o) = &c.outer {
                    collect_missing_type_names(model, o, out);
                }
                for a in &c.args {
                    collect_missing_type_names(model, a, out);
                }
            }
        }
        Type::Array(e) => collect_missing_type_names(model, e, out),
        Type::Wildcard(w) => match &**w {
            Wildcard::Extends(b) | Wildcard::Super(b) => collect_missing_type_names(model, b, out),
            Wildcard::Unbounded => {}
        },
        Type::Intersection(i) => {
            for c in &i.components {
                collect_missing_type_names(model, c, out);
            }
        }
        _ => {}
    }
}

pub fn unresolved_to_error(model: &Model, t: &Type) -> Type {
    match t {
        Type::Class(c) if is_unresolved_class(model, c.class) => Type::Error,
        Type::Class(c) => Type::parameterized(
            c.class,
            c.args
                .iter()
                .map(|a| unresolved_to_error(model, a))
                .collect(),
            c.outer.as_ref().map(|o| unresolved_to_error(model, o)),
        ),
        Type::Array(e) => Type::array(unresolved_to_error(model, e)),
        Type::Wildcard(w) => Type::Wildcard(std::sync::Arc::new(match &**w {
            Wildcard::Unbounded => Wildcard::Unbounded,
            Wildcard::Extends(b) => Wildcard::Extends(unresolved_to_error(model, b)),
            Wildcard::Super(b) => Wildcard::Super(unresolved_to_error(model, b)),
        })),
        Type::Intersection(i) => Type::intersection(
            i.components
                .iter()
                .map(|c| unresolved_to_error(model, c))
                .collect(),
            i.all_interfaces,
        ),
        other => other.clone(),
    }
}

pub fn mentions_unresolved_class(model: &Model, t: &Type) -> bool {
    match t {
        Type::Class(c) => {
            is_unresolved_class(model, c.class)
                || c.args.iter().any(|a| mentions_unresolved_class(model, a))
                || c.outer
                    .as_ref()
                    .is_some_and(|o| mentions_unresolved_class(model, o))
        }
        Type::Array(e) => mentions_unresolved_class(model, e),
        Type::Wildcard(w) => match &**w {
            Wildcard::Extends(b) | Wildcard::Super(b) => mentions_unresolved_class(model, b),
            Wildcard::Unbounded => false,
        },
        Type::Intersection(i) => i
            .components
            .iter()
            .any(|c| mentions_unresolved_class(model, c)),
        _ => false,
    }
}

pub fn is_erroneous_type(model: &Model, t: &Type) -> bool {
    match t {
        Type::Error => true,
        Type::Class(c) => {
            is_unresolved_class(model, c.class)
                || c.args.iter().any(|a| is_erroneous_type(model, a))
                || c.outer
                    .as_ref()
                    .is_some_and(|o| is_erroneous_type(model, o))
        }
        Type::Array(e) => is_erroneous_type(model, e),
        Type::Wildcard(w) => match &**w {
            Wildcard::Extends(b) | Wildcard::Super(b) => is_erroneous_type(model, b),
            Wildcard::Unbounded => false,
        },
        Type::Intersection(i) => i.components.iter().any(|c| is_erroneous_type(model, c)),
        _ => false,
    }
}

pub fn is_erroneous_class(model: &Model, class: ClassId) -> bool {
    is_bad_class_file(model, class)
        || (matches!(model.source(class), ClassSource::Missing)
            && !model.source_requested(model.class_name(class).as_str()))
        || (matches!(
            model.source(class),
            merapi_model::ClassSource::Platform | merapi_model::ClassSource::Bytes(_)
        ) && model.completion_fails(class))
}

pub(crate) fn missing_class(model: &Model, t: &Type) -> Option<ClassId> {
    let mut found = Vec::new();
    collect_unresolved_classes(model, t, &mut found);
    found.first().copied()
}

pub(crate) fn missing_top_class(model: &Model, t: &Type) -> Option<ClassId> {
    match t {
        Type::Class(c) => is_unresolved_class(model, c.class).then_some(c.class),
        _ => None,
    }
}

pub(crate) fn missing_class_file(model: &Model, class: ClassId, at: Span) -> Diagnostic {
    let name = model.class_name(class);
    let module = model.class_module(class);
    let error = |flat: &str| {
        let full = flat.replace('/', ".");
        let anonymous = full
            .rsplit('$')
            .next()
            .is_some_and(|tail| tail != full && tail.bytes().all(|b| b.is_ascii_digit()));
        let (simple, shown) = match anonymous {
            true => (full.rsplit('.').next(), full.clone()),
            false => (full.rsplit(['.', '$']).next(), full.replace('$', ".")),
        };
        Diagnostic::error(messages::CANT_ACCESS_MISSING_OUTER)
            .arg(simple.unwrap_or(&full).to_string())
            .arg("")
            .arg(format!("class file for {full} not found"))
            .arg(shown)
            .arg(format!("(compiler.misc.class.file.not.found: {full})"))
            .arg(flat.to_string())
            .arg(flat.to_string())
            .at(at)
    };
    let owners = name
        .as_str()
        .match_indices('$')
        .map(|(i, _)| &name.as_str()[..i]);
    let missing = owners.filter(|o| !o.is_empty() && !model.class_available(module, o));
    let mut all = missing.chain([name.as_str()]).map(error);
    let mut first = all.next().unwrap_or_else(|| error(name.as_str()));
    first.fallback = all.collect();
    first
}

pub fn missing_outer_access(
    owners: &[merapi_model::MissingOwner],
    completed: Symbol,
    at: Span,
) -> Option<Diagnostic> {
    let mut all = owners.iter().map(|o| {
        let flat = o.flat.as_str().replace('/', ".");
        match &o.bad_source {
            Some(path) => Diagnostic::error(messages::CANT_ACCESS_BAD_SOURCE_FILE)
                .arg(o.simple.clone())
                .arg(merapi_diag::display_path(path))
                .arg(format!("file does not contain class {}", o.full))
                .arg(o.full.clone())
                .arg(format!(
                    "(compiler.misc.file.doesnt.contain.class: {})",
                    o.full
                )),
            None => Diagnostic::error(messages::CANT_ACCESS_MISSING_OUTER)
                .arg(o.simple.clone())
                .arg("")
                .arg(format!("class file for {flat} not found"))
                .arg(o.full.clone())
                .arg(format!("(compiler.misc.class.file.not.found: {flat})")),
        }
        .arg(o.flat.as_str().to_string())
        .arg(completed.as_str().to_string())
        .at(at)
    });
    let mut first = all.next()?;
    first.fallback = all.collect();
    Some(first)
}

pub fn is_bad_class_file(model: &Model, class: ClassId) -> bool {
    if !matches!(model.source(class), merapi_model::ClassSource::ClassPath(_)) {
        return model.bad_source(class).is_some();
    }
    if let Some(bad) = model.completed_bad(class) {
        model.record_read_if_needed(class);
        return bad && model.class_file_path(class).is_some();
    }
    model.complete(class).is_err_and(|e| e.detail.is_some())
        && model.class_file_path(class).is_some()
}

fn bad_class_file_with(
    model: &Model,
    class: ClassId,
    at: Span,
    error: &merapi_model::Error,
) -> Option<Diagnostic> {
    let detail = error.detail.as_ref()?;
    let class = error
        .owner
        .filter(|&owner| model.class_file_path(owner).is_some())
        .unwrap_or(class);
    let selected = detail.raw == "(compiler.misc.user.selected.completion.failure)";
    let path = match model.class_file_path(class) {
        Some(p) => p,
        None if selected => std::path::PathBuf::new(),
        None => return None,
    };
    let (simple, qualified) = class_file_names(model, class);
    let key = if selected {
        messages::CANT_ACCESS_COMPLETION_FAILURE
    } else {
        messages::CANT_ACCESS_BAD_CLASS_FILE
    };
    let mut d = Diagnostic::error(key)
        .arg(simple)
        .arg(path.to_string_lossy().into_owned())
        .arg(detail.text.clone())
        .arg(qualified)
        .arg(detail.raw.clone())
        .at(at);
    d.where_clause = detail.where_clause.clone();
    Some(d)
}

pub fn bad_class_file(model: &Model, class: ClassId, at: Span) -> Option<Diagnostic> {
    if !matches!(model.source(class), merapi_model::ClassSource::ClassPath(_)) {
        let path = model.bad_source(class)?;
        let (simple, qualified) = class_file_names(model, class);
        return Some(
            Diagnostic::error(messages::CANT_ACCESS_BAD_SOURCE_FILE)
                .arg(simple)
                .arg(merapi_diag::display_path(&path))
                .arg(format!("file does not contain class {qualified}"))
                .arg(qualified.clone())
                .arg(format!(
                    "(compiler.misc.file.doesnt.contain.class: {qualified})"
                ))
                .at(at),
        );
    }
    let error = model.complete(class).err()?;
    bad_class_file_with(model, class, at, &error)
}

pub fn bad_class_file_fresh(model: &Model, class: ClassId, at: Span) -> Option<Diagnostic> {
    if let Some(d) = bad_class_file(model, class, at) {
        return Some(d);
    }
    let error = model
        .fresh_version_error(class)
        .or_else(|| model.completion_error(class))?;
    bad_class_file_with(model, class, at, &error)
}

pub fn primitive_of(kind: merapi_syntax::SyntaxKind) -> Option<PrimitiveType> {
    Some(match kind {
        BOOLEAN_KW => PrimitiveType::Boolean,
        BYTE_KW => PrimitiveType::Byte,
        CHAR_KW => PrimitiveType::Char,
        SHORT_KW => PrimitiveType::Short,
        INT_KW => PrimitiveType::Int,
        LONG_KW => PrimitiveType::Long,
        FLOAT_KW => PrimitiveType::Float,
        DOUBLE_KW => PrimitiveType::Double,
        _ => return None,
    })
}

fn same_generic_args(
    cx: &dyn TypeContext,
    object: ClassId,
    vars1: &[TypeVarId],
    params1: &[Type],
    vars2: &[TypeVarId],
    params2: &[Type],
) -> bool {
    if vars1.is_empty() || vars1.len() != vars2.len() {
        return false;
    }
    let bounds_match = vars1.iter().zip(vars2).all(|(a, b)| {
        let (Some(ia), Some(ib)) = (cx.type_var(*a), cx.type_var(*b)) else {
            return false;
        };
        let ba: Vec<&Type> = ia.bounds().collect();
        let bb: Vec<Type> = ib.bounds().map(|t| rename_vars(t, vars2, vars1)).collect();
        ba.len() == bb.len()
            && bb
                .iter()
                .all(|t| ba.iter().any(|a| equivalent_type(a, t, object)))
    });
    bounds_match
        && params1
            .iter()
            .zip(params2)
            .all(|(a, b)| equivalent_type(a, &rename_vars(b, vars2, vars1), object))
}

fn shared_type_params(
    info: MethodInfo,
    original: &[TypeVarId],
    vars: &mut Vec<TypeVarInfo>,
    mark: usize,
    owner: MethodId,
    object: ClassId,
) -> MethodInfo {
    let own: Vec<TypeVarId> = info.type_params.to_vec();
    let same_defs = !own.is_empty()
        && own.len() == original.len()
        && own.iter().zip(original).all(|(a, b)| {
            let ia = &vars[a.index as usize];
            let ib = &vars[b.index as usize];
            if ia.name != ib.name
                || ia.requires_identity != ib.requires_identity
                || ia.bound_diagnosed != ib.bound_diagnosed
                || ia.no_first_bound != ib.no_first_bound
                || ia.missing_first_bound != ib.missing_first_bound
            {
                return false;
            }
            let ba: Vec<&Type> = ia.bounds().collect();
            let bb: Vec<Type> = ib
                .bounds()
                .map(|t| rename_vars(t, original, &own))
                .collect();
            ba.len() == bb.len()
                && bb
                    .iter()
                    .all(|t| ba.iter().any(|a| equivalent_type(a, t, object)))
        });
    if !same_defs {
        for v in &mut vars[mark..] {
            v.owner = TypeVarOwner::Method(owner);
        }
        return info;
    }
    vars.truncate(mark);
    let rename = |t: &Type| rename_vars(t, &own, original);
    MethodInfo {
        type_params: original.into(),
        params: info.params.iter().map(rename).collect(),
        ret: rename(&info.ret),
        throws: info.throws.iter().map(rename).collect(),
        ..info
    }
}

fn equivalent_type(a: &Type, b: &Type, object: ClassId) -> bool {
    match (a, b) {
        (Type::Class(x), Type::Class(y)) => {
            x.class == y.class
                && x.args.len() == y.args.len()
                && x.args
                    .iter()
                    .zip(y.args.iter())
                    .all(|(p, q)| equivalent_type(p, q, object))
                && match (&x.outer, &y.outer) {
                    (Some(p), Some(q)) => equivalent_type(p, q, object),
                    (None, None) => true,
                    _ => false,
                }
        }
        (Type::Array(x), Type::Array(y)) => equivalent_type(x, y, object),
        (Type::Wildcard(x), Type::Wildcard(y)) => {
            let unbounded = |w: &merapi_model::Wildcard| match w {
                merapi_model::Wildcard::Unbounded => true,
                merapi_model::Wildcard::Extends(Type::Class(c)) => {
                    c.class == object && c.args.is_empty()
                }
                _ => false,
            };
            match (&**x, &**y) {
                _ if unbounded(x) || unbounded(y) => unbounded(x) && unbounded(y),
                (merapi_model::Wildcard::Extends(p), merapi_model::Wildcard::Extends(q))
                | (merapi_model::Wildcard::Super(p), merapi_model::Wildcard::Super(q)) => {
                    equivalent_type(p, q, object)
                }
                _ => false,
            }
        }
        _ => a == b,
    }
}

fn rename_vars(t: &Type, from: &[TypeVarId], to: &[TypeVarId]) -> Type {
    match t {
        Type::TypeVar(v) => match from.iter().position(|f| f == v) {
            Some(i) => Type::TypeVar(to[i]),
            None => t.clone(),
        },
        Type::Class(c) => Type::Class(std::sync::Arc::new(merapi_model::ClassType {
            class: c.class,
            args: c.args.iter().map(|a| rename_vars(a, from, to)).collect(),
            outer: c.outer.as_ref().map(|o| rename_vars(o, from, to)),
            union: false,
        })),
        Type::Array(e) => Type::Array(std::sync::Arc::new(rename_vars(e, from, to))),
        Type::Wildcard(w) => Type::Wildcard(std::sync::Arc::new(match &**w {
            merapi_model::Wildcard::Unbounded => merapi_model::Wildcard::Unbounded,
            merapi_model::Wildcard::Extends(b) => {
                merapi_model::Wildcard::Extends(rename_vars(b, from, to))
            }
            merapi_model::Wildcard::Super(b) => {
                merapi_model::Wildcard::Super(rename_vars(b, from, to))
            }
        })),
        _ => t.clone(),
    }
}

fn internal_annotation(
    model: &Model,
    scope: &TypeScope<'_>,
    a: &ast::Annotation,
    simple: &str,
) -> bool {
    let Some(n) = a.name() else {
        return false;
    };
    let mut segments = n.segments();
    let first = segments.next();
    let first = first.as_ref().map(|t| t.text());
    let (second, third) = (segments.next(), segments.next());
    let rest = (
        second.as_ref().map(|t| t.text()),
        third.as_ref().map(|t| t.text()),
    );
    if segments.next().is_some() {
        return false;
    }
    if first == Some("jdk") && rest == (Some("internal"), Some(simple)) {
        return true;
    }
    first == Some(simple)
        && rest == (None, None)
        && matches!(
            scope.lookup_type_in_scope(simple, a.syntax()),
            Lookup::Found(c) if model
                .class_name(c)
                .as_str()
                .strip_prefix("jdk/internal/")
                .is_some_and(|rest| rest == simple)
        )
}

impl Sources {
    pub(crate) fn class_erroneous(&self, index: usize) -> bool {
        self.cycles
            .get()
            .and_then(|cycles| cycles.erroneous.get(index).copied())
            .unwrap_or(false)
    }

    pub(crate) fn class_is_cyclic(&self, class: ClassId) -> bool {
        let Some(index) = self.class_index(class) else {
            return false;
        };
        self.cycles.get().is_some_and(|cycles| {
            cycles.cyclic.get(index).copied().unwrap_or(false)
                || cycles.bad_supertype.get(index).copied().unwrap_or(false)
                || cycles.erroneous.get(index).copied().unwrap_or(false)
        })
    }
}
