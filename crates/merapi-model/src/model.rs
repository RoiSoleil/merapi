use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use merapi_jimage::Platform;
use merapi_span::Symbol;
use parking_lot::RwLock;
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::access::{AccessKind, AccessRestriction, AccessRules, SearchEntry, SearchKind};
use crate::arena::AppendVec;
use crate::classpath::{Directory, Entry, SourceArchive};
use crate::error::{Error, ErrorKind, Result};
use crate::flags::Flags;
use crate::ids::{ClassId, FieldId, MethodId, ModuleId, PackageId, TypeVarId};
use crate::modules::{self, Found, ModuleOptions};
use crate::reader;
use crate::symbols::{ClassInfo, FieldInfo, MethodInfo, ModuleInfo, Nesting};
use crate::types::{ClassType, PrimitiveType, Type, TypeContext, TypeVarInfo};

pub trait SourceCompleter: Send + Sync {
    fn complete(&self, model: &Model, class: ClassId) -> Result<ClassInfo>;

    fn simple_name(&self) -> Option<Symbol> {
        None
    }

    fn member_of(&self) -> Option<ClassId> {
        None
    }

    fn busy(&self) -> bool {
        false
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingOwner {
    pub flat: Symbol,
    pub full: String,
    pub simple: String,
    pub bad_source: Option<PathBuf>,
}

#[derive(Clone)]
pub enum ClassSource {
    Platform,
    ClassPath(u32),
    Bytes(Arc<[u8]>),
    Source(Arc<dyn SourceCompleter>),
    Missing,
}

impl std::fmt::Debug for ClassSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClassSource::Platform => f.write_str("Platform"),
            ClassSource::ClassPath(i) => write!(f, "ClassPath({i})"),
            ClassSource::Bytes(b) => write!(f, "Bytes({} bytes)", b.len()),
            ClassSource::Source(_) => f.write_str("Source"),
            ClassSource::Missing => f.write_str("Missing"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModuleKind {
    Unnamed,
    Platform,
    Source,
    Binary,
    Automatic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackageAccess {
    DoesNotRead(ModuleId),
    NotExported(ModuleId),
    NotExportedTo(ModuleId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupertypeProblem {
    Cycle(ClassId),
    Bad(ClassId),
}

#[derive(Default)]
pub struct ModelOptions {
    pub platform: Option<Platform>,
    pub class_path: Vec<PathBuf>,
    pub platform_after: usize,
    pub platform_replaced: bool,
    pub user_paths_first: bool,
    pub user_class_entries: Option<usize>,
    pub modules: ModuleOptions,
    pub multi_release: Option<u32>,
    pub target: Option<u32>,
    pub member_annotations: bool,
    pub type_annotations: bool,
    pub unnamed_reads_module_path: bool,
    pub ecj_class_reader: bool,
    pub warn_on_illegal_utf8: bool,
    pub raw_utf8_names: bool,
    pub search_path: Vec<SearchEntry>,
}

enum SearchSources {
    Directory(Arc<Directory>),
    Archive(SourceArchive),
}

struct Search {
    class: Option<u32>,
    sources: Option<SearchSources>,
    platform: bool,
    rules: Option<AccessRules>,
}

struct ModuleEntry {
    name: Symbol,
    kind: ModuleKind,
    info: OnceLock<Result<Option<ModuleInfo>>>,
    reads: OnceLock<Box<[ModuleId]>>,
    entry: Option<u32>,
    source_dirs: Vec<Entry>,
    patch: Vec<u32>,
    output: Option<Arc<Directory>>,
    system: bool,
}

impl ModuleEntry {
    fn new(name: Symbol, kind: ModuleKind) -> ModuleEntry {
        ModuleEntry {
            name,
            kind,
            info: OnceLock::new(),
            reads: OnceLock::new(),
            entry: None,
            source_dirs: Vec::new(),
            patch: Vec::new(),
            output: None,
            system: false,
        }
    }
}

struct ModuleTable {
    entries: Box<[ModuleEntry]>,
    by_name: FxHashMap<Symbol, ModuleId>,
    local_packages: FxHashMap<Symbol, Vec<ModuleId>>,
}

#[derive(Default)]
pub struct ModuleGraph {
    pub modules: FxHashSet<ModuleId>,
    pub missing: Vec<Symbol>,
    pub observable: Option<FxHashSet<ModuleId>>,
}

struct BinaryModule {
    name: Symbol,
    info: Option<ModuleInfo>,
    entry: u32,
    system: bool,
    explicit: bool,
}

struct Patch {
    module: Symbol,
    entries: Vec<u32>,
    dirs: Vec<PathBuf>,
}

struct PackageEntry {
    name: Symbol,
    module: ModuleId,
    classes: OnceLock<Box<[Symbol]>>,
}

const CLASS_SET_WORDS: usize = 4096;

struct ClassSet(Box<[AtomicU64; CLASS_SET_WORDS]>);

impl ClassSet {
    fn new() -> ClassSet {
        ClassSet(Box::new([const { AtomicU64::new(0) }; CLASS_SET_WORDS]))
    }

    #[inline(always)]
    fn contains(&self, class: ClassId) -> bool {
        self.0
            .get((class.0 / u64::BITS) as usize)
            .is_some_and(|word| word.load(Ordering::Relaxed) & (1 << (class.0 % u64::BITS)) != 0)
    }

    fn insert(&self, class: ClassId) {
        if let Some(word) = self.0.get((class.0 / u64::BITS) as usize) {
            word.fetch_or(1 << (class.0 % u64::BITS), Ordering::Relaxed);
        }
    }
}

pub(crate) enum Peeked {
    Missing,
    Platform,
    ClassPath(u32),
    Bytes(Arc<[u8]>),
    Source,
}

impl Peeked {
    fn of(source: &ClassSource) -> Peeked {
        match source {
            ClassSource::Missing => Peeked::Missing,
            ClassSource::Platform => Peeked::Platform,
            ClassSource::ClassPath(i) => Peeked::ClassPath(*i),
            ClassSource::Bytes(bytes) => Peeked::Bytes(bytes.clone()),
            ClassSource::Source(_) => Peeked::Source,
        }
    }
}

struct ClassEntry {
    name: Symbol,
    module: ModuleId,
    package: PackageId,
    located: OnceLock<ClassSource>,
    located_info: OnceLock<Result<ClassInfo>>,
    defined: OnceLock<ClassSource>,
    defined_info: OnceLock<Result<ClassInfo>>,
    completing: parking_lot::Mutex<()>,
    formals: OnceLock<Arc<[Type]>>,
    declared: OnceLock<Type>,
    first_read: std::sync::atomic::AtomicU64,
    newer: std::sync::atomic::AtomicU8,
    noted: std::sync::atomic::AtomicBool,
    replay_outer: std::sync::atomic::AtomicU8,
}

impl ClassEntry {
    fn new(name: Symbol, module: ModuleId, package: PackageId) -> ClassEntry {
        ClassEntry {
            name,
            module,
            package,
            located: OnceLock::new(),
            located_info: OnceLock::new(),
            defined: OnceLock::new(),
            defined_info: OnceLock::new(),
            completing: parking_lot::Mutex::new(()),
            formals: OnceLock::new(),
            declared: OnceLock::new(),
            first_read: std::sync::atomic::AtomicU64::new(u64::MAX),
            newer: std::sync::atomic::AtomicU8::new(0),
            noted: std::sync::atomic::AtomicBool::new(false),
            replay_outer: std::sync::atomic::AtomicU8::new(0),
        }
    }

    fn info_cell(&self) -> &OnceLock<Result<ClassInfo>> {
        if self.defined.get().is_some() {
            &self.defined_info
        } else {
            &self.located_info
        }
    }
}

static NEXT_MODEL_ID: AtomicU64 = AtomicU64::new(0);

struct CompletionGuard {
    key: (u64, ClassId),
}

impl Drop for CompletionGuard {
    fn drop(&mut self) {
        let _ = COMPLETING.try_with(|c| {
            let mut c = c.borrow_mut();
            if let Some(pos) = c.iter().rposition(|k| *k == self.key) {
                c.remove(pos);
            }
        });
    }
}

type MethodsNamedCache = FxHashMap<(ClassId, Symbol), Arc<[MethodId]>>;

type OwnerRefs = FxHashMap<(Option<ModuleId>, Symbol), (u32, ClassId)>;

pub struct Model {
    id: u64,
    platform: Option<Platform>,
    modular: bool,
    platform_after: usize,
    platform_replaced: bool,
    class_path: Vec<Entry>,
    unnamed_entries: usize,
    bad_class_path: Vec<(PathBuf, Error)>,
    module_options: ModuleOptions,
    target: Option<u32>,
    module_path_errors: Vec<modules::ModulePathError>,
    deferred_module_errors: Vec<modules::DeferredModuleError>,
    binary_modules: Vec<BinaryModule>,
    source_outputs: Vec<(Symbol, u32)>,
    patches: Vec<Patch>,
    modules: OnceLock<ModuleTable>,
    graph: OnceLock<ModuleGraph>,
    packages: AppendVec<PackageEntry>,
    package_ids: RwLock<FxHashMap<(ModuleId, Symbol), PackageId>>,
    visible: RwLock<FxHashMap<(ModuleId, Symbol), PackageId>>,
    package_modules: RwLock<FxHashMap<Symbol, Arc<[ModuleId]>>>,
    output_owners: RwLock<FxHashMap<Symbol, Arc<[ModuleId]>>>,
    output_modules: OnceLock<Box<[ModuleId]>>,
    abstract_enums: RwLock<FxHashSet<ClassId>>,
    pub(crate) methods_named_cache: RwLock<MethodsNamedCache>,
    pub(crate) supertype_closures: RwLock<FxHashMap<ClassId, Arc<[ClassId]>>>,
    pub(crate) superclass_chains: RwLock<FxHashMap<ClassId, Arc<[ClassId]>>>,
    hidden_packages: RwLock<FxHashMap<Symbol, bool>>,
    platform_packages: OnceLock<Box<[Symbol]>>,
    symbol_file_ignored: bool,
    classes: AppendVec<ClassEntry>,
    complete_hierarchies: ClassSet,
    complete_headers: ClassSet,
    unreported_classes: ClassSet,
    found_classes: ClassSet,
    synthetic_type_vars: AppendVec<OnceLock<TypeVarInfo>>,
    class_ids: RwLock<FxHashMap<(ModuleId, Symbol), ClassId>>,
    class_refs: RwLock<FxHashMap<(ModuleId, Symbol), ClassId>>,
    owner_refs: RwLock<OwnerRefs>,
    definitions: AtomicU32,
    object: OnceLock<ClassId>,
    source_dirs: Vec<Entry>,
    prefer_source: bool,
    user_paths_first: bool,
    user_class_entries: usize,
    explicit_source_path: bool,
    multi_release: Option<u32>,
    known_file_names: FxHashSet<String>,
    requested_sources: RwLock<FxHashMap<Symbol, Vec<PathBuf>>>,
    search: Vec<Search>,
    owner_sources: parking_lot::Mutex<Vec<(Symbol, PathBuf)>>,
    unresolvable_sources: FxHashSet<Symbol>,
    bad_sources: parking_lot::RwLock<FxHashMap<(ModuleId, Symbol), PathBuf>>,
    has_bad_sources: std::sync::atomic::AtomicBool,
    enum_citations: parking_lot::Mutex<FxHashMap<Symbol, bool>>,
    classfile_lint: std::sync::atomic::AtomicU8,
    read_phase: std::sync::atomic::AtomicU64,
    max_class_major: std::sync::atomic::AtomicU16,
    newer_classfiles: parking_lot::Mutex<NewerClassfiles>,
    bad_supertypes: parking_lot::Mutex<FxHashMap<ClassId, Option<ClassId>>>,
    acyclic: parking_lot::Mutex<FxHashSet<ClassId>>,
    erroneous_triggers: parking_lot::Mutex<FxHashMap<ClassId, usize>>,
    has_erroneous: std::sync::atomic::AtomicBool,
    has_newer: std::sync::atomic::AtomicBool,
    track_reads: std::sync::atomic::AtomicBool,
    reads_tracked: std::sync::atomic::AtomicBool,
    nested_reads: RwLock<FxHashMap<ClassId, Arc<[ClassId]>>>,
    cited_sources: RwLock<FxHashMap<ClassId, Arc<[ClassId]>>>,
    fail_complete: Vec<String>,
    member_annotations: bool,
    type_annotations: bool,
    unnamed_reads_module_path: bool,
    ecj_class_reader: bool,
    warn_on_illegal_utf8: bool,
    raw_utf8_names: bool,
    pub(crate) classfile_notes: parking_lot::Mutex<Vec<crate::classfile_lint::Record>>,
    pub(crate) cited_classes: parking_lot::Mutex<crate::classfile_lint::CitedClasses>,
    pub(crate) cited_enums: parking_lot::Mutex<Vec<crate::classfile_lint::CitedEnums>>,
    preview_classfiles: parking_lot::Mutex<Vec<(ClassId, PathBuf, u16)>>,
    utf8_warnings: parking_lot::Mutex<Vec<(PathBuf, usize)>>,
    recovered_modules: parking_lot::Mutex<FxHashSet<ModuleId>>,
}

const SYNTHETIC_TYPE_VAR_BASE: u32 = 1 << 31;

const SPECULATED_READ: u64 = u64::MAX - 1;
const LATE_READ: u64 = u64::MAX - 2;

const NEWER_CLASS: u8 = 1;
const READS_NEWER: u8 = 2;

#[derive(Default)]
struct NewerClassfiles {
    seq: u64,
    found: Vec<NewerClassfile>,
    index: FxHashMap<ClassId, usize>,
    linked: FxHashSet<(ClassId, ClassId)>,
    deps: FxHashMap<ClassId, Vec<ClassId>>,
}

struct NewerClassfile {
    class: ClassId,
    path: PathBuf,
    major: u16,
    seq: u64,
    reported: bool,
}

thread_local! {
    static COMPLETING: RefCell<Vec<(u64, ClassId)>> = const { RefCell::new(Vec::new()) };
    static BUSY: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static TRANSIENT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static SPECULATION: std::cell::Cell<Speculation> = const { std::cell::Cell::new(Speculation::Off) };
    static READ: std::cell::Cell<(u64, Option<merapi_span::FileId>)> = const { std::cell::Cell::new((u64::MAX, None)) };
}

fn read_at() -> u64 {
    READ.with(|r| r.get().0)
}

#[must_use]
pub struct ReadUnit {
    at: u64,
    file: Option<merapi_span::FileId>,
}

impl ReadUnit {
    fn saved() -> ReadUnit {
        let (at, file) = READ.with(|r| r.get());
        ReadUnit { at, file }
    }

    pub fn enter(model: &Model, unit: usize, file: merapi_span::FileId) -> ReadUnit {
        let saved = ReadUnit::saved();
        if model.tracks_reads() {
            READ.with(|r| r.set(((unit as u64 + 1) << 32, Some(file))));
        }
        saved
    }

    pub fn enter_phase(model: &Model, phase: u32, index: usize) -> ReadUnit {
        let saved = ReadUnit::saved();
        if model.tracks_reads() {
            READ.with(|r| r.set(((index as u64) << 4 | u64::from(phase), None)));
        }
        saved
    }

    pub fn frozen() -> ReadUnit {
        let saved = ReadUnit::saved();
        READ.with(|r| r.set((saved.at, None)));
        saved
    }

    pub fn enter_at(model: &Model, key: u64, file: merapi_span::FileId) -> ReadUnit {
        let saved = ReadUnit::saved();
        if model.tracks_reads() {
            READ.with(|r| r.set((key, Some(file))));
        }
        saved
    }
}

impl Drop for ReadUnit {
    fn drop(&mut self) {
        READ.with(|r| r.set((self.at, self.file)));
    }
}

pub fn set_read_pos(file: merapi_span::FileId, pos: u32) {
    READ.with(|r| {
        let (at, current) = r.get();
        if current == Some(file) && u64::from(pos) > at & 0xffff_ffff {
            r.set((at & !0xffff_ffff | u64::from(pos), current));
        }
    });
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Speculation {
    Off,
    On,
    Aborted,
}

pub fn speculation_aborted() -> bool {
    SPECULATION.with(|s| s.get() == Speculation::Aborted)
}

pub fn transient_failures() -> u64 {
    TRANSIENT.with(|t| t.get())
}

fn note_transient_failure() {
    TRANSIENT.with(|t| t.set(t.get() + 1));
}

fn split_package(internal: &str) -> &str {
    internal.rfind('/').map_or("", |slash| &internal[..slash])
}

fn cites_enum(bytes: &[u8], class: &[u8]) -> bool {
    let short =
        |at: usize| Some(usize::from(*bytes.get(at)?) << 8 | usize::from(*bytes.get(at + 1)?));
    let mut cited = Vec::new();
    let mut at = 10;
    let mut index = 1;
    let Some(count) = short(8) else {
        return false;
    };
    while index < count {
        let Some(&tag) = bytes.get(at) else {
            return true;
        };
        let size = match tag {
            1 => {
                let Some(length) = short(at + 1) else {
                    return true;
                };
                let text = bytes.get(at + 3..at + 3 + length).unwrap_or(&[]);
                let rest = text.strip_prefix(class).and_then(|r| r.first());
                if matches!(rest, Some(b';' | b'$')) {
                    let [high, low] = (index as u16).to_be_bytes();
                    cited.push([b'e', high, low]);
                }
                3 + length
            }
            7 | 8 | 16 | 19 | 20 => 3,
            15 => 4,
            5 | 6 => {
                index += 1;
                9
            }
            _ => 5,
        };
        at += size;
        index += 1;
    }
    let rest = bytes.get(at..).unwrap_or(&[]);
    !cited.is_empty() && rest.windows(3).any(|w| cited.iter().any(|c| c == w))
}

impl Model {
    pub fn close_class_path(&mut self) {
        self.class_path = Vec::new();
    }

    pub fn new(options: ModelOptions) -> Result<Model> {
        let mut class_path = Vec::new();
        let mut bad_class_path = Vec::new();
        let paths: Vec<(&PathBuf, Option<u32>)> = match options.search_path.is_empty() {
            true => {
                let paths = options.class_path.iter();
                paths.map(|path| (path, options.multi_release)).collect()
            }
            false => {
                let entries = options.search_path.iter();
                let classes = entries.filter_map(|entry| match entry.kind {
                    SearchKind::Classes => Some((&entry.path, options.multi_release)),
                    SearchKind::LinkedClasses => Some((&entry.path, None)),
                    SearchKind::Platform | SearchKind::Sources => None,
                });
                classes.collect()
            }
        };
        let opened: Vec<_> = paths
            .par_iter()
            .map(
                |(path, release)| match options.ecj_class_reader && modules::is_jmod(path, true) {
                    true if path.is_file() => Entry::open_jmod(path).map(Some),
                    _ => Entry::open(path, *release),
                },
            )
            .collect();
        let platform_after_paths = options.platform_after;
        let user_class_entries_paths = options.user_class_entries;
        let mut platform_after = 0usize;
        let mut user_class_entries = if user_class_entries_paths.is_some() {
            0
        } else {
            usize::MAX
        };
        let mut indexes = Vec::with_capacity(opened.len());
        for (path_index, ((path, _), opened)) in paths.iter().zip(opened).enumerate() {
            indexes.push(match opened {
                Ok(Some(entry)) => {
                    class_path.push(entry);
                    if path_index < platform_after_paths {
                        platform_after += 1;
                    }
                    if let Some(bound) = user_class_entries_paths
                        && path_index < bound
                    {
                        user_class_entries += 1;
                    }
                    Some(class_path.len() as u32 - 1)
                }
                Ok(None) => None,
                Err(e) => {
                    bad_class_path.push((path.to_path_buf(), e));
                    None
                }
            });
        }
        let mut indexes = indexes.into_iter();
        let search = options.search_path.iter().map(|entry| {
            let class = match entry.kind {
                SearchKind::Classes | SearchKind::LinkedClasses => indexes.next().flatten(),
                SearchKind::Platform | SearchKind::Sources => None,
            };
            let sources = match class.map(|i| &class_path[i as usize]) {
                Some(Entry::Directory(dir)) => Some(SearchSources::Directory(dir.clone())),
                Some(Entry::Jar(_)) => None,
                None if entry.kind != SearchKind::Sources => None,
                None if entry.path.is_dir() => {
                    Some(SearchSources::Directory(Directory::new(entry.path.clone())))
                }
                None => SourceArchive::open(&entry.path, ".java").map(SearchSources::Archive),
            };
            Search {
                class,
                sources,
                platform: entry.kind == SearchKind::Platform,
                rules: entry.rules.clone(),
            }
        });
        let search = search.collect();
        let modular = options
            .platform
            .as_ref()
            .map_or(options.modules.no_system, Platform::is_modular);
        let unnamed_entries = class_path.len();
        let mut binary_modules = Vec::new();
        let mut patches = Vec::new();
        let mut module_path_errors = Vec::new();
        let mut deferred_module_errors = Vec::new();
        let mut source_outputs = Vec::new();
        if modular {
            let paths = [
                (&options.modules.upgrade_module_path, true),
                (&options.modules.module_path, false),
            ];
            for (path, system) in paths {
                for found in modules::scan_module_path(
                    path,
                    options.multi_release,
                    options.ecj_class_reader,
                    system,
                    &mut module_path_errors,
                ) {
                    let (name, info, entry, explicit) = match found {
                        Found::Explicit { info, entry } => (info.name, Some(info), entry, true),
                        Found::Automatic { name, entry } => {
                            (Symbol::intern(&name), None, entry, false)
                        }
                        Found::Invalid { name, error, entry } => {
                            deferred_module_errors.push(modules::DeferredModuleError {
                                module: name.clone(),
                                error,
                                system,
                            });
                            (Symbol::intern(&name), None, entry, true)
                        }
                    };
                    binary_modules.push(BinaryModule {
                        name,
                        info,
                        entry: class_path.len() as u32,
                        system,
                        explicit,
                    });
                    class_path.push(entry);
                }
            }
            for source in &options.modules.source_modules {
                let output = source.output.as_deref().filter(|d| d.is_dir());
                if let Some(dir) = output
                    && let Ok(Some(entry)) = Entry::open(dir, options.multi_release)
                {
                    source_outputs.push((Symbol::intern(&source.name), class_path.len() as u32));
                    class_path.push(entry);
                }
            }
            let patch_output = options
                .modules
                .patch_roots
                .first()
                .zip(options.modules.patch_output.as_ref());
            for (module, paths) in &options.modules.patch {
                let mut entries = Vec::new();
                if let Some((_, dir)) = patch_output.filter(|&(root, _)| root == module)
                    && let Ok(Some(entry)) = Entry::open(dir, options.multi_release)
                {
                    entries.push(class_path.len() as u32);
                    class_path.push(entry);
                }
                for path in paths {
                    if let Ok(Some(entry)) = Entry::open(path, options.multi_release) {
                        entries.push(class_path.len() as u32);
                        class_path.push(entry);
                    }
                }
                patches.push(Patch {
                    module: Symbol::intern(module),
                    entries,
                    dirs: paths.iter().filter(|p| p.is_dir()).cloned().collect(),
                });
            }
        }
        Ok(Model {
            id: NEXT_MODEL_ID.fetch_add(1, Ordering::Relaxed),
            platform: options.platform,
            modular,
            platform_after,
            platform_replaced: options.platform_replaced,
            class_path,
            unnamed_entries,
            bad_class_path,
            module_options: options.modules,
            target: options.target,
            module_path_errors,
            deferred_module_errors,
            binary_modules,
            source_outputs,
            patches,
            modules: OnceLock::new(),
            graph: OnceLock::new(),
            packages: AppendVec::new(),
            package_ids: RwLock::new(FxHashMap::default()),
            visible: RwLock::new(FxHashMap::default()),
            package_modules: RwLock::new(FxHashMap::default()),
            output_owners: RwLock::new(FxHashMap::default()),
            output_modules: OnceLock::new(),
            abstract_enums: RwLock::default(),
            methods_named_cache: RwLock::new(FxHashMap::default()),
            supertype_closures: RwLock::new(FxHashMap::default()),
            superclass_chains: RwLock::new(FxHashMap::default()),
            hidden_packages: RwLock::new(FxHashMap::default()),
            platform_packages: OnceLock::new(),
            symbol_file_ignored: false,
            classes: AppendVec::new(),
            complete_hierarchies: ClassSet::new(),
            complete_headers: ClassSet::new(),
            unreported_classes: ClassSet::new(),
            found_classes: ClassSet::new(),
            synthetic_type_vars: AppendVec::new(),
            class_ids: RwLock::new(FxHashMap::default()),
            class_refs: RwLock::new(FxHashMap::default()),
            owner_refs: RwLock::new(FxHashMap::default()),
            definitions: AtomicU32::new(0),
            object: OnceLock::new(),
            source_dirs: Vec::new(),
            prefer_source: false,
            user_paths_first: options.user_paths_first,
            user_class_entries,
            explicit_source_path: false,
            multi_release: options.multi_release,
            known_file_names: FxHashSet::default(),
            requested_sources: RwLock::new(FxHashMap::default()),
            search,
            owner_sources: parking_lot::Mutex::new(Vec::new()),
            unresolvable_sources: FxHashSet::default(),
            bad_sources: parking_lot::RwLock::new(FxHashMap::default()),
            has_bad_sources: std::sync::atomic::AtomicBool::new(false),
            enum_citations: parking_lot::Mutex::new(FxHashMap::default()),
            classfile_lint: std::sync::atomic::AtomicU8::new(0),
            read_phase: std::sync::atomic::AtomicU64::new(0),
            max_class_major: std::sync::atomic::AtomicU16::new(0),
            newer_classfiles: parking_lot::Mutex::new(NewerClassfiles::default()),
            bad_supertypes: parking_lot::Mutex::new(FxHashMap::default()),
            acyclic: parking_lot::Mutex::new(FxHashSet::default()),
            erroneous_triggers: parking_lot::Mutex::new(FxHashMap::default()),
            has_erroneous: std::sync::atomic::AtomicBool::new(false),
            has_newer: std::sync::atomic::AtomicBool::new(false),
            track_reads: std::sync::atomic::AtomicBool::new(false),
            reads_tracked: std::sync::atomic::AtomicBool::new(false),
            nested_reads: RwLock::new(FxHashMap::default()),
            cited_sources: RwLock::new(FxHashMap::default()),
            fail_complete: Vec::new(),
            member_annotations: options.member_annotations,
            type_annotations: options.type_annotations,
            unnamed_reads_module_path: options.unnamed_reads_module_path,
            ecj_class_reader: options.ecj_class_reader,
            warn_on_illegal_utf8: options.warn_on_illegal_utf8,
            raw_utf8_names: options.raw_utf8_names,
            classfile_notes: parking_lot::Mutex::new(Vec::new()),
            cited_classes: Default::default(),
            cited_enums: Default::default(),
            preview_classfiles: parking_lot::Mutex::new(Vec::new()),
            utf8_warnings: parking_lot::Mutex::new(Vec::new()),
            recovered_modules: parking_lot::Mutex::new(FxHashSet::default()),
        })
    }

    pub fn disable_modules(&mut self) {
        self.modular = false;
    }

    pub fn ignore_symbol_file(&mut self) {
        self.symbol_file_ignored = true;
    }

    pub fn symbol_file_ignored(&self) -> bool {
        self.symbol_file_ignored
    }

    pub fn is_internal_platform_package(&self, package: Symbol) -> bool {
        if self.modular {
            return false;
        }
        let Some(platform) = self.platform.as_ref().filter(|p| p.is_modular()) else {
            return false;
        };
        if let Some(&hidden) = self.hidden_packages.read().get(&package) {
            return hidden;
        }
        let modules = platform
            .package_modules(package.as_str())
            .unwrap_or_default();
        let hidden = modules.first().is_some_and(|m| {
            m == "jdk.unsupported"
                || platform
                    .module_info(m)
                    .ok()
                    .flatten()
                    .and_then(|bytes| {
                        reader::read_module_info_with(
                            &bytes,
                            self.ecj_class_reader,
                            self.warn_on_illegal_utf8,
                            self.raw_utf8_names,
                        )
                        .0
                        .ok()
                    })
                    .is_some_and(|info| {
                        !info
                            .exports
                            .iter()
                            .any(|e| e.package == package && e.to.is_empty())
                    })
        });
        self.hidden_packages.write().insert(package, hidden);
        hidden
    }

    pub fn set_source_path(
        &mut self,
        source_path: Option<Vec<PathBuf>>,
        prefer_source: bool,
        archives: bool,
    ) {
        if !self.search.is_empty() {
            let sources = self.search.iter().filter_map(|e| match &e.sources {
                Some(SearchSources::Directory(dir)) => Some(Entry::Directory(dir.clone())),
                _ => None,
            });
            self.source_dirs = sources.collect();
            return;
        }
        self.explicit_source_path = source_path.is_some();
        self.source_dirs = match source_path {
            Some(dirs) => dirs
                .into_iter()
                .filter(|d| d.is_dir() || d.is_file())
                .map(|dir| Entry::source_root(dir, self.multi_release.filter(|_| archives)))
                .collect(),
            None => self
                .class_path
                .iter()
                .take(self.unnamed_entries)
                .filter(|e| e.has_sources() && (archives || matches!(e, Entry::Directory(_))))
                .cloned()
                .collect(),
        };
        self.prefer_source = prefer_source;
    }

    pub fn set_known_file_names(&mut self, files: &[PathBuf]) {
        let dirs: Vec<String> = self
            .class_path
            .iter()
            .filter_map(|e| match e {
                Entry::Directory(d) => Some(d),
                Entry::Jar(_) => None,
            })
            .chain(directories(&self.source_dirs))
            .filter_map(|d| std::fs::canonicalize(d.path()).ok())
            .map(|p| {
                let mut dir = p.to_string_lossy().replace('\\', "/");
                if !dir.ends_with('/') {
                    dir.push('/');
                }
                dir
            })
            .collect();
        for file in files {
            let Ok(path) = std::fs::canonicalize(file) else {
                continue;
            };
            let mut name = path.to_string_lossy().replace('\\', "/");
            if let Some(dot) = name.rfind('.') {
                name.truncate(dot);
            }
            let known = match dirs
                .iter()
                .filter(|d| name.starts_with(d.as_str()))
                .max_by_key(|d| d.len())
            {
                Some(dir) => name[dir.len()..].to_string(),
                None => name,
            };
            self.known_file_names.insert(known);
        }
    }

    pub fn requested_sources(&self) -> Vec<(Symbol, PathBuf)> {
        let mut out: Vec<(Symbol, PathBuf)> = self
            .requested_sources
            .read()
            .iter()
            .flat_map(|(name, paths)| paths.iter().map(|path| (*name, path.clone())))
            .collect();
        out.extend(self.owner_sources.lock().iter().cloned());
        out.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.as_str().cmp(b.0.as_str())));
        out.dedup();
        out
    }

    fn find_source(&self, internal: &str) -> Option<PathBuf> {
        if self.source_dirs.is_empty() || internal.is_empty() {
            return None;
        }
        crate::classpath::find_source(&self.source_dirs, internal)
    }

    fn ecj_source_wins(&self, source: &std::path::Path, class: Option<u32>, name: &str) -> bool {
        let Some(class) = class else {
            return true;
        };
        let entry = &self.class_path[class as usize];
        let modified = std::fs::metadata(source).and_then(|m| m.modified()).ok();
        matches!(entry, Entry::Directory(_))
            && modified.is_some_and(|s| entry.class_modified(name).is_some_and(|c| s > c))
    }

    fn source_wins(&self, class: Option<usize>, name: &str) -> bool {
        let Some(class) = class else {
            return true;
        };
        if self.prefer_source {
            return true;
        }
        if self.user_paths_first && class >= self.user_class_entries {
            return true;
        }
        let entry = &self.class_path[class];
        let Some(root) = self.source_dirs.iter().find(|r| r.source(name).is_some()) else {
            return false;
        };
        match (root.source_modified(name), entry.class_modified(name)) {
            (Some(s), Some(c)) if s == c => self.source_listed_first(root, class, name),
            (Some(s), Some(c)) => s > c,
            _ => false,
        }
    }

    fn source_listed_first(&self, root: &Entry, class: usize, name: &str) -> bool {
        if self.explicit_source_path {
            return false;
        }
        match self.class_path.iter().position(|e| e.same_root(root)) {
            Some(i) if i == class => root.lists_source_first(name),
            Some(i) => i < class,
            None => false,
        }
    }

    pub fn note_written(&self, path: &std::path::Path) {
        let Ok(path) = std::path::absolute(path) else {
            return;
        };
        let modules = self.modules.get().into_iter().flat_map(|table| {
            table
                .entries
                .iter()
                .flat_map(|m| directories(&m.source_dirs).chain(m.output.iter()))
        });
        let sources = match self.explicit_source_path || !self.search.is_empty() {
            true => directories(&self.source_dirs),
            false => directories(&[]),
        };
        for dir in directories(&self.class_path).chain(sources).chain(modules) {
            dir.wrote(&path);
        }
    }

    pub fn set_unresolvable_sources(&mut self, names: FxHashSet<Symbol>) {
        self.unresolvable_sources = names;
    }

    pub fn source_requested(&self, internal_name: &str) -> bool {
        let requested = self.requested_sources.read();
        if requested.is_empty() {
            return false;
        }
        let name = Symbol::intern(internal_name);
        !self.unresolvable_sources.contains(&name) && requested.contains_key(&name)
    }

    pub fn set_bad_sources(&self, bad: FxHashMap<(ModuleId, Symbol), PathBuf>) {
        self.has_bad_sources
            .store(!bad.is_empty(), Ordering::Release);
        *self.bad_sources.write() = bad;
    }

    pub fn bad_source(&self, class: ClassId) -> Option<PathBuf> {
        if !self.has_bad_sources.load(Ordering::Acquire) {
            return None;
        }
        let entry = self.class_entry(class);
        if entry.defined.get().is_some() {
            return None;
        }
        self.bad_sources
            .read()
            .get(&(entry.module, entry.name))
            .cloned()
    }

    pub fn bad_source_named(&self, module: ModuleId, name: &str) -> Option<PathBuf> {
        if !self.has_bad_sources.load(Ordering::Acquire) {
            return None;
        }
        self.bad_sources
            .read()
            .get(&(module, Symbol::intern(name)))
            .cloned()
    }

    pub fn has_bad_source_name(&self, name: &str) -> bool {
        if !self.has_bad_sources.load(Ordering::Acquire) {
            return false;
        }
        let name = Symbol::intern(name);
        self.bad_sources.read().keys().any(|(_, n)| *n == name)
    }

    pub fn request_source(&self, name: Symbol, path: PathBuf) {
        let mut requested = self.requested_sources.write();
        let paths = requested.entry(name).or_default();
        if !paths.contains(&path) {
            paths.push(path);
        }
    }

    pub fn module_path_errors(&self) -> &[modules::ModulePathError] {
        &self.module_path_errors
    }

    pub fn deferred_module_errors(&self) -> &[modules::DeferredModuleError] {
        &self.deferred_module_errors
    }

    pub fn take_preview_classfiles(&self) -> Vec<(PathBuf, u16)> {
        let mut found = std::mem::take(&mut *self.preview_classfiles.lock());
        found.sort_by_cached_key(|(class, path, _)| {
            (self.first_read(*class), path.with_extension(""))
        });
        let found = found.into_iter();
        found.map(|(_, path, major)| (path, major)).collect()
    }

    pub fn set_fail_complete(&mut self, names: Vec<String>) {
        self.fail_complete = names;
    }

    pub(crate) fn collect_member_annotations(&self) -> bool {
        self.member_annotations
    }

    pub(crate) fn ecj_class_reader(&self) -> bool {
        self.ecj_class_reader
    }

    pub(crate) fn warn_on_illegal_utf8(&self) -> bool {
        self.warn_on_illegal_utf8
    }

    pub(crate) fn raw_utf8_names(&self) -> bool {
        self.raw_utf8_names
    }

    pub(crate) fn note_utf8_warning(&self, class: ClassId, at: usize) {
        let name = self.class_name(class);
        let path = self.class_file_path(class).unwrap_or_else(|| {
            PathBuf::from(format!(
                "{}.class",
                name.as_str().rsplit('/').next().unwrap_or(name.as_str())
            ))
        });
        self.note_utf8_path_warning(path, at);
    }

    pub(crate) fn note_utf8_path_warning(&self, path: PathBuf, at: usize) {
        let mut warnings = self.utf8_warnings.lock();
        if !warnings.iter().any(|(p, a)| *p == path && *a == at) {
            warnings.push((path, at));
        }
    }

    pub fn take_utf8_warnings(&self) -> Vec<(PathBuf, usize)> {
        std::mem::take(&mut *self.utf8_warnings.lock())
    }

    pub(crate) fn collect_type_annotations(&self) -> bool {
        self.type_annotations
    }

    pub fn completion_fails(&self, class: ClassId) -> bool {
        self.fail_complete_error(class).is_some()
    }

    pub fn completion_error(&self, class: ClassId) -> Option<Error> {
        self.fail_complete_error(class)
    }

    fn fail_complete_selected(&self, class: ClassId) -> bool {
        if self.fail_complete.is_empty() {
            return false;
        }
        let name = self.class_name(class);
        let dotted = name.as_str().replace(['/', '$'], ".");
        self.fail_complete.iter().any(|n| n == &dotted)
    }

    fn synthesized_if_missing(&self, class: ClassId) -> Option<ClassInfo> {
        let name = self.class_name(class);
        let boxed = match name.as_str() {
            "java/lang/AutoCloseable"
            | "java/lang/Cloneable"
            | "java/io/Serializable"
            | "java/lang/invoke/LambdaMetafactory"
            | "java/lang/invoke/SerializedLambda"
            | "java/lang/invoke/StringConcatFactory" => None,
            "java/lang/Double" => {
                Some((Type::Primitive(PrimitiveType::Double), "doubleValue", "D"))
            }
            "java/lang/Float" => Some((Type::Primitive(PrimitiveType::Float), "floatValue", "F")),
            "java/lang/Void" => Some((Type::Void, "voidValue", "V")),
            _ => return None,
        };
        let mut flags = Flags::PUBLIC;
        let mut methods = Vec::new();
        match boxed {
            None => flags |= Flags::INTERFACE,
            Some((prim, unbox, desc)) => {
                let method =
                    |name: &str, descriptor: String, flags, params: Vec<Type>, ret| MethodInfo {
                        name: Symbol::intern(name),
                        descriptor: Symbol::intern(&descriptor),
                        flags,
                        type_params: Box::new([]),
                        parameters: params
                            .iter()
                            .map(|_| crate::symbols::ParameterInfo {
                                name: None,
                                flags: Flags(0),
                            })
                            .collect(),
                        params: params.into_boxed_slice(),
                        ret,
                        throws: Box::new([]),
                        generic_signature: false,
                        signature_throws: false,
                        identity_params: 0,
                        annotation_types: Box::new([]),
                        parameter_annotation_types: Box::new([]),
                        receiver_annotation_types: Box::new([]),
                    };
                methods.push(method(
                    "valueOf",
                    format!("({desc})L{};", name.as_str()),
                    Flags::PUBLIC | Flags::STATIC,
                    vec![prim.clone()],
                    Type::class(class),
                ));
                methods.push(method(
                    unbox,
                    format!("(){desc}"),
                    Flags::PUBLIC,
                    Vec::new(),
                    prim,
                ));
            }
        }
        let simple = name.as_str().rsplit('/').next().unwrap_or(name.as_str());
        Some(ClassInfo {
            name,
            module: self.class_module(class),
            package: self.class_package(class),
            major_version: 0,
            minor_version: 0,
            flags,
            simple_name: Symbol::intern(simple),
            nesting: Nesting::TopLevel,
            superclass: Some(Type::class(self.object_class())),
            interfaces: Box::new([]),
            type_params: Box::new([]),
            type_vars: Box::new([]),
            generic_signature: false,
            fields: Box::new([]),
            methods: methods.into_boxed_slice(),
            member_classes: Box::new([]),
            member_names: Box::new([]),
            enclosing_method: None,
            nest_host: None,
            nest_members: Box::new([]),
            permitted_subclasses: Box::new([]),
            record_components: Box::new([]),
            source_file: None,
            annotation_meta: Default::default(),
            annotation_types: Box::new([]),
            type_annos: None,
        })
    }

    fn fail_complete_error(&self, class: ClassId) -> Option<Error> {
        if !self.fail_complete_selected(class) || self.synthesized_if_missing(class).is_some() {
            return None;
        }
        let name = self.class_name(class);
        let mut error = Error::bad_class(
            name.as_str(),
            "user-selected completion failure by class name",
        );
        error.detail = Some(Box::new(crate::error::BadClassDetail {
            text: "user-selected completion failure by class name".to_string(),
            raw: "(compiler.misc.user.selected.completion.failure)".to_string(),
            where_clause: String::new(),
        }));
        Some(error)
    }

    pub fn set_max_class_major(&self, major: u16) {
        self.max_class_major.store(major, Ordering::Relaxed);
    }

    pub fn take_newer_classfiles(&self) -> Vec<(u64, PathBuf, u16)> {
        if !self.has_newer.load(Ordering::Relaxed) {
            return Vec::new();
        }
        let mut newer = self.newer_classfiles.lock();
        let mut taken = Vec::new();
        for found in &mut newer.found {
            let read = self
                .class_entry(found.class)
                .first_read
                .load(Ordering::Relaxed);
            let key = match read {
                SPECULATED_READ => continue,
                LATE_READ => u64::MAX,
                key => key,
            };
            if !found.reported {
                found.reported = true;
                taken.push((key, found.seq, found.path.clone(), found.major));
            }
        }
        taken.sort_by_cached_key(|found| (found.0, found.2.with_extension("")));
        taken
            .into_iter()
            .map(|(key, _, path, major)| (key, path, major))
            .collect()
    }

    fn touch_key(&self, first: u64) -> u64 {
        match read_at() {
            u64::MAX if first >= SPECULATED_READ => match self.read_phase.load(Ordering::Relaxed) {
                u64::MAX if first == SPECULATED_READ => LATE_READ,
                phase => phase,
            },
            at => at,
        }
    }

    fn lower_newer(&self, newer: &mut NewerClassfiles, class: ClassId, at: Option<u64>) {
        let first = &self.class_entry(class).first_read;
        let current = first.load(Ordering::Relaxed);
        let at = at.unwrap_or_else(|| self.touch_key(current));
        if at < current {
            first.store(at, Ordering::Relaxed);
            newer.seq += 1;
            if let Some(&i) = newer.index.get(&class) {
                let found = &mut newer.found[i];
                found.seq = newer.seq;
            }
        }
    }

    fn link_readers(&self, class: ClassId, flags: u8) {
        let readers: Vec<ClassId> = COMPLETING.with(|c| {
            c.borrow()
                .iter()
                .filter(|&&(id, reader)| id == self.id && reader != class)
                .map(|&(_, reader)| reader)
                .collect()
        });
        if readers.is_empty() {
            return;
        }
        let mut newer = self.newer_classfiles.lock();
        let mut read: Vec<ClassId> = if flags & READS_NEWER != 0 {
            newer.deps.get(&class).cloned().unwrap_or_default()
        } else {
            Vec::new()
        };
        if flags & NEWER_CLASS != 0 {
            read.push(class);
        }
        for reader in readers {
            for &dep in &read {
                if dep != reader && newer.linked.insert((reader, dep)) {
                    newer.deps.entry(reader).or_default().push(dep);
                }
            }
            self.class_entry(reader)
                .newer
                .fetch_or(READS_NEWER, Ordering::Relaxed);
        }
    }

    #[cold]
    #[inline(never)]
    fn record_read(&self, class: ClassId, entry: &ClassEntry) {
        let flags = entry.newer.load(Ordering::Relaxed);
        if flags != 0 {
            self.link_readers(class, flags);
        }
        let first = entry.first_read.load(Ordering::Relaxed);
        if flags == 0 && first == u64::MAX && self.classfile_lint.load(Ordering::Relaxed) == 0 {
            return;
        }
        if self.noting_key().is_none() {
            return;
        }
        if flags == 0 {
            let at = self.touch_key(first);
            if at < first {
                entry.first_read.fetch_min(at, Ordering::Relaxed);
            }
            return;
        }
        let mut newer = self.newer_classfiles.lock();
        if flags & NEWER_CLASS != 0 {
            self.lower_newer(&mut newer, class, None);
        } else {
            let at = self.touch_key(first);
            if at < first {
                entry.first_read.fetch_min(at, Ordering::Relaxed);
            }
        }
        if flags & READS_NEWER != 0 {
            let deps = newer.deps.get(&class).cloned().unwrap_or_default();
            for dep in deps {
                self.lower_newer(&mut newer, dep, None);
            }
        }
    }

    pub fn enable_read_tracking(&self) {
        self.track_reads.store(true, Ordering::Relaxed);
    }

    fn tracks_reads(&self) -> bool {
        self.track_reads.load(Ordering::Relaxed) || self.classfile_lint.load(Ordering::Relaxed) != 0
    }

    fn read_key(&self) -> u64 {
        match read_at() {
            u64::MAX => self.read_phase.load(Ordering::Relaxed),
            at => at,
        }
    }

    #[inline]
    pub(crate) fn current_read_key(&self) -> u64 {
        self.read_key().min(LATE_READ)
    }

    pub(crate) fn completes_headers(&self) -> bool {
        self.orders_reads() && self.read_phase.load(Ordering::Relaxed) != u64::MAX
    }

    pub(crate) fn noting_key(&self) -> Option<u64> {
        let speculating = SPECULATION.with(|s| s.get() != Speculation::Off);
        let noting = crate::reads::noting(speculating);
        noting.then(|| self.current_read_key())
    }

    pub fn supertype_problems(&self, root: ClassId, trigger: usize) -> Vec<SupertypeProblem> {
        let mut out = Vec::new();
        let mut stack: Vec<(ClassId, Vec<ClassId>, usize)> = Vec::new();
        let mut done: FxHashSet<ClassId> = FxHashSet::default();
        let mut claimed: FxHashSet<ClassId> = FxHashSet::default();
        let mut pending = Some(root);
        let bad = loop {
            if let Some(class) = pending.take() {
                if self.acyclic.lock().contains(&class) || done.contains(&class) {
                    continue;
                }
                if let Some(&known) = self.bad_supertypes.lock().get(&class) {
                    if known.is_some() {
                        break known;
                    }
                    continue;
                }
                if stack.iter().any(|(c, _, _)| *c == class) {
                    if claimed.insert(class) {
                        let supers: Vec<ClassId> = match self.complete(class) {
                            Ok(info) => info
                                .interfaces
                                .iter()
                                .filter_map(crate::Type::class_id)
                                .chain(info.superclass_id())
                                .collect(),
                            Err(_) => Vec::new(),
                        };
                        let mut acyclic = self.acyclic.lock();
                        if acyclic.insert(class) {
                            self.has_erroneous.store(true, Ordering::Release);
                            out.push(SupertypeProblem::Cycle(class));
                            acyclic.extend(supers.iter().copied());
                            let mut triggers = self.erroneous_triggers.lock();
                            triggers.entry(class).or_insert(trigger);
                            for sup in supers {
                                triggers.entry(sup).or_insert(trigger);
                            }
                        }
                    }
                    continue;
                }
                match self.supertype_step(class) {
                    Ok(next) => stack.push((class, next, 0)),
                    Err(found) => {
                        if let Some(bad) = found {
                            self.bad_supertypes.lock().insert(class, found);
                            break Some(bad);
                        }
                        done.insert(class);
                    }
                }
                continue;
            }
            let Some((class, next, i)) = stack.last_mut() else {
                break None;
            };
            match next.get(*i) {
                Some(&child) => {
                    *i += 1;
                    pending = Some(child);
                }
                None => {
                    let class = *class;
                    stack.pop();
                    done.insert(class);
                }
            }
        };
        if out.is_empty() {
            let mut cache = self.bad_supertypes.lock();
            cache.extend(done.into_iter().map(|c| (c, None)));
            cache.extend(stack.iter().map(|&(c, _, _)| (c, bad)));
        }
        out.extend(bad.map(SupertypeProblem::Bad));
        out
    }

    pub fn is_erroneous(&self, class: ClassId) -> bool {
        self.has_erroneous.load(Ordering::Acquire) && self.acyclic.lock().contains(&class)
    }

    pub fn erroneous_trigger(&self, class: ClassId) -> Option<usize> {
        self.erroneous_triggers.lock().get(&class).copied()
    }

    fn fresh_version_parts(&self, class: ClassId) -> Option<(u16, u16, u16)> {
        let max = self.max_class_major.load(Ordering::Relaxed);
        if max == 0 {
            return None;
        }
        let ClassSource::ClassPath(i) = self.source(class) else {
            return None;
        };
        let entry = self.class_entry(class);
        let Ok(Some(bytes)) = self.class_path[*i as usize].read(entry.name.as_str()) else {
            return None;
        };
        if bytes.len() < 8 || !bytes.starts_with(&[0xCA, 0xFE, 0xBA, 0xBE]) {
            return None;
        }
        let minor = u16::from_be_bytes([bytes[4], bytes[5]]);
        let major = u16::from_be_bytes([bytes[6], bytes[7]]);
        if major <= max && u32::from(major) * 1000 + u32::from(minor) >= 45_003 {
            return None;
        }
        if major == max + 1 && minor != 0xFFFF {
            return None;
        }
        Some((minor, major, max))
    }

    fn fresh_version_bad(&self, class: ClassId) -> bool {
        self.fresh_version_parts(class).is_some()
    }

    pub fn fresh_version_error(&self, class: ClassId) -> Option<Error> {
        let (minor, major, max) = self.fresh_version_parts(class)?;
        let mut error = Error::bad_class(
            self.class_name(class).as_str(),
            format!("class file has wrong version {major}.{minor}, should be {max}.0"),
        );
        error.detail = Some(Box::new(crate::error::BadClassDetail {
            text: format!("class file has wrong version {major}.{minor}, should be {max}.0"),
            raw: format!("(compiler.misc.wrong.version: {major}, {minor}, {max}, 0)"),
            where_clause: String::new(),
        }));
        Some(error)
    }

    pub fn first_bad_supertype_version(&self, root: ClassId) -> Option<ClassId> {
        let mut seen: FxHashSet<ClassId> = FxHashSet::default();
        let mut stack = vec![root];
        while let Some(class) = stack.pop() {
            if !seen.insert(class) {
                continue;
            }
            if !matches!(self.source(class), ClassSource::ClassPath(_)) {
                continue;
            }
            if self.fresh_version_bad(class) {
                return Some(class);
            }
            match self.complete(class) {
                Ok(info) => {
                    for iface in info
                        .interfaces
                        .iter()
                        .rev()
                        .filter_map(crate::Type::class_id)
                    {
                        stack.push(iface);
                    }
                    if let Some(sup) = info.superclass_id() {
                        stack.push(sup);
                    }
                }
                Err(e) if e.detail.is_some() => return Some(e.owner.unwrap_or(class)),
                Err(_) => {}
            }
        }
        None
    }

    fn supertype_step(&self, class: ClassId) -> std::result::Result<Vec<ClassId>, Option<ClassId>> {
        if !matches!(self.source(class), ClassSource::ClassPath(_)) {
            return Err(None);
        }
        match self.complete(class) {
            Ok(info) => {
                let outer = match &info.enclosing_method {
                    Some(em) if em.method.is_some() => None,
                    Some(em) => Some(em.class),
                    None => match info.nesting {
                        crate::Nesting::Member { outer } => Some(outer),
                        crate::Nesting::Local { enclosing }
                        | crate::Nesting::Anonymous { enclosing } => Some(enclosing),
                        crate::Nesting::TopLevel => None,
                    },
                };
                Ok(info
                    .interfaces
                    .iter()
                    .filter_map(crate::Type::class_id)
                    .chain(info.superclass_id())
                    .chain(outer)
                    .collect())
            }
            Err(e) if e.detail.is_some() => Err(Some(e.owner.unwrap_or(class))),
            Err(_) => Err(None),
        }
    }

    fn complete_enclosing(&self, class: ClassId, name: &str) -> Result<()> {
        if self.max_class_major.load(Ordering::Relaxed) == 0 {
            return Ok(());
        }
        let short = name.rfind('/').map_or(0, |i| i + 1);
        let module = self.class_entry(class).module;
        for (cut, _) in name[short..].match_indices('$') {
            if cut == 0 {
                continue;
            }
            if let Some(outer) = self.find_class(module, &name[..short + cut])
                && matches!(
                    self.source(outer),
                    ClassSource::ClassPath(_) | ClassSource::Platform
                )
                && let Err(mut e) = self.complete(outer)
                && e.kind == ErrorKind::BadClassFile
            {
                e.owner.get_or_insert(outer);
                return Err(e);
            }
        }
        Ok(())
    }

    fn check_class_version(
        &self,
        class: ClassId,
        entry: &Entry,
        name: &str,
        bytes: &[u8],
    ) -> Result<()> {
        let max = self.max_class_major.load(Ordering::Relaxed);
        if max == 0 || bytes.len() < 8 || !bytes.starts_with(&[0xCA, 0xFE, 0xBA, 0xBE]) {
            return Ok(());
        }
        let minor = u16::from_be_bytes([bytes[4], bytes[5]]);
        let major = u16::from_be_bytes([bytes[6], bytes[7]]);
        if major <= max && u32::from(major) * 1000 + u32::from(minor) >= 45_003 {
            return Ok(());
        }
        if major == max + 1 && minor != 0xFFFF {
            let key = match self.noting_key() {
                Some(key) => key,
                None => SPECULATED_READ,
            };
            let mut newer = self.newer_classfiles.lock();
            self.has_newer.store(true, Ordering::Release);
            self.reads_tracked.store(true, Ordering::Release);
            if !newer.index.contains_key(&class) {
                let at = newer.found.len();
                newer.index.insert(class, at);
                newer.found.push(NewerClassfile {
                    class,
                    path: entry_class_file(entry, name),
                    major,
                    seq: u64::MAX,
                    reported: false,
                });
            }
            self.class_entry(class)
                .newer
                .fetch_or(NEWER_CLASS, Ordering::Relaxed);
            let readers: Vec<ClassId> = COMPLETING.with(|c| {
                c.borrow()
                    .iter()
                    .filter(|&&(id, reader)| id == self.id && reader != class)
                    .map(|&(_, reader)| reader)
                    .collect()
            });
            for reader in readers {
                if newer.linked.insert((reader, class)) {
                    newer.deps.entry(reader).or_default().push(class);
                }
                self.class_entry(reader)
                    .newer
                    .fetch_or(READS_NEWER, Ordering::Relaxed);
            }
            self.lower_newer(&mut newer, class, Some(key));
            return Ok(());
        }
        let mut error = Error::bad_class(
            self.class_name(class).as_str(),
            format!("class file has wrong version {major}.{minor}, should be {max}.0"),
        );
        error.detail = Some(Box::new(crate::error::BadClassDetail {
            text: format!("class file has wrong version {major}.{minor}, should be {max}.0"),
            raw: format!("(compiler.misc.wrong.version: {major}, {minor}, {max}, 0)"),
            where_clause: String::new(),
        }));
        Err(error)
    }

    pub fn classfile_lint_given(&self) -> bool {
        self.classfile_lint.load(Ordering::Relaxed) & 2 != 0
    }

    pub fn end_early_reads(&self) {
        self.read_phase
            .store(u64::MAX, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn enable_classfile_lint(&self, full: bool, javac: u32, shown: bool) {
        self.classfile_lint.store(
            1 + u8::from(full)
                + 4 * u8::from(javac < 24)
                + 8 * u8::from(javac >= 27)
                + 16 * u8::from(!shown),
            Ordering::Relaxed,
        );
    }

    pub(crate) fn shows_classfile_lint(&self) -> bool {
        self.classfile_lint.load(Ordering::Relaxed) & 16 == 0
    }

    pub(crate) fn rejects_param_annotations(&self) -> bool {
        self.classfile_lint.load(Ordering::Relaxed) & 4 != 0
    }

    pub(crate) fn ignores_missing_annotations(&self) -> bool {
        self.classfile_lint.load(Ordering::Relaxed) & 8 != 0
    }

    pub fn track_completion_reads(&self) {
        self.reads_tracked.store(true, Ordering::Release);
    }

    pub(crate) fn plain_class_version(&self, major: u16, minor: u16) -> bool {
        let max = self.max_class_major.load(Ordering::Relaxed);
        minor != 0xFFFF
            && (max == 0 || major <= max && u32::from(major) * 1000 + u32::from(minor) >= 45_003)
    }

    pub(crate) fn peek_source(&self, class: ClassId) -> (Peeked, Option<PathBuf>) {
        let entry = self.class_entry(class);
        let known = entry.defined.get().or_else(|| entry.located.get());
        match known {
            Some(source) => (Peeked::of(source), None),
            None => {
                let (source, pending) = self.locate_name(entry.module, entry.name);
                (Peeked::of(&source), pending)
            }
        }
    }

    pub(crate) fn cited_bytes(&self, class: ClassId, source: Peeked) -> Option<(Arc<[u8]>, bool)> {
        let entry = self.class_entry(class);
        let name = entry.name.as_str();
        match source {
            Peeked::Platform => {
                let module = self.module_entry(entry.module).name;
                let platform = self.platform.as_ref()?;
                let bytes = platform.class(module.as_str(), name).ok()??;
                Some((bytes[..].into(), false))
            }
            Peeked::ClassPath(i) => {
                let bytes = self.class_path[i as usize].read(name).ok()??;
                Some((bytes[..].into(), true))
            }
            Peeked::Bytes(bytes) => Some((bytes, false)),
            _ => None,
        }
    }

    fn note_preview_classfile(&self, class: ClassId, file: PathBuf, major: u16) {
        if self.classfile_lint.load(Ordering::Relaxed) != 0 {
            self.track_completion_reads();
            self.mark_noted(class);
        }
        self.preview_classfiles.lock().push((class, file, major));
    }

    pub fn bad_class_path(&self) -> &[(PathBuf, Error)] {
        &self.bad_class_path
    }

    pub fn platform(&self) -> Option<&Platform> {
        self.platform.as_ref()
    }

    pub fn is_modular(&self) -> bool {
        self.modular
    }

    pub fn class_path_contains(&self, internal: &str) -> bool {
        self.class_path[..self.unnamed_entries]
            .iter()
            .any(|cp| cp.contains(internal))
    }

    pub fn class_path(&self) -> impl Iterator<Item = &std::path::Path> {
        self.class_path[..self.unnamed_entries]
            .iter()
            .map(Entry::path)
    }

    fn module_table(&self) -> &ModuleTable {
        self.modules.get_or_init(|| {
            let mut entries = vec![ModuleEntry::new(Symbol::intern(""), ModuleKind::Unnamed)];
            let mut by_name: FxHashMap<Symbol, ModuleId> = FxHashMap::default();
            let mut local_packages: FxHashMap<Symbol, Vec<ModuleId>> = FxHashMap::default();
            if !self.modular {
                return ModuleTable {
                    entries: entries.into_boxed_slice(),
                    by_name,
                    local_packages,
                };
            }
            let sources: FxHashSet<&str> = self
                .module_options
                .source_modules
                .iter()
                .map(|m| m.name.as_str())
                .collect();
            let upgraded: FxHashSet<&str> = self
                .binary_modules
                .iter()
                .filter(|b| b.system)
                .map(|b| b.name.as_str())
                .collect();
            if let Some(platform) = &self.platform {
                for name in platform.modules().unwrap_or_default() {
                    if sources.contains(name.as_str()) || upgraded.contains(name.as_str()) {
                        continue;
                    }
                    let name = Symbol::intern(&name);
                    by_name.insert(name, ModuleId(entries.len() as u32));
                    entries.push(ModuleEntry::new(name, ModuleKind::Platform));
                }
            }
            for source in &self.module_options.source_modules {
                let name = Symbol::intern(&source.name);
                if by_name.contains_key(&name) {
                    continue;
                }
                let id = ModuleId(entries.len() as u32);
                by_name.insert(name, id);
                let mut entry = ModuleEntry::new(name, ModuleKind::Source);
                let _ = entry.info.set(Ok(Some(source.info.clone())));
                entry.source_dirs = source
                    .source_dirs
                    .iter()
                    .cloned()
                    .map(|dir| Entry::source_root(dir, self.multi_release))
                    .collect();
                entry.output = source.output.clone().map(Directory::new);
                entry.entry = self
                    .source_outputs
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map(|&(_, e)| e);
                let mut packages: Vec<String> = source.packages.clone();
                for root in &entry.source_dirs {
                    root.collect_source_packages(&mut packages);
                }
                if let Some(e) = entry.entry {
                    let exported = |p: &String| {
                        source
                            .info
                            .exports
                            .iter()
                            .chain(&source.info.opens)
                            .any(|x| x.package.as_str() == p)
                    };
                    packages.extend(
                        self.class_path[e as usize]
                            .packages()
                            .into_iter()
                            .filter(exported),
                    );
                }
                packages.sort();
                packages.dedup();
                for p in packages {
                    local_packages
                        .entry(Symbol::intern(&p))
                        .or_default()
                        .push(id);
                }
                entries.push(entry);
            }
            for binary in &self.binary_modules {
                if by_name.contains_key(&binary.name) {
                    continue;
                }
                let id = ModuleId(entries.len() as u32);
                by_name.insert(binary.name, id);
                let kind = if binary.explicit || binary.info.is_some() {
                    ModuleKind::Binary
                } else {
                    ModuleKind::Automatic
                };
                let mut entry = ModuleEntry::new(binary.name, kind);
                let _ = entry.info.set(Ok(binary.info.clone()));
                entry.entry = Some(binary.entry);
                entry.system = binary.system;
                for p in self.class_path[binary.entry as usize].packages() {
                    local_packages
                        .entry(Symbol::intern(&p))
                        .or_default()
                        .push(id);
                }
                entries.push(entry);
            }
            for patch in &self.patches {
                let Some(&id) = by_name.get(&patch.module) else {
                    continue;
                };
                let entry = &mut entries[id.index()];
                entry.patch.extend(patch.entries.iter().copied());
                let mut packages = Vec::new();
                for &e in &patch.entries {
                    packages.extend(self.class_path[e as usize].packages());
                }
                for dir in &patch.dirs {
                    entry
                        .source_dirs
                        .push(Entry::Directory(Directory::new(dir.clone())));
                    crate::classpath::collect_packages(dir, dir, "java", &mut packages);
                }
                packages.sort();
                packages.dedup();
                for p in packages {
                    let list = local_packages.entry(Symbol::intern(&p)).or_default();
                    if !list.contains(&id) {
                        list.push(id);
                    }
                }
            }
            ModuleTable {
                entries: entries.into_boxed_slice(),
                by_name,
                local_packages,
            }
        })
    }

    fn module_entry(&self, module: ModuleId) -> &ModuleEntry {
        &self.module_table().entries[module.index()]
    }

    pub fn modules(&self) -> impl Iterator<Item = ModuleId> + '_ {
        (0..self.module_table().entries.len() as u32).map(ModuleId)
    }

    pub fn module(&self, name: &str) -> Option<ModuleId> {
        if name.is_empty() {
            return Some(ModuleId::UNNAMED);
        }
        self.module_table()
            .by_name
            .get(&Symbol::intern(name))
            .copied()
    }

    pub fn module_name(&self, module: ModuleId) -> Symbol {
        self.module_entry(module).name
    }

    pub fn module_kind(&self, module: ModuleId) -> ModuleKind {
        self.module_entry(module).kind
    }

    pub fn is_named_after_file(&self, module: ModuleId) -> bool {
        let entry = self.module_entry(module);
        let entry = entry.entry.filter(|_| entry.kind == ModuleKind::Automatic);
        entry.is_some_and(|e| match &self.class_path[e as usize] {
            Entry::Jar(jar) => jar.automatic_module_name().is_none(),
            Entry::Directory(_) => false,
        })
    }

    pub fn is_system_module(&self, module: ModuleId) -> bool {
        let entry = self.module_entry(module);
        entry.kind == ModuleKind::Platform || entry.system
    }

    pub fn module_info(&self, module: ModuleId) -> Result<Option<&ModuleInfo>> {
        let entry = self.module_entry(module);
        entry
            .info
            .get_or_init(|| {
                if entry.kind != ModuleKind::Platform {
                    return Ok(None);
                }
                if let Some(&e) = entry.patch.first()
                    && let Ok(Some(bytes)) = self.class_path[e as usize].read("module-info")
                {
                    let (result, warnings) = reader::read_module_info_with(
                        &bytes,
                        self.ecj_class_reader,
                        self.warn_on_illegal_utf8,
                        self.raw_utf8_names,
                    );
                    for at in warnings {
                        self.note_utf8_path_warning(PathBuf::from("module-info.class"), at);
                    }
                    return result.map(Some);
                }
                let Some(platform) = &self.platform else {
                    return Ok(None);
                };
                match platform.module_info(entry.name.as_str())? {
                    Some(bytes) => {
                        let release = if self.ecj_class_reader {
                            None
                        } else {
                            platform.release_number().or_else(|| {
                                platform.current_release().then_some(self.target).flatten()
                            })
                        };
                        let release_bytes = release.and_then(|release| {
                            platform.release_module_info(entry.name.as_str(), release)
                        });
                        let selected = release_bytes.as_deref().unwrap_or(bytes.as_ref());
                        let (result, warnings) = reader::read_module_info_with(
                            selected,
                            self.ecj_class_reader,
                            self.warn_on_illegal_utf8,
                            self.raw_utf8_names,
                        );
                        for at in warnings {
                            self.note_utf8_path_warning(PathBuf::from("module-info.class"), at);
                        }
                        result.map(Some)
                    }
                    None => Ok(None),
                }
            })
            .as_ref()
            .map(Option::as_ref)
            .map_err(Clone::clone)
    }

    pub fn reads(&self, module: ModuleId) -> &[ModuleId] {
        let entry = self.module_entry(module);
        entry.reads.get_or_init(|| {
            let mut out: Vec<ModuleId> = match entry.kind {
                ModuleKind::Unnamed | ModuleKind::Automatic => {
                    let graph = &self.graph().modules;
                    self.modules()
                        .filter(|m| {
                            *m != module && (graph.contains(m) || self.readable_module(module, *m))
                        })
                        .collect()
                }
                ModuleKind::Platform | ModuleKind::Source | ModuleKind::Binary => {
                    self.compute_reads(module).into_vec()
                }
            };
            if entry.kind == ModuleKind::Automatic && !out.contains(&ModuleId::UNNAMED) {
                out.push(ModuleId::UNNAMED);
            }
            for added in &self.module_options.add_reads {
                if entry.kind == ModuleKind::Unnamed || added.module.as_str() != entry.name.as_str()
                {
                    continue;
                }
                for target in &added.targets {
                    let id = if target == modules::ALL_UNNAMED {
                        Some(ModuleId::UNNAMED)
                    } else {
                        self.module(target)
                    };
                    let Some(id) = id else {
                        continue;
                    };
                    let mut work = vec![id];
                    while let Some(m) = work.pop() {
                        if m == module || out.contains(&m) {
                            continue;
                        }
                        out.push(m);
                        if m != ModuleId::UNNAMED {
                            work.extend(self.requires(m, true));
                        }
                    }
                }
            }
            if entry.kind != ModuleKind::Unnamed && out.contains(&ModuleId::UNNAMED) {
                let graph = &self.graph().modules;
                for m in self.modules() {
                    if m != module && graph.contains(&m) && !out.contains(&m) {
                        out.push(m);
                    }
                }
            }
            out.sort();
            out.into_boxed_slice()
        })
    }

    fn requires(&self, module: ModuleId, transitive_only: bool) -> Vec<ModuleId> {
        if self.module_kind(module) == ModuleKind::Automatic {
            if !transitive_only {
                return Vec::new();
            }
            let graph = &self.graph().modules;
            return self
                .modules()
                .filter(|&m| m != module && graph.contains(&m))
                .filter(|&m| self.module_kind(m) == ModuleKind::Automatic)
                .collect();
        }
        let Ok(Some(info)) = self.module_info(module) else {
            return Vec::new();
        };
        let mut out: Vec<ModuleId> = info
            .requires
            .iter()
            .filter(|r| !transitive_only || r.flags.contains(crate::Flags(0x0020)))
            .filter_map(|r| self.module(r.module.as_str()))
            .collect();
        if !transitive_only
            && let Some(base) = self.module("java.base")
            && base != module
            && !out.contains(&base)
        {
            out.push(base);
        }
        out
    }

    fn compute_reads(&self, module: ModuleId) -> Box<[ModuleId]> {
        let mut seen = FxHashSet::default();
        let mut out = Vec::new();
        let mut work = self.requires(module, false);
        while let Some(m) = work.pop() {
            if m == module || !seen.insert(m) {
                continue;
            }
            out.push(m);
            work.extend(self.requires(m, true));
        }
        out.sort();
        out.into_boxed_slice()
    }

    pub fn graph(&self) -> &ModuleGraph {
        self.graph.get_or_init(|| self.compute_graph())
    }

    pub fn in_graph(&self, module: ModuleId) -> bool {
        !self.modular || module == ModuleId::UNNAMED || self.graph().modules.contains(&module)
    }

    fn readable_module(&self, from: ModuleId, module: ModuleId) -> bool {
        self.in_graph(module)
            || (self.unnamed_reads_module_path
                && from == ModuleId::UNNAMED
                && matches!(
                    self.module_kind(module),
                    ModuleKind::Binary | ModuleKind::Automatic
                )
                && self
                    .graph()
                    .observable
                    .as_ref()
                    .is_none_or(|o| o.contains(&module)))
    }

    fn has_api(&self, module: ModuleId) -> bool {
        self.module_info(module)
            .ok()
            .flatten()
            .is_some_and(|i| i.exports.iter().any(|e| e.to.is_empty()))
    }

    fn compute_graph(&self) -> ModuleGraph {
        let mut graph = ModuleGraph::default();
        if !self.modular {
            return graph;
        }
        let sources: Vec<ModuleId> = self
            .module_options
            .source_modules
            .iter()
            .filter(|m| m.root)
            .map(|m| m.name.as_str())
            .chain(self.module_options.patch_roots.iter().map(String::as_str))
            .filter_map(|m| self.module(m))
            .collect();
        let roots: Vec<ModuleId> = if sources.is_empty() {
            vec![ModuleId::UNNAMED]
        } else if self.module_options.unnamed_root {
            sources.into_iter().chain([ModuleId::UNNAMED]).collect()
        } else {
            sources
        };
        let options = &self.module_options;
        let observable: Option<FxHashSet<ModuleId>> = if options.limit_modules.is_empty() {
            None
        } else {
            let mut limits = Vec::new();
            for name in options.limit_modules.iter().flat_map(|l| l.split(',')) {
                if name.is_empty() {
                    continue;
                }
                match self.module(name) {
                    Some(m) => limits.push(m),
                    None => {
                        let missing = Symbol::intern(name);
                        if !graph.missing.contains(&missing) {
                            graph.missing.push(missing);
                        }
                    }
                }
            }
            let mut set = self.closure(&limits, &roots, None, &mut Vec::new());
            set.extend(roots.iter().copied());
            Some(set)
        };
        let observable_ok = |m: &ModuleId| observable.as_ref().is_none_or(|o| o.contains(m));
        let mut enabled: Vec<ModuleId> = Vec::new();
        if roots.contains(&ModuleId::UNNAMED) {
            let all_api = self
                .target
                .or_else(|| self.platform.as_ref().and_then(Platform::release_number))
                .is_none_or(|r| r >= 11);
            let java_se = self
                .module("java.se")
                .filter(|m| self.is_system_module(*m) && observable_ok(m));
            if !all_api && let Some(se) = java_se {
                enabled.push(se);
            }
            for m in self.modules() {
                if !self.is_system_module(m) || !observable_ok(&m) {
                    continue;
                }
                let Ok(Some(info)) = self.module_info(m) else {
                    continue;
                };
                let api = self.has_api(m);
                let jdk = if all_api {
                    api
                } else if java_se.is_some() {
                    !info.name.as_str().starts_with("java.") && api
                } else {
                    true
                };
                if jdk && info.resolution & 1 == 0 && !enabled.contains(&m) {
                    enabled.push(m);
                }
            }
        }
        for &r in &roots {
            if !enabled.contains(&r) {
                enabled.push(r);
            }
        }
        let mut extra_observable = Vec::new();
        for added in options.add_modules.iter().flat_map(|a| a.split(',')) {
            let found: Vec<ModuleId> = match added {
                modules::ALL_SYSTEM => self
                    .modules()
                    .filter(|m| self.is_system_module(*m) && observable_ok(m))
                    .collect(),
                modules::ALL_MODULE_PATH => self
                    .modules()
                    .filter(|m| {
                        matches!(
                            self.module_kind(*m),
                            ModuleKind::Binary | ModuleKind::Automatic
                        ) && !self.is_system_module(*m)
                            && observable_ok(m)
                    })
                    .collect(),
                "" | modules::ALL_DEFAULT => Vec::new(),
                name => match self.module(name) {
                    Some(m) => vec![m],
                    None => {
                        let missing = Symbol::intern(name);
                        if !graph.missing.contains(&missing) {
                            graph.missing.push(missing);
                        }
                        Vec::new()
                    }
                },
            };
            for m in found {
                if !enabled.contains(&m) {
                    enabled.push(m);
                }
                extra_observable.push(m);
            }
        }
        let observable = observable.map(|mut o| {
            o.extend(extra_observable);
            o
        });
        graph.observable = observable.clone();
        let mut missing = Vec::new();
        let mut result = self.closure(&enabled, &roots, observable.as_ref(), &mut missing);
        for m in missing {
            if !graph.missing.contains(&m) {
                graph.missing.push(m);
            }
        }
        result.insert(ModuleId::UNNAMED);
        if result
            .iter()
            .any(|&m| self.module_kind(m) == ModuleKind::Automatic)
        {
            for m in self.modules() {
                if self.module_kind(m) == ModuleKind::Automatic {
                    result.insert(m);
                }
            }
        }
        graph.modules = result;
        graph
    }

    fn closure(
        &self,
        base: &[ModuleId],
        roots: &[ModuleId],
        observable: Option<&FxHashSet<ModuleId>>,
        missing: &mut Vec<Symbol>,
    ) -> FxHashSet<ModuleId> {
        let mut primary: Vec<ModuleId> = Vec::new();
        let mut secondary: Vec<ModuleId> = Vec::new();
        for &m in base {
            if roots.contains(&m) {
                primary.push(m);
            } else {
                secondary.push(m);
            }
        }
        let mut result = FxHashSet::default();
        if let Some(b) = self.module("java.base") {
            result.insert(b);
        }
        while let Some((current, is_primary)) = primary
            .pop()
            .map(|m| (m, true))
            .or_else(|| secondary.pop().map(|m| (m, false)))
        {
            if observable.is_some_and(|o| !o.contains(&current)) {
                continue;
            }
            if !result.insert(current)
                || current == ModuleId::UNNAMED
                || self.module_kind(current) == ModuleKind::Automatic
            {
                continue;
            }
            let Ok(Some(info)) = self.module_info(current) else {
                continue;
            };
            for r in info.requires.iter() {
                if r.module.as_str() == "java.base" {
                    continue;
                }
                let transitive = r.flags.contains(crate::Flags(0x0020));
                let Some(dep) = self.module(r.module.as_str()) else {
                    if ((transitive && is_primary) || roots.contains(&current))
                        && !missing.contains(&r.module)
                    {
                        missing.push(r.module);
                    }
                    continue;
                };
                if (transitive && is_primary) || roots.contains(&current) {
                    primary.push(dep);
                } else {
                    secondary.push(dep);
                }
            }
        }
        result
    }

    pub fn exports(&self, owner: ModuleId, package: Symbol, to: ModuleId) -> bool {
        let entry = self.module_entry(owner);
        if matches!(entry.kind, ModuleKind::Unnamed | ModuleKind::Automatic) {
            return true;
        }
        let to_entry = self.module_entry(to);
        let to_name = match to_entry.kind {
            ModuleKind::Unnamed => None,
            _ => Some(to_entry.name),
        };
        if self
            .module_info(owner)
            .ok()
            .flatten()
            .is_some_and(|info| info.exports_to(package, to_name))
        {
            return true;
        }
        self.module_options.add_exports.iter().any(|e| {
            e.module.as_str() == entry.name.as_str()
                && e.package.as_str() == package.as_str()
                && e.targets.iter().any(|t| match to_name {
                    None => t == modules::ALL_UNNAMED,
                    Some(n) => t.as_str() == n.as_str(),
                })
        })
    }

    pub fn find_in_any_module(&self, internal: &str) -> Option<ClassId> {
        let package = Symbol::intern(split_package(internal));
        let mut modules = self.candidates(package).to_vec();
        for &m in self.output_owners(package).iter() {
            if !modules.contains(&m) {
                modules.push(m);
            }
        }
        modules.push(ModuleId::UNNAMED);
        modules.into_iter().find_map(|m| {
            let name = Symbol::intern(internal);
            let id = self.canonical_class(m, name, self.package_sym(m, package));
            self.exists(id).then_some(id)
        })
    }

    pub fn package_has_resources(&self, module: ModuleId, package: &str) -> bool {
        let entry = self.module_entry(module);
        let package = package.replace('.', "/");
        entry
            .source_dirs
            .iter()
            .any(|root| root.has_resources(&package))
            || entry
                .output
                .as_ref()
                .is_some_and(|dir| dir.has_resources(&package))
    }

    pub fn package_has_files(&self, module: ModuleId, package: &str) -> bool {
        let entry = self.module_entry(module);
        let package = package.replace('.', "/");
        entry
            .source_dirs
            .iter()
            .any(|root| root.has_files(&package))
            || entry
                .output
                .as_ref()
                .is_some_and(|dir| dir.has_files(&package))
    }

    pub fn note_recovered(&self, from: ModuleId, owner: ModuleId) {
        if !self.modular
            || owner == from
            || owner == ModuleId::UNNAMED
            || self.module_kind(owner) == ModuleKind::Source
        {
            return;
        }
        let graph = self.graph();
        if graph.modules.contains(&owner)
            || graph.modules.iter().any(|&m| {
                matches!(
                    self.module_kind(m),
                    ModuleKind::Binary | ModuleKind::Automatic
                )
            })
        {
            self.recovered_modules.lock().insert(owner);
        }
    }

    pub fn package_access(&self, from: ModuleId, package: &str) -> Option<PackageAccess> {
        if !self.modular {
            return None;
        }
        let sym = Symbol::intern(package);
        if self.visible_owner(from, sym).is_some() {
            return None;
        }
        let candidates = self.candidates(sym);
        let owner = candidates
            .iter()
            .copied()
            .find(|&m| {
                m != from && {
                    let pid = self.package_sym(m, sym);
                    self.package_exists(pid)
                }
            })
            .or_else(|| self.output_owners(sym).iter().copied().find(|&m| m != from));
        let owner = match owner {
            Some(owner) => owner,
            None if from != ModuleId::UNNAMED
                && self.package_exists(self.package_sym(ModuleId::UNNAMED, sym)) =>
            {
                return Some(PackageAccess::DoesNotRead(ModuleId::UNNAMED));
            }
            None => return None,
        };
        if !self.reads(from).contains(&owner) || !self.readable_module(from, owner) {
            return Some(PackageAccess::DoesNotRead(owner));
        }
        let qualified = self.module_info(owner).ok().flatten().is_some_and(|i| {
            i.exports
                .iter()
                .any(|e| e.package == sym && !e.to.is_empty())
        });
        Some(if qualified {
            PackageAccess::NotExportedTo(owner)
        } else {
            PackageAccess::NotExported(owner)
        })
    }

    pub fn unnamed_is_root(&self) -> bool {
        if !self.modular {
            return false;
        }
        let named_root = self.module_options.source_modules.iter().any(|m| m.root)
            || !self.module_options.patch_roots.is_empty();
        !named_root || self.module_options.unnamed_root
    }

    pub fn added_reads(&self, module: ModuleId) -> Vec<ModuleId> {
        self.module_options
            .add_reads
            .iter()
            .filter(|added| added.module.as_str() == self.module_name(module).as_str())
            .flat_map(|added| &added.targets)
            .filter_map(|target| self.module(target.as_str()))
            .collect()
    }

    fn declared_requires(&self, module: ModuleId) -> Vec<ModuleId> {
        let Ok(Some(info)) = self.module_info(module) else {
            return Vec::new();
        };
        let mut out: Vec<ModuleId> = info
            .requires
            .iter()
            .filter_map(|r| self.module(r.module.as_str()))
            .collect();
        if info.name.as_str() != "java.base"
            && let Some(base) = self.module("java.base")
            && !out.contains(&base)
        {
            out.insert(0, base);
        }
        out
    }

    fn transitive_requires(&self, module: ModuleId) -> Vec<ModuleId> {
        let mut out: Vec<ModuleId> = Vec::new();
        let mut seen: FxHashSet<ModuleId> = FxHashSet::default();
        seen.insert(module);
        let mut queue = vec![module];
        let mut at = 0;
        while at < queue.len() {
            let current = queue[at];
            at += 1;
            let deps: Vec<ModuleId> = if current == ModuleId::UNNAMED {
                self.modules().filter(|&m| m != current).collect()
            } else if self.module_kind(current) == ModuleKind::Automatic {
                self.modules()
                    .filter(|&m| m != current && self.module_kind(m) == ModuleKind::Automatic)
                    .collect()
            } else {
                let Ok(Some(info)) = self.module_info(current) else {
                    continue;
                };
                info.requires
                    .iter()
                    .filter(|r| r.flags.contains(crate::Flags(0x0020)))
                    .filter_map(|r| self.module(r.module.as_str()))
                    .collect()
            };
            for dep in deps {
                if seen.insert(dep) {
                    out.push(dep);
                    queue.push(dep);
                }
            }
        }
        out
    }

    fn readable_in_order(&self, module: ModuleId) -> Vec<ModuleId> {
        self.readable_in_order_tracked(module).0
    }

    fn readable_in_order_tracked(
        &self,
        module: ModuleId,
    ) -> (Vec<ModuleId>, FxHashMap<ModuleId, ModuleId>) {
        let mut carriers: FxHashMap<ModuleId, ModuleId> = FxHashMap::default();
        if !self.modular {
            return (Vec::new(), carriers);
        }
        fn add(
            out: &mut Vec<ModuleId>,
            seen: &mut FxHashSet<ModuleId>,
            carriers: &mut FxHashMap<ModuleId, ModuleId>,
            module: ModuleId,
            next: ModuleId,
            carrier: Option<ModuleId>,
        ) {
            if next != module && next != ModuleId::UNNAMED && seen.insert(next) {
                out.push(next);
                if let Some(carrier) = carrier {
                    carriers.insert(next, carrier);
                }
            }
        }
        let mut out: Vec<ModuleId> = Vec::new();
        let mut seen: FxHashSet<ModuleId> = FxHashSet::default();
        match self.module_kind(module) {
            ModuleKind::Unnamed | ModuleKind::Automatic => {
                for m in self.modules() {
                    if self.readable_module(module, m) {
                        add(&mut out, &mut seen, &mut carriers, module, m, None);
                    }
                }
            }
            _ => {
                let mut direct = self.declared_requires(module);
                for added in &self.module_options.add_reads {
                    if added.module.as_str() != self.module_name(module).as_str() {
                        continue;
                    }
                    for target in &added.targets {
                        if target.as_str() == modules::ALL_UNNAMED {
                            direct.extend(
                                self.modules()
                                    .filter(|&m| m != module && m != ModuleId::UNNAMED),
                            );
                        } else if let Some(id) = self.module(target.as_str()) {
                            direct.push(id);
                        }
                    }
                }
                for d in direct {
                    if !self.in_graph(d) {
                        continue;
                    }
                    add(&mut out, &mut seen, &mut carriers, module, d, None);
                    for t in self.transitive_requires(d) {
                        if self.in_graph(t) {
                            add(&mut out, &mut seen, &mut carriers, module, t, Some(d));
                        }
                    }
                }
            }
        }
        (out, carriers)
    }

    pub fn visible_package_clashes(
        &self,
        module: ModuleId,
        whole_graph: bool,
    ) -> Vec<(Symbol, ModuleId, ModuleId)> {
        fn visit(
            seen: &mut FxHashMap<Symbol, ModuleId>,
            out: &mut Vec<(Symbol, ModuleId, ModuleId)>,
            from: ModuleId,
            package: Symbol,
        ) {
            match seen.get(&package) {
                Some(&previous) => {
                    if previous != from {
                        out.push((package, previous, from));
                    }
                }
                None => {
                    seen.insert(package, from);
                }
            }
        }
        if !self.modular {
            return Vec::new();
        }
        let (readable, transitive_of) = self.readable_in_order_tracked(module);
        let to_name = if module == ModuleId::UNNAMED {
            None
        } else {
            Some(self.module_name(module))
        };
        let mut seen: FxHashMap<Symbol, ModuleId> = FxHashMap::default();
        let mut out: Vec<(Symbol, ModuleId, ModuleId)> = Vec::new();
        for &rm in &readable {
            if let Ok(Some(info)) = self.module_info(rm) {
                for e in &info.exports {
                    if e.to.is_empty() || to_name.is_some_and(|n| e.to.contains(&n)) {
                        visit(&mut seen, &mut out, rm, e.package);
                    }
                }
            } else if self.module_kind(rm) == ModuleKind::Automatic
                && let Some(entry) = self.module_entry(rm).entry
            {
                for p in self.class_path[entry as usize].packages() {
                    visit(&mut seen, &mut out, rm, Symbol::intern(&p));
                }
            }
        }
        for e in &self.module_options.add_exports {
            let Some(from) = self.module(e.module.as_str()) else {
                continue;
            };
            if !readable.contains(&from) {
                continue;
            }
            let matches = e.targets.iter().any(|t| match to_name {
                None => t.as_str() == modules::ALL_UNNAMED,
                Some(n) => t.as_str() == n.as_str(),
            });
            if matches {
                visit(&mut seen, &mut out, from, Symbol::intern(&e.package));
            }
        }
        if whole_graph {
            for (_, first, second) in &mut out {
                if transitive_of.contains_key(first)
                    && transitive_of.get(first) == transitive_of.get(second)
                {
                    std::mem::swap(first, second);
                }
            }
        }
        out
    }

    pub fn transitive_required_modules(&self, module: ModuleId) -> Vec<ModuleId> {
        self.transitive_requires(module)
    }

    fn accessible_exported_packages(&self, focus: ModuleId, owner: ModuleId) -> Vec<Symbol> {
        let to_name = if focus == ModuleId::UNNAMED {
            None
        } else {
            Some(self.module_name(focus))
        };
        if let Ok(Some(info)) = self.module_info(owner) {
            return info
                .exports
                .iter()
                .filter(|e| e.to.is_empty() || to_name.is_some_and(|n| e.to.contains(&n)))
                .map(|e| e.package)
                .collect();
        }
        if self.module_kind(owner) == ModuleKind::Automatic
            && let Some(entry) = self.module_entry(owner).entry
        {
            return self.class_path[entry as usize]
                .packages()
                .iter()
                .map(|p| Symbol::intern(p))
                .collect();
        }
        Vec::new()
    }

    pub fn package_clashes(&self, module: ModuleId) -> Vec<(Symbol, Vec<ModuleId>)> {
        let mut clashes = self.visible_package_clash_sets(module);
        if module == ModuleId::UNNAMED {
            let unnamed = self.unnamed_package_clashes();
            clashes.retain(|(p, _)| unnamed.iter().all(|(q, _)| p != q));
            clashes.extend(unnamed);
        }
        clashes
    }

    fn unnamed_package_clashes(&self) -> Vec<(Symbol, Vec<ModuleId>)> {
        let entries = &self.class_path[..self.unnamed_entries];
        if !self.modular || entries.is_empty() {
            return Vec::new();
        }
        let mut roots: FxHashMap<&str, Vec<&Entry>> = FxHashMap::default();
        let mut out: Vec<(Symbol, Vec<ModuleId>)> = Vec::new();
        for module in self.readable_in_order(ModuleId::UNNAMED) {
            for package in self.accessible_exported_packages(ModuleId::UNNAMED, module) {
                let name = package.as_str();
                let root = name.split('/').next().unwrap_or(name);
                let holders = roots.entry(root).or_insert_with(|| {
                    let holds = |e: &&Entry| e.has_package_prefix(root);
                    entries.iter().filter(holds).collect()
                });
                if holders.iter().any(|e| e.has_classes(name)) {
                    match out.iter_mut().find(|(p, _)| *p == package) {
                        Some((_, modules)) => modules.push(module),
                        None => out.push((package, vec![ModuleId::UNNAMED, module])),
                    }
                }
            }
        }
        out
    }

    pub fn visible_package_clash_sets(&self, module: ModuleId) -> Vec<(Symbol, Vec<ModuleId>)> {
        if !self.modular {
            return Vec::new();
        }
        let readable = self.readable_in_order(module);
        let mut out: Vec<(Symbol, Vec<ModuleId>)> = Vec::new();
        let mut visit =
            |package: Symbol, from: ModuleId| match out.iter_mut().find(|(p, _)| *p == package) {
                Some((_, mods)) => {
                    if !mods.contains(&from) {
                        mods.push(from);
                    }
                }
                None => out.push((package, vec![from])),
            };
        for &rm in &readable {
            for package in self.accessible_exported_packages(module, rm) {
                visit(package, rm);
            }
        }
        let to_name = if module == ModuleId::UNNAMED {
            None
        } else {
            Some(self.module_name(module))
        };
        for e in &self.module_options.add_exports {
            let Some(from) = self.module(e.module.as_str()) else {
                continue;
            };
            if !readable.contains(&from) {
                continue;
            }
            let matches = e.targets.iter().any(|t| match to_name {
                None => t.as_str() == modules::ALL_UNNAMED,
                Some(n) => t.as_str() == n.as_str(),
            });
            if matches {
                visit(Symbol::intern(&e.package), from);
            }
        }
        let mut out: Vec<(Symbol, Vec<ModuleId>)> =
            out.into_iter().filter(|(_, mods)| mods.len() > 1).collect();
        for (_, mods) in &mut out {
            mods.sort_by_key(|m| self.module_name(*m).to_string());
        }
        out
    }

    fn transitive_closure_order(&self, roots: &[ModuleId]) -> Vec<ModuleId> {
        let mut distinct: Vec<String> = Vec::new();
        if !self.module_options.add_modules.is_empty() {
            let joined = self.module_options.add_modules.join(",");
            let parts: Vec<String> = if joined.contains(',') {
                let mut split: Vec<String> = joined.split(',').map(str::to_string).collect();
                while split.last().is_none_or(|part| part.is_empty()) {
                    split.pop();
                }
                split
            } else {
                vec![joined]
            };
            let mut seen_names = FxHashSet::default();
            for part in parts {
                if seen_names.insert(part.clone()) {
                    distinct.push(part);
                }
            }
        }
        fn spread(name: &str) -> u32 {
            let mut hash: u32 = 0;
            for unit in name.encode_utf16() {
                hash = hash.wrapping_mul(31).wrapping_add(u32::from(unit));
            }
            hash ^ (hash >> 16)
        }
        struct Entry {
            name: String,
            hash: i32,
            spread: u32,
            parent: Option<usize>,
            left: Option<usize>,
            right: Option<usize>,
            red: bool,
        }
        struct Bin {
            list: Vec<usize>,
            root: Option<usize>,
        }
        fn entry_cmp(entries: &[Entry], a: usize, b: usize) -> i32 {
            if entries[a].hash != entries[b].hash {
                return if entries[a].hash < entries[b].hash {
                    -1
                } else {
                    1
                };
            }
            match entries[a]
                .name
                .encode_utf16()
                .cmp(entries[b].name.encode_utf16())
            {
                std::cmp::Ordering::Less => -1,
                std::cmp::Ordering::Equal => 0,
                std::cmp::Ordering::Greater => 1,
            }
        }
        fn rotate_left(entries: &mut [Entry], mut root: Option<usize>, p: usize) -> Option<usize> {
            let Some(r) = entries[p].right else {
                return root;
            };
            let rl = entries[r].left;
            entries[p].right = rl;
            if let Some(rl) = rl {
                entries[rl].parent = Some(p);
            }
            let pp = entries[p].parent;
            entries[r].parent = pp;
            match pp {
                None => {
                    entries[r].red = false;
                    root = Some(r);
                }
                Some(parent) if entries[parent].left == Some(p) => {
                    entries[parent].left = Some(r);
                }
                Some(parent) => {
                    entries[parent].right = Some(r);
                }
            }
            entries[r].left = Some(p);
            entries[p].parent = Some(r);
            root
        }
        fn rotate_right(entries: &mut [Entry], mut root: Option<usize>, p: usize) -> Option<usize> {
            let Some(l) = entries[p].left else {
                return root;
            };
            let lr = entries[l].right;
            entries[p].left = lr;
            if let Some(lr) = lr {
                entries[lr].parent = Some(p);
            }
            let pp = entries[p].parent;
            entries[l].parent = pp;
            match pp {
                None => {
                    entries[l].red = false;
                    root = Some(l);
                }
                Some(parent) if entries[parent].right == Some(p) => {
                    entries[parent].right = Some(l);
                }
                Some(parent) => {
                    entries[parent].left = Some(l);
                }
            }
            entries[l].right = Some(p);
            entries[p].parent = Some(l);
            root
        }
        fn balance_insertion(
            entries: &mut [Entry],
            mut root: Option<usize>,
            mut x: usize,
        ) -> Option<usize> {
            entries[x].red = true;
            loop {
                let Some(xp) = entries[x].parent else {
                    entries[x].red = false;
                    return Some(x);
                };
                let Some(xpp) = entries[xp].parent else {
                    return root;
                };
                if !entries[xp].red {
                    return root;
                }
                if entries[xpp].left == Some(xp) {
                    if let Some(xppr) = entries[xpp].right.filter(|&u| entries[u].red) {
                        entries[xppr].red = false;
                        entries[xp].red = false;
                        entries[xpp].red = true;
                        x = xpp;
                    } else {
                        let mut xp_cur = Some(xp);
                        let mut xpp_cur = Some(xpp);
                        if entries[xp].right == Some(x) {
                            root = rotate_left(entries, root, xp);
                            x = xp;
                            xp_cur = entries[x].parent;
                            xpp_cur = xp_cur.and_then(|u| entries[u].parent);
                        }
                        if let Some(xpc) = xp_cur {
                            entries[xpc].red = false;
                            if let Some(xppc) = xpp_cur {
                                entries[xppc].red = true;
                                root = rotate_right(entries, root, xppc);
                            }
                        }
                    }
                } else if let Some(xppl) = entries[xpp].left.filter(|&u| entries[u].red) {
                    entries[xppl].red = false;
                    entries[xp].red = false;
                    entries[xpp].red = true;
                    x = xpp;
                } else {
                    let mut xp_cur = Some(xp);
                    let mut xpp_cur = Some(xpp);
                    if entries[xp].left == Some(x) {
                        root = rotate_right(entries, root, xp);
                        x = xp;
                        xp_cur = entries[x].parent;
                        xpp_cur = xp_cur.and_then(|u| entries[u].parent);
                    }
                    if let Some(xpc) = xp_cur {
                        entries[xpc].red = false;
                        if let Some(xppc) = xpp_cur {
                            entries[xppc].red = true;
                            root = rotate_left(entries, root, xppc);
                        }
                    }
                }
            }
        }
        fn move_to_front(list: &mut Vec<usize>, root: usize) {
            if let Some(position) = list.iter().position(|&id| id == root)
                && position != 0
            {
                list.remove(position);
                list.insert(0, root);
            }
        }
        fn treeify_list(entries: &mut [Entry], bin: &mut Bin) {
            let mut root = None;
            for id in bin.list.clone() {
                entries[id].left = None;
                entries[id].right = None;
                match root {
                    None => {
                        entries[id].parent = None;
                        entries[id].red = false;
                        root = Some(id);
                    }
                    Some(mut p) => loop {
                        let dir = entry_cmp(entries, id, p);
                        let next = if dir <= 0 {
                            entries[p].left
                        } else {
                            entries[p].right
                        };
                        let Some(next) = next else {
                            entries[id].parent = Some(p);
                            if dir <= 0 {
                                entries[p].left = Some(id);
                            } else {
                                entries[p].right = Some(id);
                            }
                            root = balance_insertion(entries, root, id);
                            break;
                        };
                        p = next;
                    },
                }
            }
            bin.root = root;
            if let Some(root) = root {
                move_to_front(&mut bin.list, root);
            }
        }
        fn resize(bins: Vec<Bin>, capacity: usize, entries: &mut [Entry]) -> Vec<Bin> {
            let mut grown: Vec<Bin> = (0..capacity * 2)
                .map(|_| Bin {
                    list: Vec::new(),
                    root: None,
                })
                .collect();
            for (index, bin) in bins.into_iter().enumerate() {
                if bin.list.is_empty() {
                    continue;
                }
                if bin.root.is_none() {
                    for id in bin.list {
                        let target = if entries[id].spread as usize & capacity == 0 {
                            index
                        } else {
                            index + capacity
                        };
                        grown[target].list.push(id);
                    }
                    continue;
                }
                let lo: Vec<usize> = bin
                    .list
                    .iter()
                    .copied()
                    .filter(|&id| entries[id].spread as usize & capacity == 0)
                    .collect();
                let hi: Vec<usize> = bin
                    .list
                    .iter()
                    .copied()
                    .filter(|&id| entries[id].spread as usize & capacity != 0)
                    .collect();
                let root = bin.root;
                let has_lo = !lo.is_empty();
                let has_hi = !hi.is_empty();
                if has_lo {
                    let mut new_bin = Bin {
                        list: lo,
                        root: None,
                    };
                    if new_bin.list.len() > 6 {
                        if has_hi {
                            treeify_list(entries, &mut new_bin);
                        } else {
                            new_bin.root = root;
                        }
                    }
                    grown[index] = new_bin;
                }
                if has_hi {
                    let mut new_bin = Bin {
                        list: hi,
                        root: None,
                    };
                    if new_bin.list.len() > 6 {
                        if has_lo {
                            treeify_list(entries, &mut new_bin);
                        } else {
                            new_bin.root = root;
                        }
                    }
                    grown[index + capacity] = new_bin;
                }
            }
            grown
        }
        let mut entries: Vec<Entry> = Vec::new();
        let mut bins: Vec<Bin> = Vec::new();
        let mut capacity = 0usize;
        let mut threshold = 0usize;
        let mut size = 0usize;
        for name in distinct {
            if bins.is_empty() {
                capacity = 16;
                threshold = 12;
                bins = (0..capacity)
                    .map(|_| Bin {
                        list: Vec::new(),
                        root: None,
                    })
                    .collect();
            }
            let value = spread(&name);
            let id = entries.len();
            entries.push(Entry {
                name,
                hash: value as i32,
                spread: value,
                parent: None,
                left: None,
                right: None,
                red: false,
            });
            let index = value as usize & (capacity - 1);
            if bins[index].root.is_some() {
                let mut p = bins[index].root.unwrap();
                loop {
                    let dir = entry_cmp(&entries, id, p);
                    let next = if dir <= 0 {
                        entries[p].left
                    } else {
                        entries[p].right
                    };
                    let Some(next) = next else {
                        entries[id].parent = Some(p);
                        if dir <= 0 {
                            entries[p].left = Some(id);
                        } else {
                            entries[p].right = Some(id);
                        }
                        let position = bins[index].list.iter().position(|&v| v == p).unwrap();
                        bins[index].list.insert(position + 1, id);
                        let root = balance_insertion(&mut entries, bins[index].root, id);
                        bins[index].root = root;
                        if let Some(root) = root {
                            move_to_front(&mut bins[index].list, root);
                        }
                        break;
                    };
                    p = next;
                }
            } else {
                bins[index].list.push(id);
                if bins[index].list.len() >= 9 {
                    if capacity < 64 {
                        bins = resize(bins, capacity, &mut entries);
                        capacity *= 2;
                        threshold = capacity * 3 / 4;
                    } else {
                        treeify_list(&mut entries, &mut bins[index]);
                    }
                }
            }
            size += 1;
            if size > threshold {
                bins = resize(bins, capacity, &mut entries);
                capacity *= 2;
                threshold = capacity * 3 / 4;
            }
        }
        distinct = bins
            .into_iter()
            .flat_map(|bin| {
                bin.list
                    .into_iter()
                    .map(|id| entries[id].name.clone())
                    .collect::<Vec<String>>()
            })
            .collect();
        let mut enabled: Vec<ModuleId> = Vec::new();
        for &root in roots {
            if !enabled.contains(&root) {
                enabled.push(root);
            }
        }
        for name in &distinct {
            let found: Vec<ModuleId> = match name.as_str() {
                modules::ALL_SYSTEM => self
                    .modules()
                    .filter(|&m| self.is_system_module(m))
                    .collect(),
                modules::ALL_MODULE_PATH => self
                    .modules()
                    .filter(|&m| {
                        matches!(
                            self.module_kind(m),
                            ModuleKind::Binary | ModuleKind::Automatic
                        ) && !self.is_system_module(m)
                    })
                    .collect(),
                _ if !modules::is_module_name(name) => Vec::new(),
                _ => self.module(name).into_iter().collect(),
            };
            for module in found {
                if !enabled.contains(&module) {
                    enabled.push(module);
                }
            }
        }
        let mut primary: Vec<ModuleId> = Vec::new();
        let mut secondary: Vec<ModuleId> = Vec::new();
        for &module in &enabled {
            if roots.contains(&module) {
                primary.push(module);
            } else {
                secondary.push(module);
            }
        }
        let mut out: Vec<ModuleId> = Vec::new();
        let mut seen = FxHashSet::default();
        if let Some(base) = self.module("java.base")
            && seen.insert(base)
        {
            out.push(base);
        }
        while let Some((current, is_primary)) = primary
            .pop()
            .map(|m| (m, true))
            .or_else(|| secondary.pop().map(|m| (m, false)))
        {
            if !self.in_graph(current) || !seen.insert(current) {
                continue;
            }
            out.push(current);
            if current == ModuleId::UNNAMED || self.module_kind(current) == ModuleKind::Automatic {
                continue;
            }
            let Ok(Some(info)) = self.module_info(current) else {
                continue;
            };
            for require in &info.requires {
                if require.module.as_str() == "java.base" {
                    continue;
                }
                let Some(dep) = self.module(require.module.as_str()) else {
                    continue;
                };
                if !self.in_graph(dep) {
                    continue;
                }
                let transitive = require.flags.contains(crate::Flags(0x0020));
                if (transitive && is_primary) || roots.contains(&current) {
                    primary.push(dep);
                } else {
                    secondary.push(dep);
                }
            }
        }
        if seen.insert(ModuleId::UNNAMED) {
            out.push(ModuleId::UNNAMED);
        }
        for module in self.modules() {
            if self.graph().modules.contains(&module) && seen.insert(module) {
                out.push(module);
            }
        }
        out
    }

    pub fn completion_order(&self, roots: &[ModuleId]) -> Vec<ModuleId> {
        self.transitive_closure_order(roots)
    }

    pub fn completed_modules(&self, roots: &[ModuleId], whole_graph: bool) -> Vec<ModuleId> {
        self.collect_completed(roots, whole_graph, false)
    }

    pub fn recovered_completed_modules(
        &self,
        roots: &[ModuleId],
        whole_graph: bool,
    ) -> Vec<ModuleId> {
        self.collect_completed(roots, whole_graph, true)
    }

    fn collect_completed(
        &self,
        roots: &[ModuleId],
        whole_graph: bool,
        recovered_only: bool,
    ) -> Vec<ModuleId> {
        if !self.modular {
            return Vec::new();
        }
        fn visit(
            model: &Model,
            module: ModuleId,
            seen: &mut FxHashSet<ModuleId>,
            out: &mut Vec<ModuleId>,
        ) {
            if !seen.insert(module) {
                return;
            }
            if model.module_kind(module) != ModuleKind::Automatic {
                let mut deps = model.declared_requires(module);
                for added in &model.module_options.add_reads {
                    if added.module.as_str() != model.module_name(module).as_str() {
                        continue;
                    }
                    for target in &added.targets {
                        if target.as_str() != modules::ALL_UNNAMED
                            && let Some(dep) = model.module(target.as_str())
                            && !deps.contains(&dep)
                        {
                            deps.push(dep);
                        }
                    }
                }
                for dep in deps {
                    if model.in_graph(dep) {
                        visit(model, dep, seen, out);
                    }
                }
            }
            out.push(module);
        }
        let mut seen = FxHashSet::default();
        let mut out = Vec::new();
        let visit_all = |model: &Model, seen: &mut FxHashSet<ModuleId>, out: &mut Vec<ModuleId>| {
            let mut all: Vec<ModuleId> = model.graph().modules.iter().copied().collect();
            all.sort_by(|&a, &b| {
                model
                    .module_name(a)
                    .as_str()
                    .cmp(model.module_name(b).as_str())
            });
            for m in all {
                visit(model, m, seen, out);
            }
        };
        if whole_graph && !roots.contains(&ModuleId::UNNAMED) {
            for module in self.transitive_closure_order(roots) {
                visit(self, module, &mut seen, &mut out);
            }
        } else if whole_graph || roots.contains(&ModuleId::UNNAMED) {
            visit_all(self, &mut seen, &mut out);
        } else {
            for &root in roots {
                visit(self, root, &mut seen, &mut out);
            }
            let reads_unnamed = out.iter().any(|&m| {
                m != ModuleId::UNNAMED
                    && self.module_kind(m) != ModuleKind::Automatic
                    && self.module_options.add_reads.iter().any(|added| {
                        added.module.as_str() == self.module_name(m).as_str()
                            && added
                                .targets
                                .iter()
                                .any(|t| t.as_str() == modules::ALL_UNNAMED)
                    })
            });
            if reads_unnamed {
                visit_all(self, &mut seen, &mut out);
            }
        }
        if !recovered_only {
            return out;
        }
        let mut recovered: Vec<ModuleId> = self.recovered_modules.lock().iter().copied().collect();
        recovered.sort_by(|&a, &b| {
            self.module_name(a)
                .as_str()
                .cmp(self.module_name(b).as_str())
        });
        let mut extra = Vec::new();
        for module in recovered {
            visit(self, module, &mut seen, &mut extra);
        }
        extra
    }

    pub fn accessible_exporters(&self, module: ModuleId, package: Symbol) -> Vec<ModuleId> {
        if !self.modular {
            return Vec::new();
        }
        let readable = self.readable_in_order(module);
        let mut out: Vec<ModuleId> = readable
            .iter()
            .copied()
            .filter(|&rm| {
                self.accessible_exported_packages(module, rm)
                    .contains(&package)
            })
            .collect();
        let to_name = if module == ModuleId::UNNAMED {
            None
        } else {
            Some(self.module_name(module))
        };
        for e in &self.module_options.add_exports {
            if Symbol::intern(&e.package) != package {
                continue;
            }
            let Some(from) = self.module(e.module.as_str()) else {
                continue;
            };
            if !readable.contains(&from) || out.contains(&from) {
                continue;
            }
            let matches = e.targets.iter().any(|t| match to_name {
                None => t.as_str() == modules::ALL_UNNAMED,
                Some(n) => t.as_str() == n.as_str(),
            });
            if matches {
                out.push(from);
            }
        }
        out.sort_by_key(|m| self.module_name(*m).to_string());
        out
    }

    fn candidates(&self, package: Symbol) -> Arc<[ModuleId]> {
        if let Some(found) = self.package_modules.read().get(&package) {
            return found.clone();
        }
        let mut list: Vec<ModuleId> = match &self.platform {
            Some(platform) if self.modular => platform
                .package_modules(package.as_str())
                .unwrap_or_default()
                .iter()
                .filter_map(|m| self.module(m))
                .filter(|&m| self.module_kind(m) == ModuleKind::Platform)
                .collect(),
            _ => Vec::new(),
        };
        if let Some(local) = self.module_table().local_packages.get(&package) {
            for &m in local {
                if !list.contains(&m) {
                    list.push(m);
                }
            }
        }
        let modules: Arc<[ModuleId]> = list.into();
        if modules.is_empty() {
            return modules;
        }
        self.package_modules
            .write()
            .entry(package)
            .or_insert(modules)
            .clone()
    }

    pub fn package(&self, module: ModuleId, name: &str) -> PackageId {
        self.package_sym(module, Symbol::intern(name))
    }

    fn package_sym(&self, module: ModuleId, name: Symbol) -> PackageId {
        if let Some(&id) = self.package_ids.read().get(&(module, name)) {
            return id;
        }
        let mut ids = self.package_ids.write();
        *ids.entry((module, name)).or_insert_with(|| {
            PackageId(self.packages.push(PackageEntry {
                name,
                module,
                classes: OnceLock::new(),
            }))
        })
    }

    fn package_entry(&self, package: PackageId) -> &PackageEntry {
        self.packages
            .get(package.0)
            .unwrap_or_else(|| panic!("unknown {package:?}"))
    }

    pub fn package_name(&self, package: PackageId) -> Symbol {
        self.package_entry(package).name
    }

    pub fn package_module(&self, package: PackageId) -> ModuleId {
        self.package_entry(package).module
    }

    pub fn lookup_package(&self, from: ModuleId, name: &str) -> PackageId {
        self.lookup_package_sym(from, Symbol::intern(name))
    }

    fn lookup_package_sym(&self, from: ModuleId, name: Symbol) -> PackageId {
        if !self.modular || name.as_str().is_empty() {
            return self.package_sym(from, name);
        }
        if let Some(&id) = self.visible.read().get(&(from, name)) {
            return id;
        }
        match self.visible_owner(from, name) {
            Some(owner) => {
                let id = self.package_sym(owner, name);
                self.visible.write().insert((from, name), id);
                id
            }
            None => self.package_sym(from, name),
        }
    }

    pub fn package_in_dependency(&self, from: ModuleId, package: &str) -> Option<ModuleId> {
        if !self.modular || package.is_empty() {
            return None;
        }
        let package = Symbol::intern(package);
        let candidates = self.candidates(package);
        if candidates.iter().all(|&m| m == from) {
            return None;
        }
        let reads = self.reads(from);
        candidates.iter().copied().find(|&m| {
            m != from
                && m != ModuleId::UNNAMED
                && self.in_graph(m)
                && reads.contains(&m)
                && self.exports(m, package, from)
        })
    }

    fn visible_owner(&self, from: ModuleId, package: Symbol) -> Option<ModuleId> {
        let candidates = self.candidates(package);
        if candidates.contains(&from) {
            return Some(from);
        }
        let reads = self.reads(from);
        candidates
            .iter()
            .chain(self.output_owners(package).iter())
            .copied()
            .find(|&m| {
                m != from
                    && reads.contains(&m)
                    && self.readable_module(from, m)
                    && self.exports(m, package, from)
            })
            .or_else(|| self.output_package(from, package).then_some(from))
            .or_else(|| {
                (from != ModuleId::UNNAMED
                    && reads.contains(&ModuleId::UNNAMED)
                    && self.package_exists(self.package_sym(ModuleId::UNNAMED, package)))
                .then_some(ModuleId::UNNAMED)
            })
    }

    fn output_owners(&self, package: Symbol) -> Arc<[ModuleId]> {
        if let Some(found) = self.output_owners.read().get(&package) {
            return found.clone();
        }
        let output_modules = self.output_modules.get_or_init(|| {
            self.modules()
                .filter(|&m| {
                    let entry = self.module_entry(m);
                    entry.kind == ModuleKind::Source && entry.entry.is_some()
                })
                .collect()
        });
        let owners: Arc<[ModuleId]> = output_modules
            .iter()
            .copied()
            .filter(|&m| self.output_package(m, package))
            .collect();
        if owners.is_empty() {
            return owners;
        }
        self.output_owners
            .write()
            .entry(package)
            .or_insert(owners)
            .clone()
    }

    fn output_package(&self, module: ModuleId, package: Symbol) -> bool {
        let entry = self.module_entry(module);
        entry.kind == ModuleKind::Source
            && entry
                .entry
                .is_some_and(|e| self.class_path[e as usize].has_classes(package.as_str()))
    }

    pub fn package_classes(&self, package: PackageId) -> &[Symbol] {
        let entry = self.package_entry(package);
        entry.classes.get_or_init(|| {
            let name = entry.name.as_str();
            let mut out: Vec<String> = Vec::new();
            let module = self.module_entry(entry.module);
            for &e in &module.patch {
                out.extend(self.class_path[e as usize].classes(name));
            }
            if module.kind == ModuleKind::Unnamed && !self.modular {
                let before = self.platform_after.min(self.unnamed_entries);
                for cp in &self.class_path[..before] {
                    out.extend(cp.classes(name));
                }
            }
            if let Some(platform) = &self.platform {
                match module.kind {
                    ModuleKind::Platform => {
                        out.extend(
                            platform
                                .classes(Some(module.name.as_str()), name)
                                .unwrap_or_default(),
                        );
                    }
                    ModuleKind::Unnamed if !self.modular && !self.platform_replaced => {
                        out.extend(platform.classes(None, name).unwrap_or_default());
                    }
                    _ => {}
                }
            }
            if let Some(e) = module.entry {
                out.extend(self.class_path[e as usize].classes(name));
            }
            for dir in &module.source_dirs {
                out.extend(dir.sources(name));
            }
            if module.kind == ModuleKind::Unnamed {
                let start = if !self.modular {
                    self.platform_after.min(self.unnamed_entries)
                } else {
                    0
                };
                for cp in &self.class_path[start..self.unnamed_entries] {
                    out.extend(cp.classes(name));
                }
                for dir in &self.source_dirs {
                    out.extend(dir.sources(name));
                }
            }
            let mut seen = FxHashSet::default();
            out.into_iter()
                .filter(|c| seen.insert(c.clone()))
                .map(|c| Symbol::intern(&c))
                .collect()
        })
    }

    pub fn package_exists(&self, package: PackageId) -> bool {
        !self.package_classes(package).is_empty()
    }

    pub fn module_package_exists(&self, module: ModuleId, name: &str) -> bool {
        self.package_exists(self.package_sym(module, Symbol::intern(name)))
    }

    pub fn package_prefix_exists(&self, from: ModuleId, name: &str) -> bool {
        if self.package_exists(self.lookup_package(from, name)) {
            return true;
        }
        let prefix = format!("{name}/");
        if self
            .platform_packages()
            .iter()
            .any(|p| p.as_str().starts_with(&prefix))
        {
            return true;
        }
        if self
            .module_table()
            .local_packages
            .keys()
            .any(|p| p.as_str().starts_with(&prefix))
        {
            return true;
        }
        self.class_path[..self.unnamed_entries]
            .iter()
            .any(|e| e.has_package_prefix(name))
    }

    pub fn user_package_prefix_exists(&self, name: &str) -> bool {
        let prefix = format!("{name}/");
        self.module_table()
            .local_packages
            .keys()
            .any(|p| p.as_str().starts_with(&prefix))
            || self.class_path[..self.unnamed_entries]
                .iter()
                .any(|e| e.has_package_prefix(name))
    }

    pub fn platform_packages(&self) -> &[Symbol] {
        self.platform_packages.get_or_init(|| match &self.platform {
            Some(platform) if !self.platform_replaced => platform
                .packages()
                .unwrap_or_default()
                .iter()
                .map(|p| Symbol::intern(p))
                .collect(),
            _ => Box::new([]),
        })
    }

    pub fn find_binary_class(&self, from: ModuleId, internal_name: &str) -> Option<ClassId> {
        let package = self.lookup_package_sym(from, Symbol::intern(split_package(internal_name)));
        let module = self.module_entry(self.package_module(package));
        if crate::classpath::find_source(&module.source_dirs, internal_name).is_some()
            || (self.search.is_empty()
                && crate::classpath::find_source(&self.source_dirs, internal_name).is_some())
            || (!self.search.is_empty() && self.search(internal_name).1.is_some())
        {
            return None;
        }
        let id = self.enter_class(from, internal_name);
        matches!(
            self.source(id),
            ClassSource::Platform | ClassSource::ClassPath(_)
        )
        .then_some(id)
    }

    pub fn class_entered(&self, module: ModuleId, internal_name: &str) -> bool {
        let name = Symbol::intern(internal_name);
        self.class_refs.read().contains_key(&(module, name))
            || self.class_ids.read().contains_key(&(module, name))
    }

    pub fn enter_class(&self, from: ModuleId, internal_name: &str) -> ClassId {
        self.enter_class_sym(from, Symbol::intern(internal_name))
    }

    pub fn enter_class_in(&self, owner: Option<ClassId>, internal_name: &str) -> ClassId {
        self.enter_class_sym_in(
            owner.map(|c| self.class_module(c)),
            Symbol::intern(internal_name),
        )
    }

    fn enter_class_sym_in(&self, owner_module: Option<ModuleId>, name: Symbol) -> ClassId {
        let definitions = self.definitions();
        if !self.completion_reads_tracked()
            && let Some(&(at, id)) = self.owner_refs.read().get(&(owner_module, name))
            && at == definitions
        {
            return id;
        }
        let from = owner_module.unwrap_or(ModuleId::UNNAMED);
        let package_name = Symbol::intern(split_package(name.as_str()));
        let mut modules: Vec<ModuleId> = Vec::new();
        if owner_module == Some(ModuleId::UNNAMED)
            && self.modular
            && !package_name.as_str().is_empty()
            && let Some(m) = self.visible_owner(from, package_name)
            && !modules.contains(&m)
        {
            modules.push(m);
        }
        if let Some(m) = owner_module
            && !modules.contains(&m)
        {
            modules.push(m);
        }
        if self.modular && !package_name.as_str().is_empty() {
            if let Some(m) = self.visible_owner(from, package_name)
                && !modules.contains(&m)
            {
                modules.push(m);
            }
            for &m in self.candidates(package_name).iter() {
                if !modules.contains(&m) {
                    modules.push(m);
                }
            }
            for &m in self.output_owners(package_name).iter() {
                if !modules.contains(&m) {
                    modules.push(m);
                }
            }
        }
        if !modules.contains(&ModuleId::UNNAMED) {
            modules.push(ModuleId::UNNAMED);
        }
        for m in modules {
            if self.class_present_in(m, name) {
                let package = self.package_sym(m, package_name);
                let id = self.canonical_class(m, name, package);
                let id = self.remember_ref(from, m, name, id, false);
                self.owner_refs
                    .write()
                    .insert((owner_module, name), (definitions, id));
                return id;
            }
        }
        let package = self.lookup_package_sym(from, package_name);
        let module = self.package_module(package);
        let id = self.canonical_class(module, name, package);
        self.remember_ref(from, module, name, id, false)
    }

    pub(crate) fn enter_class_sym(&self, from: ModuleId, name: Symbol) -> ClassId {
        if let Some(&id) = self.class_refs.read().get(&(from, name)) {
            return id;
        }
        let package_name = Symbol::intern(split_package(name.as_str()));
        let package = self.lookup_package_sym(from, package_name);
        let module = self.package_module(package);
        if self.modular && !package_name.as_str().is_empty() && !self.class_present_in(module, name)
        {
            let reads = self.reads(from);
            let mut tried = vec![module];
            for &m in self
                .candidates(package_name)
                .iter()
                .chain(self.output_owners(package_name).iter())
            {
                if tried.contains(&m)
                    || !reads.contains(&m)
                    || !self.readable_module(from, m)
                    || !self.exports(m, package_name, from)
                {
                    continue;
                }
                tried.push(m);
                if self.class_present_in(m, name) {
                    let other = self.package_sym(m, package_name);
                    let id = self.canonical_class(m, name, other);
                    return self.remember_ref(from, m, name, id, false);
                }
            }
        }
        let id = self.canonical_class(module, name, package);
        self.remember_ref(from, module, name, id, true)
    }

    fn remember_ref(
        &self,
        from: ModuleId,
        module: ModuleId,
        name: Symbol,
        id: ClassId,
        keep_existing: bool,
    ) -> ClassId {
        let ids = self.class_ids.read();
        let id = ids.get(&(module, name)).copied().unwrap_or(id);
        let mut refs = self.class_refs.write();
        if keep_existing {
            *refs.entry((from, name)).or_insert(id)
        } else {
            refs.insert((from, name), id);
            id
        }
    }

    fn canonical_class(&self, module: ModuleId, name: Symbol, package: PackageId) -> ClassId {
        if let Some(&id) = self.class_ids.read().get(&(module, name)) {
            return id;
        }
        *self
            .class_ids
            .write()
            .entry((module, name))
            .or_insert_with(|| ClassId(self.classes.push(ClassEntry::new(name, module, package))))
    }

    pub fn define_class(
        &self,
        module: ModuleId,
        internal_name: &str,
        source: ClassSource,
    ) -> Result<ClassId> {
        let name = Symbol::intern(internal_name);
        let package = self.package_sym(module, Symbol::intern(split_package(internal_name)));
        let already = || {
            Error::new(
                ErrorKind::AlreadyDefined,
                format!("class {internal_name} is already defined"),
            )
        };
        let id = self.canonical_class(module, name, package);
        let entry = self.class_entry(id);
        let _completing = entry.completing.lock();
        let mut ids = self.class_ids.write();
        if ids.get(&(module, name)) != Some(&id) {
            return Err(already());
        }
        if entry.module != module || entry.name != name {
            return Err(already());
        }
        if entry.defined.get().is_some()
            || entry
                .located
                .get()
                .is_some_and(|s| !matches!(s, ClassSource::Missing | ClassSource::ClassPath(_)))
        {
            return Err(already());
        }
        if !entry.located_info.get().is_some_and(Result::is_ok) {
            entry.defined.set(source).map_err(|_| already())?;
            self.definitions.fetch_add(1, Ordering::Release);
            return Ok(id);
        }
        let fresh = ClassId(self.classes.push(ClassEntry::new(name, module, package)));
        ids.insert((module, name), fresh);
        self.class_entry(fresh)
            .defined
            .set(source)
            .map_err(|_| already())?;
        self.class_refs.write().retain(|_, found| *found != id);
        self.definitions.fetch_add(1, Ordering::Release);
        Ok(fresh)
    }

    pub fn definitions(&self) -> u32 {
        self.definitions.load(Ordering::Acquire)
    }

    pub fn find_class(&self, from: ModuleId, internal_name: &str) -> Option<ClassId> {
        let id = self.enter_class(from, internal_name);
        self.exists(id).then_some(id)
    }

    pub fn is_defined(&self, module: ModuleId, internal_name: &str) -> bool {
        let name = Symbol::intern(internal_name);
        let id = self.class_ids.read().get(&(module, name)).copied();
        id.is_some_and(|id| self.class_entry(id).defined.get().is_some())
    }

    pub fn find(&self, internal_name: &str) -> Option<ClassId> {
        self.find_class(ModuleId::UNNAMED, internal_name)
    }

    fn class_entry(&self, class: ClassId) -> &ClassEntry {
        self.classes
            .get(class.0)
            .unwrap_or_else(|| panic!("unknown {class:?}"))
    }

    #[inline(always)]
    pub fn hierarchy_known_complete(&self, class: ClassId) -> bool {
        self.complete_hierarchies.contains(class)
    }

    pub fn mark_hierarchy_complete(&self, class: ClassId) {
        self.complete_hierarchies.insert(class);
    }

    #[inline(always)]
    pub fn is_missing(&self, class: ClassId) -> bool {
        !self.found_classes.contains(class) && self.first_missing_check(class)
    }

    #[cold]
    #[inline(never)]
    fn first_missing_check(&self, class: ClassId) -> bool {
        let missing = matches!(self.source(class), ClassSource::Missing);
        if !missing {
            self.found_classes.insert(class);
        }
        missing
    }

    pub fn header_known_complete(&self, class: ClassId) -> bool {
        self.complete_headers.contains(class)
    }

    pub fn mark_headers_complete(&self, classes: impl IntoIterator<Item = ClassId>) {
        if !self.orders_reads() {
            for class in classes {
                self.complete_headers.insert(class);
            }
        }
    }

    #[inline]
    pub fn is_known_unreported(&self, class: ClassId) -> bool {
        self.unreported_classes.contains(class) && !self.orders_reads()
    }

    #[inline]
    pub fn was_unreported(&self, class: ClassId) -> bool {
        self.unreported_classes.contains(class) && !self.has_newer.load(Ordering::Acquire)
    }

    pub fn mark_unreported(&self, class: ClassId) {
        self.unreported_classes.insert(class);
    }

    fn orders_reads(&self) -> bool {
        self.tracks_reads() || self.has_newer.load(Ordering::Acquire)
    }

    pub fn hierarchy_read_complete(&self, class: ClassId) -> bool {
        if self.orders_reads() {
            return false;
        }
        let mut walked = vec![class];
        let mut next = 0;
        while let Some(&current) = walked.get(next) {
            next += 1;
            let entry = self.class_entry(current);
            if entry.defined.get().is_some()
                || !matches!(
                    entry.located.get(),
                    Some(ClassSource::Platform | ClassSource::ClassPath(_) | ClassSource::Bytes(_))
                )
            {
                return false;
            }
            let Some(Ok(info)) = entry.located_info.get() else {
                return false;
            };
            for supertype in info.supertype_ids() {
                if !walked.contains(&supertype) {
                    walked.push(supertype);
                }
            }
        }
        for class in walked {
            self.complete_hierarchies.insert(class);
        }
        true
    }

    pub fn mark_abstract_enum(&self, class: ClassId) {
        self.abstract_enums.write().insert(class);
    }

    pub fn is_abstract_enum(&self, class: ClassId) -> bool {
        self.abstract_enums.read().contains(&class)
    }

    pub fn class_name(&self, class: ClassId) -> Symbol {
        self.class_entry(class).name
    }

    pub fn class_file_bytes(&self, class: ClassId) -> Option<Vec<u8>> {
        let name = self.class_name(class);
        match self.source(class) {
            ClassSource::ClassPath(i) => self.class_path[*i as usize].read(name.as_str()).ok()?,
            ClassSource::Platform => {
                let module = self.module_entry(self.class_entry(class).module).name;
                Some(
                    self.platform
                        .as_ref()?
                        .class(module.as_str(), name.as_str())
                        .ok()??
                        .into_owned(),
                )
            }
            ClassSource::Bytes(b) => Some(b.to_vec()),
            _ => None,
        }
    }

    pub fn class_file_parameter_names(
        &self,
        class: ClassId,
        method: &MethodInfo,
    ) -> Vec<(Symbol, bool)> {
        let mut mp: Vec<(Option<Symbol>, u16)> = Vec::new();
        let mut lvt: FxHashMap<u16, Symbol> = FxHashMap::default();
        let mut desc_width = 0usize;
        if let Ok(desc) = merapi_classfile::MethodDescriptor::parse(method.descriptor.as_str()) {
            desc_width = desc
                .parameters
                .iter()
                .map(|p| {
                    let wide = p.dimensions == 0
                        && matches!(
                            p.element,
                            merapi_classfile::ElementType::Base(
                                merapi_classfile::BaseType::Long
                                    | merapi_classfile::BaseType::Double
                            )
                        );
                    if wide { 2 } else { 1 }
                })
                .sum();
        }
        if let Some(bytes) = self.class_file_bytes(class)
            && let Ok(cf) = merapi_classfile::ClassFile::parse(&bytes)
        {
            let cp = &cf.constant_pool;
            let found = cf.methods.iter().find(|m| {
                m.name(cp)
                    .is_ok_and(|n| n.as_bytes() == method.name.as_str().as_bytes())
                    && m.descriptor(cp)
                        .is_ok_and(|d| d.as_bytes() == method.descriptor.as_str().as_bytes())
            });
            for raw in found.iter().flat_map(|m| m.attributes.iter()) {
                match raw.decode(cp) {
                    Ok(merapi_classfile::Attribute::MethodParameters(table)) => {
                        mp = table
                            .iter()
                            .filter(|p| p.access_flags & 0x9000 == 0)
                            .map(|p| {
                                let name = (p.name != 0)
                                    .then(|| cp.utf8(p.name).ok())
                                    .flatten()
                                    .map(|n| Symbol::intern(&n.to_str_lossy()));
                                (name, p.access_flags)
                            })
                            .collect();
                    }
                    Ok(merapi_classfile::Attribute::Code(code)) => {
                        for raw in code.attributes.iter() {
                            if let Ok(merapi_classfile::Attribute::LocalVariableTable(t)) =
                                raw.decode(cp)
                            {
                                for e in t.iter().filter(|e| e.start_pc == 0) {
                                    if let Ok(n) = cp.utf8(e.name) {
                                        lvt.insert(e.index, Symbol::intern(&n.to_str_lossy()));
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        let width = |t: &crate::types::Type| match t {
            crate::types::Type::Primitive(
                crate::types::PrimitiveType::Long | crate::types::PrimitiveType::Double,
            ) => 2,
            _ => 1,
        };
        let params_width: usize = method.params.iter().map(width).sum();
        let mut lvt_index = usize::from(!method.flags.contains(crate::Flags::STATIC))
            + desc_width.saturating_sub(params_width);
        let mut out: Vec<(Symbol, bool)> = Vec::new();
        for (k, t) in method.params.iter().enumerate() {
            let flags = mp.get(k).map_or(0, |p| p.1);
            let name = mp
                .get(k)
                .and_then(|p| p.0)
                .or_else(|| lvt.get(&(lvt_index as u16)).copied())
                .unwrap_or_else(|| {
                    let mut prefix = String::from("arg");
                    loop {
                        let candidate = Symbol::intern(&format!("{prefix}{}", out.len()));
                        if !out.iter().any(|(n, _)| *n == candidate) {
                            break candidate;
                        }
                        prefix.push('$');
                    }
                });
            out.push((name, flags & 0x0010 != 0));
            lvt_index += width(t);
        }
        out
    }

    pub fn class_file_annotation_types(&self, class: ClassId) -> Option<Vec<Symbol>> {
        let bytes = self.class_file_bytes(class)?;
        let cf = merapi_classfile::ClassFile::parse(&bytes).ok()?;
        let cp = &cf.constant_pool;
        let mut out = Vec::new();
        for raw in cf.attributes.iter() {
            match raw.decode(cp).ok()? {
                merapi_classfile::Attribute::RuntimeVisibleAnnotations(list)
                | merapi_classfile::Attribute::RuntimeInvisibleAnnotations(list) => {
                    for a in list.iter() {
                        let a = a.ok()?;
                        let descriptor = cp.utf8(a.type_index).ok()?.to_str_lossy().to_string();
                        let name = descriptor.strip_prefix('L')?.strip_suffix(';')?;
                        out.push(Symbol::intern(name));
                    }
                }
                _ => {}
            }
        }
        Some(out)
    }

    pub fn preview_feature(&self, class: ClassId, member: Option<(&str, &str)>) -> Option<String> {
        const FEATURE: &str = "jdk/internal/javac/PreviewFeature$Feature";
        let bytes = self.class_file_bytes(class)?;
        let cf = merapi_classfile::ClassFile::parse(&bytes).ok()?;
        let cp = &cf.constant_pool;
        let constant = match member {
            None => crate::reader::preview_feature(cp, &cf.attributes)?,
            Some((name, descriptor)) => {
                let same = |index: u16, text: &str| {
                    cp.utf8(index)
                        .is_ok_and(|t| t.as_bytes() == text.as_bytes())
                };
                let mut methods = cf.methods.iter();
                let method = methods
                    .find(|m| same(m.name_index, name) && same(m.descriptor_index, descriptor))?;
                crate::reader::preview_feature(cp, &method.attributes)?
            }
        };
        let title = || {
            let features = self.enter_class_in(Some(class), FEATURE);
            let bytes = self.class_file_bytes(features)?;
            let cf = merapi_classfile::ClassFile::parse(&bytes).ok()?;
            let cp = &cf.constant_pool;
            let mut fields = cf.fields.iter();
            let field = fields.find(|f| {
                cp.utf8(f.name_index)
                    .is_ok_and(|n| n.as_bytes() == constant.as_bytes())
            })?;
            crate::reader::preview_title(cp, &field.attributes)
        };
        Some(title().unwrap_or_else(|| "null".to_string()))
    }

    pub fn deprecated_since(
        &self,
        class: ClassId,
        member: Option<(&str, Option<&str>)>,
    ) -> Option<String> {
        let bytes = self.class_file_bytes(class)?;
        let cf = merapi_classfile::ClassFile::parse(&bytes).ok()?;
        let cp = &cf.constant_pool;
        let Some((name, descriptor)) = member else {
            return crate::reader::deprecated_since(cp, &cf.attributes);
        };
        let named = |m: &merapi_classfile::Member<'_>| {
            let same = |index: u16, text: &str| {
                cp.utf8(index)
                    .is_ok_and(|t| t.as_bytes() == text.as_bytes())
            };
            same(m.name_index, name) && descriptor.is_none_or(|d| same(m.descriptor_index, d))
        };
        let mut members = cf.methods.iter().chain(cf.fields.iter());
        let member = members.find(named)?;
        crate::reader::deprecated_since(cp, &member.attributes)
    }

    pub(crate) fn class_file_signature(&self, class: ClassId) -> Option<String> {
        let bytes = self.class_file_bytes(class)?;
        let cf = merapi_classfile::ClassFile::parse(&bytes).ok()?;
        let cp = &cf.constant_pool;
        cf.attributes
            .iter()
            .find_map(|raw| match raw.decode(cp).ok()? {
                merapi_classfile::Attribute::Signature(index) => {
                    cp.utf8(index).ok().map(|t| t.to_str_lossy().to_string())
                }
                _ => None,
            })
    }

    pub(crate) fn only_probed(&self, class: ClassId) -> bool {
        self.class_entry(class).first_read.load(Ordering::Relaxed) >= SPECULATED_READ
    }

    pub(crate) fn first_read(&self, class: ClassId) -> u64 {
        match self.class_entry(class).first_read.load(Ordering::Relaxed) {
            LATE_READ | SPECULATED_READ => u64::MAX,
            key => key,
        }
    }

    pub fn completion_failed(&self, class: ClassId) -> bool {
        self.class_entry(class)
            .info_cell()
            .get()
            .is_some_and(|r| r.is_err())
    }

    pub fn completed_bad(&self, class: ClassId) -> Option<bool> {
        self.class_entry(class)
            .info_cell()
            .get()
            .map(|r| r.as_ref().is_err_and(|e| e.detail.is_some()))
    }

    pub fn class_module(&self, class: ClassId) -> ModuleId {
        self.class_entry(class).module
    }

    pub fn class_package(&self, class: ClassId) -> PackageId {
        self.class_entry(class).package
    }

    pub fn class_count(&self) -> usize {
        self.classes.len() as usize
    }

    pub fn source(&self, class: ClassId) -> &ClassSource {
        let entry = self.class_entry(class);
        match entry.defined.get() {
            Some(source) => source,
            None => entry.located.get_or_init(|| self.locate(entry)),
        }
    }

    pub fn may_be_annotation_enum(&self, class: ClassId) -> bool {
        let name = self.class_name(class).as_str();
        let base = name.rfind('/').map_or(0, |i| i + 1);
        let end = name[base..].find('$').filter(|&i| i > 0);
        let outer = Symbol::intern(end.map_or(name, |i| &name[..base + i]));
        let mut known = self.enum_citations.lock();
        *known.entry(outer).or_insert_with(|| {
            let descriptor = format!("L{}", outer.as_str());
            let platform = |e: &&Entry| !e.path().ends_with("ct.sym");
            let mut entries = self.class_path.iter().filter(platform);
            entries.any(|e| e.any_class(&|bytes| cites_enum(bytes, descriptor.as_bytes())))
        })
    }

    pub fn class_available(&self, module: ModuleId, internal: &str) -> bool {
        let (source, pending) = self.locate_name(module, Symbol::intern(internal));
        !matches!(source, ClassSource::Missing) || pending.is_some()
    }

    pub fn missing_owners(&self, class: ClassId) -> Vec<MissingOwner> {
        let Ok(info) = self.complete(class) else {
            return Vec::new();
        };
        let crate::Nesting::Member { outer } = info.nesting else {
            return Vec::new();
        };
        let module = self.class_module(class);
        let available = |name: &str| {
            self.is_defined(module, name)
                || (self.class_available(module, name)
                    && self.bad_source_named(module, name).is_none())
        };
        let present = |c: ClassId| -> Option<bool> {
            let entry = self.class_entry(c);
            if entry.defined.get().is_some() {
                return Some(true);
            }
            if entry
                .located
                .get()
                .is_some_and(|l| !matches!(l, ClassSource::Missing))
            {
                return Some(true);
            }
            if self
                .bad_source_named(entry.module, entry.name.as_str())
                .is_some()
            {
                return Some(false);
            }
            match self.locate_name(entry.module, entry.name) {
                (_, Some(path)) => {
                    let mut owners = self.owner_sources.lock();
                    if !owners.iter().any(|(n, p)| *n == entry.name && *p == path) {
                        owners.push((entry.name, path));
                    }
                    None
                }
                (ClassSource::Missing, None) => Some(false),
                _ => Some(true),
            }
        };
        let mut first = outer;
        for _ in 0..64 {
            match present(first) {
                Some(true) => {}
                Some(false) => break,
                None => return Vec::new(),
            }
            match self.complete(first).map(|i| &i.nesting) {
                Ok(crate::Nesting::Member { outer }) => first = *outer,
                _ => return Vec::new(),
            }
        }
        let outer_name = self.class_name(first);
        if available(outer_name.as_str()) {
            return Vec::new();
        }
        let table = match self.source(class) {
            ClassSource::ClassPath(i) => {
                match self.class_path[*i as usize].read(self.class_name(class).as_str()) {
                    Ok(Some(bytes)) => reader::inner_class_outers(&bytes),
                    _ => Vec::new(),
                }
            }
            _ => Vec::new(),
        };
        let mut chain: Vec<(String, String)> = Vec::new();
        let mut next = Some(outer_name.as_str().to_string());
        while let Some(name) = next.take() {
            if chain.iter().any(|(n, _)| *n == name) || chain.len() > 64 {
                break;
            }
            let entry = table.iter().find(|(inner, _, _)| *inner == name);
            let simple = match entry {
                Some((_, Some(_), simple)) if !simple.is_empty() => simple.clone(),
                _ => {
                    chain.push((name.clone(), String::new()));
                    break;
                }
            };
            next = entry.and_then(|(_, o, _)| o.clone());
            chain.push((name, simple));
        }
        let mut out: Vec<MissingOwner> = Vec::new();
        let mut full = String::new();
        for (flat, simple) in chain.into_iter().rev() {
            let (full_name, simple_name) = if simple.is_empty() || full.is_empty() {
                let dotted = flat.replace('/', ".");
                let simple = dotted.rsplit('.').next().unwrap_or_default().to_string();
                (dotted, simple)
            } else {
                (format!("{full}.{simple}"), simple)
            };
            full = full_name.clone();
            if !available(&flat) {
                let flat = Symbol::intern(&flat);
                out.push(MissingOwner {
                    flat,
                    full: full_name,
                    simple: simple_name,
                    bad_source: self.bad_source_named(module, flat.as_str()),
                });
            }
        }
        out
    }

    pub fn exists(&self, class: ClassId) -> bool {
        !matches!(self.source(class), ClassSource::Missing)
    }

    fn locate(&self, entry: &ClassEntry) -> ClassSource {
        let (source, pending) = self.locate_name(entry.module, entry.name);
        if let Some(path) = pending {
            self.request_source(entry.name, path);
        }
        source
    }

    fn search(&self, name: &str) -> (ClassSource, Option<PathBuf>) {
        let mut suggested: Option<(AccessRestriction, (ClassSource, Option<PathBuf>))> = None;
        for entry in &self.search {
            let Some(answer) = self.search_entry(entry, name) else {
                continue;
            };
            let rules = entry.rules.as_ref();
            let Some(restriction) = rules.and_then(|r| r.violated(name)) else {
                return answer;
            };
            if suggested
                .as_ref()
                .is_none_or(|(s, _)| restriction.rank() < s.rank())
            {
                if restriction.kind != AccessKind::ForbiddenUnlessBetter {
                    return answer;
                }
                suggested = Some((restriction, answer));
            }
        }
        suggested.map_or((ClassSource::Missing, None), |(_, answer)| answer)
    }

    fn search_entry(&self, entry: &Search, name: &str) -> Option<(ClassSource, Option<PathBuf>)> {
        if entry.platform {
            let platform = self
                .platform
                .as_ref()
                .filter(|_| !self.modular && !self.platform_replaced)?;
            let data = platform.find_class(name).ok()??;
            return Some((ClassSource::Bytes(Arc::from(&*data.bytes)), None));
        }
        if name.is_empty() {
            return None;
        }
        let class = entry
            .class
            .filter(|&i| self.class_path[i as usize].contains(name));
        let file = || format!("{name}.java");
        let source = match entry.sources.as_ref() {
            Some(SearchSources::Directory(dir)) => dir.file(&file()),
            Some(SearchSources::Archive(archive)) => {
                let file = file();
                archive.contains(&file).then(|| PathBuf::from(file))
            }
            None => None,
        };
        if let Some(source) = source
            && self.ecj_source_wins(&source, class, name)
        {
            return Some((ClassSource::Missing, Some(source)));
        }
        class.map(|i| (ClassSource::ClassPath(i), None))
    }

    pub fn restricts_access(&self) -> bool {
        self.search.iter().any(|entry| entry.rules.is_some())
    }

    pub fn class_access_restriction(&self, class: ClassId) -> Option<AccessRestriction> {
        let mut entries = self.search.iter();
        let entry = match self.source(class) {
            ClassSource::ClassPath(i) => entries.find(|entry| entry.class == Some(*i))?,
            ClassSource::Platform | ClassSource::Bytes(_) => entries.find(|e| e.platform)?,
            _ => return None,
        };
        let rules = entry.rules.as_ref()?;
        rules.violated(self.class_name(class).as_str())
    }

    pub fn in_directory(&self, class: ClassId) -> bool {
        match self.source(class) {
            ClassSource::ClassPath(i) => {
                matches!(self.class_path[*i as usize], Entry::Directory(_))
            }
            _ => false,
        }
    }

    pub fn source_entry(&self, file: &std::path::Path, package: &str) -> Option<(usize, String)> {
        let name = file.file_stem()?.to_str()?;
        let name = match package.is_empty() {
            true => name.to_string(),
            false => format!("{package}/{name}"),
        };
        let relative = format!("{name}.java");
        let index = self.search.iter().position(|entry| match &entry.sources {
            Some(SearchSources::Directory(dir)) => dir.path().join(&relative) == file,
            Some(SearchSources::Archive(archive)) => {
                file == std::path::Path::new(&relative) && archive.contains(&relative)
            }
            None => false,
        })?;
        Some((index, name))
    }

    pub fn source_access_restriction(
        &self,
        file: &std::path::Path,
        package: &str,
    ) -> Option<AccessRestriction> {
        let (index, name) = self.source_entry(file, package)?;
        self.search[index].rules.as_ref()?.violated(&name)
    }

    pub fn archived_source(&self, file: &std::path::Path) -> Option<Vec<u8>> {
        let relative = file.to_str()?;
        self.search.iter().find_map(|entry| match &entry.sources {
            Some(SearchSources::Archive(archive)) => archive.read(relative),
            _ => None,
        })
    }

    fn locate_name(&self, module_id: ModuleId, name: Symbol) -> (ClassSource, Option<PathBuf>) {
        let name = name.as_str();
        let module = self.module_entry(module_id);
        if module.kind == ModuleKind::Unnamed && self.known_file_names.contains(name) {
            return (ClassSource::Missing, None);
        }
        if let Some(i) = module
            .patch
            .iter()
            .copied()
            .find(|&e| self.class_path[e as usize].contains(name))
        {
            return (ClassSource::ClassPath(i), None);
        }
        if module.kind == ModuleKind::Source
            && let Some(e) = module.entry
            && self.class_path[e as usize].contains(name)
        {
            return (ClassSource::ClassPath(e), None);
        }
        if !module.source_dirs.is_empty()
            && let Some(source) = crate::classpath::find_source(&module.source_dirs, name)
        {
            return (ClassSource::Missing, Some(source));
        }
        if let Some(e) = module.entry {
            if self.class_path[e as usize].contains(name) {
                return (ClassSource::ClassPath(e), None);
            }
            return (ClassSource::Missing, None);
        }
        if module.kind == ModuleKind::Unnamed && !self.search.is_empty() {
            return self.search(name);
        }
        if module.kind == ModuleKind::Unnamed && !self.modular && self.platform_after > 0 {
            let before = self.platform_after.min(self.unnamed_entries);
            let entries = &self.class_path[..before];
            let found = entries.iter().position(|e| e.contains(name));
            if (found.is_some() || self.user_paths_first)
                && let Some(source) = self.find_source(name)
                && self.source_wins(found, name)
            {
                return (ClassSource::Missing, Some(source));
            }
            if let Some(i) = found {
                return (ClassSource::ClassPath(i as u32), None);
            }
        }
        if let Some(platform) = &self.platform {
            match module.kind {
                ModuleKind::Platform => {
                    if let Some(image) = platform.image() {
                        if matches!(
                            image.find_resource(module.name.as_str(), &format!("{name}.class")),
                            Ok(Some(_))
                        ) {
                            return (ClassSource::Platform, None);
                        }
                        return (ClassSource::Missing, None);
                    }
                    return (
                        match platform.class(module.name.as_str(), name) {
                            Ok(Some(bytes)) => ClassSource::Bytes(Arc::from(&*bytes)),
                            _ => ClassSource::Missing,
                        },
                        None,
                    );
                }
                ModuleKind::Unnamed if !self.modular && !self.platform_replaced => {
                    if let Ok(Some(data)) = platform.find_class(name) {
                        return (ClassSource::Bytes(Arc::from(&*data.bytes)), None);
                    }
                }
                _ => {}
            }
        }
        if module.kind == ModuleKind::Unnamed {
            let start = if !self.modular {
                self.platform_after.min(self.unnamed_entries)
            } else {
                0
            };
            let entries = &self.class_path[start..self.unnamed_entries];
            let found = entries
                .iter()
                .position(|e| e.contains(name))
                .map(|i| i + start);
            if let Some(source) = self.find_source(name)
                && self.source_wins(found, name)
            {
                return (ClassSource::Missing, Some(source));
            }
            if let Some(i) = found {
                return (ClassSource::ClassPath(i as u32), None);
            }
        }
        (ClassSource::Missing, None)
    }

    fn class_present_in(&self, module: ModuleId, name: Symbol) -> bool {
        if let Some(&id) = self.class_ids.read().get(&(module, name)) {
            if self.class_entry(id).defined.get().is_some() {
                return true;
            }
            if !crate::reads::peeking() && !matches!(self.source(id), ClassSource::Missing) {
                return true;
            }
        }
        let (source, pending) = self.locate_name(module, name);
        pending.is_some() || !matches!(source, ClassSource::Missing)
    }

    pub fn record_read_if_needed(&self, class: ClassId) {
        if !self.completion_reads_tracked() {
            return;
        }
        let entry = self.class_entry(class);
        if self.classfile_lint.load(Ordering::Relaxed) != 0 {
            self.note_first_read(class, entry);
        }
        let newer = entry.newer.load(Ordering::Relaxed) & (NEWER_CLASS | READS_NEWER) != 0;
        if newer || entry.noted.load(Ordering::Relaxed) {
            self.record_visible_read(class, entry);
        }
    }

    #[inline]
    pub fn complete(&self, class: ClassId) -> Result<&ClassInfo> {
        let entry = self.class_entry(class);
        if self.classfile_lint.load(Ordering::Relaxed) != 0 {
            self.note_first_read(class, entry);
        }
        if let Some(done) = entry.info_cell().get() {
            if self.completion_reads_tracked() {
                self.record_visible_read(class, entry);
            }
            return match done {
                Ok(info) => Ok(info),
                Err(error) => Err(clone_error(error)),
            };
        }
        self.complete_miss(class, entry)
    }

    #[inline(never)]
    fn note_first_read(&self, class: ClassId, entry: &ClassEntry) {
        if self.current_read_key() < entry.first_read.load(Ordering::Relaxed) {
            self.note_earlier_read(class, entry);
        }
    }

    #[cold]
    #[inline(never)]
    fn note_earlier_read(&self, class: ClassId, entry: &ClassEntry) {
        if let Some(at) = self.noting_key() {
            self.lower_read(class, entry, at);
        }
    }

    fn lower_read(&self, class: ClassId, entry: &ClassEntry, at: u64) {
        if at >= entry.first_read.load(Ordering::Relaxed) {
            return;
        }
        let before = entry.first_read.fetch_min(at, Ordering::SeqCst);
        if before >= SPECULATED_READ && at < SPECULATED_READ {
            self.request_cited_sources(class);
        }
        if at < before {
            let nested = self.nested_reads.read().get(&class).cloned();
            for &read in nested.iter().flat_map(|reads| reads.iter()) {
                self.lower_read(read, self.class_entry(read), at);
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn complete_miss<'a>(&'a self, class: ClassId, entry: &'a ClassEntry) -> Result<&'a ClassInfo> {
        let result = self.complete_entry(class, entry);
        if self.completion_reads_tracked() {
            self.record_visible_read(class, entry);
        }
        result
    }

    #[inline(never)]
    fn record_visible_read(&self, class: ClassId, entry: &ClassEntry) {
        if entry.noted.load(Ordering::Relaxed) || entry.newer.load(Ordering::Relaxed) != 0 {
            crate::reads::log_read(class);
        }
        if self.has_newer.load(Ordering::Acquire) {
            self.record_read(class, entry);
        }
    }

    fn complete_nested(&self, class: ClassId, reads: Vec<ClassId>) {
        let entry = self.class_entry(class);
        entry.noted.store(true, Ordering::Relaxed);
        let reads: Arc<[ClassId]> = reads.into();
        self.nested_reads.write().insert(class, reads.clone());
        let at = entry.first_read.load(Ordering::SeqCst);
        for &read in reads.iter() {
            self.lower_read(read, self.class_entry(read), at);
        }
    }

    pub(crate) fn mark_noted(&self, class: ClassId) {
        self.class_entry(class).noted.store(true, Ordering::Relaxed);
    }

    pub(crate) fn cite_sources(&self, class: ClassId, sources: Vec<ClassId>) {
        self.mark_noted(class);
        self.track_completion_reads();
        self.cited_sources.write().insert(class, sources.into());
        if !self.only_probed(class) {
            self.request_cited_sources(class);
        }
    }

    fn request_cited_sources(&self, class: ClassId) {
        let sources = self.cited_sources.read().get(&class).cloned();
        for &cited in sources.iter().flat_map(|sources| sources.iter()) {
            let _ = self.source(cited);
        }
    }

    #[inline]
    fn completed(&self, class: ClassId) -> Option<&ClassInfo> {
        let entry = self.class_entry(class);
        self.completed_entry(class, entry)
    }

    #[inline]
    fn completed_entry<'a>(
        &'a self,
        class: ClassId,
        entry: &'a ClassEntry,
    ) -> Option<&'a ClassInfo> {
        if self.classfile_lint.load(Ordering::Relaxed) != 0 {
            self.note_first_read(class, entry);
        }
        if let Some(done) = entry.info_cell().get() {
            if self.completion_reads_tracked() {
                self.record_visible_read(class, entry);
            }
            return done.as_ref().ok();
        }
        self.complete_miss_opt(class, entry)
    }

    #[cold]
    #[inline(never)]
    fn complete_miss_opt<'a>(
        &'a self,
        class: ClassId,
        entry: &'a ClassEntry,
    ) -> Option<&'a ClassInfo> {
        self.complete_miss(class, entry).ok()
    }

    #[inline]
    pub fn formals(&self, class: ClassId) -> Arc<[Type]> {
        let entry = self.class_entry(class);
        if let Some(f) = entry.formals.get() {
            if self.completion_reads_tracked() {
                self.replay_outer_reads(class, entry);
            }
            return f.clone();
        }
        let (arc, cacheable) = self.compute_formals(class, 0);
        if cacheable {
            entry.formals.get_or_init(|| arc.clone()).clone()
        } else {
            arc
        }
    }

    #[inline]
    pub fn completion_reads_tracked(&self) -> bool {
        self.reads_tracked.load(Ordering::Acquire)
    }

    #[cold]
    #[inline(never)]
    fn replay_outer_reads(&self, class: ClassId, entry: &ClassEntry) {
        let mut class = class;
        let mut entry = entry;
        for _ in 0..=257 {
            if self.classfile_lint.load(Ordering::Relaxed) != 0 {
                self.note_first_read(class, entry);
            }
            self.record_visible_read(class, entry);
            match entry.replay_outer.load(Ordering::Acquire) {
                1 => return,
                2 => {}
                _ => {
                    let Some(info) = self.completed_entry(class, entry) else {
                        return;
                    };
                    let crate::Nesting::Member { outer } = info.nesting else {
                        return;
                    };
                    if info.flags.contains(Flags::STATIC) || info.is_interface() {
                        return;
                    }
                    class = outer;
                    entry = self.class_entry(class);
                    continue;
                }
            }
            let Some(Ok(info)) = entry.info_cell().get() else {
                return;
            };
            let crate::Nesting::Member { outer } = info.nesting else {
                return;
            };
            class = outer;
            entry = self.class_entry(class);
        }
    }

    fn compute_formals(&self, class: ClassId, depth: u32) -> (Arc<[Type]>, bool) {
        if depth > 256 {
            return (Arc::from([]), false);
        }
        let Ok(info) = self.complete(class) else {
            return (Arc::from([]), false);
        };
        let mut out: Vec<Type> = Vec::new();
        let mut cacheable = true;
        if let crate::Nesting::Member { outer } = info.nesting
            && !info.flags.contains(Flags::STATIC)
            && !info.is_interface()
        {
            match self.complete(outer) {
                Ok(outer_info) if !outer_info.is_interface() => {
                    let (outer_formals, outer_cacheable) = self.compute_formals(outer, depth + 1);
                    cacheable = outer_cacheable;
                    out.extend(outer_formals.iter().cloned());
                }
                Ok(_) => {}
                Err(_) => cacheable = false,
            }
        }
        out.extend(info.type_params.iter().map(|&v| Type::TypeVar(v)));
        (out.into(), cacheable)
    }

    #[inline]
    pub fn declared_type(&self, class: ClassId) -> Type {
        let entry = self.class_entry(class);
        if let Some(t) = entry.declared.get() {
            if self.completion_reads_tracked() {
                self.replay_outer_reads(class, entry);
            }
            return t.clone();
        }
        let (t, cacheable) = self.compute_declared(class, 0);
        if cacheable {
            entry.declared.get_or_init(|| t.clone()).clone()
        } else {
            t
        }
    }

    fn compute_declared(&self, class: ClassId, depth: u32) -> (Type, bool) {
        if depth > 256 {
            return (Type::class(class), false);
        }
        let Ok(info) = self.complete(class) else {
            return (Type::class(class), false);
        };
        let args: Vec<Type> = info.type_params.iter().map(|&v| Type::TypeVar(v)).collect();
        let mut cacheable = true;
        let mut outer = None;
        if let crate::Nesting::Member { outer: outer_class } = info.nesting
            && !info.flags.contains(Flags::STATIC)
            && !info.is_interface()
        {
            match self.complete(outer_class) {
                Ok(outer_info) if !outer_info.is_interface() => {
                    let (ot, outer_cacheable) = self.compute_declared(outer_class, depth + 1);
                    cacheable = outer_cacheable;
                    if ot.is_parameterized() {
                        outer = Some(ot);
                    }
                }
                Ok(_) => {}
                Err(_) => cacheable = false,
            }
        }
        let t = if args.is_empty() && outer.is_none() {
            Type::class(class)
        } else {
            Type::parameterized(class, args, outer)
        };
        (t, cacheable)
    }

    #[cold]
    #[inline(never)]
    fn complete_entry<'a>(
        &'a self,
        class: ClassId,
        entry: &'a ClassEntry,
    ) -> Result<&'a ClassInfo> {
        let cell = entry.info_cell();
        if let Some(done) = cell.get() {
            return done.as_ref().map_err(Clone::clone);
        }
        if SPECULATION.with(|s| s.get() != Speculation::Off)
            && COMPLETING.with(|c| !c.borrow().is_empty())
            && matches!(self.source(class), ClassSource::Source(_))
        {
            SPECULATION.with(|s| s.set(Speculation::Aborted));
            BUSY.with(|b| b.set(b.get() + 1));
            note_transient_failure();
            return Err(Error::new(
                ErrorKind::Busy,
                format!("{} is completed by another speculation", entry.name),
            ));
        }
        let key = (self.id, class);
        if COMPLETING.with(|c| c.borrow().contains(&key)) {
            note_transient_failure();
            return Err(Error::new(
                ErrorKind::Cycle,
                format!("cyclic completion of {}", entry.name),
            ));
        }
        let busy = || {
            BUSY.with(|b| b.set(b.get() + 1));
            note_transient_failure();
            Err(Error::new(
                ErrorKind::Busy,
                format!("{} is completed while supertypes are entered", entry.name),
            ))
        };
        if matches!(self.source(class), ClassSource::Source(c) if c.busy()) {
            return busy();
        }
        COMPLETING.with(|c| c.borrow_mut().push(key));
        let guard = CompletionGuard { key };
        let nests = self.classfile_lint.load(Ordering::Relaxed) != 0
            && !matches!(self.source(class), ClassSource::Source(_));
        let nested = nests.then(crate::reads::Log::start);
        let enclosing = match self.source(class) {
            ClassSource::ClassPath(_) | ClassSource::Platform => {
                self.complete_enclosing(class, entry.name.as_str()).err()
            }
            _ => None,
        };
        let lock = entry.completing.lock();
        let relocated = !std::ptr::eq(cell, entry.info_cell());
        let cell = entry.info_cell();
        if let Some(done) = cell.get() {
            return done.as_ref().map_err(Clone::clone);
        }
        let enclosing = enclosing.filter(|_| !relocated);
        let before = BUSY.with(|b| b.get());
        let result = match enclosing {
            Some(e) => Err(e),
            None => self.do_complete(class, entry),
        };
        let reads = nested.map(crate::reads::Log::finish).unwrap_or_default();
        if BUSY.with(|b| b.get()) != before {
            drop(lock);
            drop(guard);
            return busy();
        }
        if !reads.is_empty() {
            self.complete_nested(class, reads);
        }
        let done = cell.get_or_init(|| result);
        if let Ok(info) = done {
            let follow = matches!(info.nesting, crate::Nesting::Member { .. })
                && !info.flags.contains(Flags::STATIC)
                && !info.is_interface();
            entry
                .replay_outer
                .store(1 + u8::from(follow), Ordering::Release);
        }
        drop(lock);
        drop(guard);
        done.as_ref().map_err(Clone::clone)
    }

    pub fn complete_speculatively(&self, class: ClassId) -> bool {
        SPECULATION.with(|s| s.set(Speculation::On));
        let done = self.complete(class).is_ok();
        let aborted = speculation_aborted();
        SPECULATION.with(|s| s.set(Speculation::Off));
        done && !aborted
    }

    fn do_complete(&self, class: ClassId, entry: &ClassEntry) -> Result<ClassInfo> {
        if self.fail_complete_selected(class) {
            if let Some(info) = self.synthesized_if_missing(class) {
                return Ok(info);
            }
            if let Some(error) = self.fail_complete_error(class) {
                return Err(error);
            }
        }
        let name = entry.name.as_str();
        let not_found = || {
            Error::new(
                ErrorKind::NotFound,
                format!("class file for {name} not found"),
            )
        };
        match self.source(class) {
            ClassSource::Platform => {
                let platform = self.platform.as_ref().ok_or_else(not_found)?;
                let module = self.module_entry(entry.module).name;
                let bytes = platform
                    .class(module.as_str(), name)?
                    .ok_or_else(not_found)?;
                let info = reader::read_class(self, class, &bytes)?;
                if bytes.get(4..6) == Some(&[0xFF, 0xFF][..]) {
                    let major = u16::from_be_bytes([bytes[6], bytes[7]]);
                    let file = platform.class_file_name(module.as_str(), name);
                    self.note_preview_classfile(class, PathBuf::from(file), major);
                }
                Ok(info)
            }
            ClassSource::ClassPath(i) => {
                let entry = &self.class_path[*i as usize];
                let bytes = entry.read(name)?.ok_or_else(not_found)?;
                self.check_class_version(class, entry, name, &bytes)?;
                if bytes.get(4..6) == Some(&[0xFF, 0xFF][..]) {
                    let major = u16::from_be_bytes([bytes[6], bytes[7]]);
                    self.note_preview_classfile(class, entry_class_file(entry, name), major);
                }
                let mode = self.classfile_lint.load(Ordering::Relaxed);
                if mode == 0 {
                    return reader::read_class(self, class, &bytes);
                }
                let (info, notes) = reader::read_class_noting(
                    self,
                    class,
                    &bytes,
                    Some(mode & 3 > 1),
                    mode & 4 != 0,
                )?;
                if let Some(notes) = notes {
                    let no_outer = Flags::STATIC | Flags::INTERFACE | Flags::ENUM | Flags::RECORD;
                    let member_inner = matches!(info.nesting, crate::Nesting::Member { .. })
                        && !info.flags.intersects(no_outer);
                    let file = entry_class_file(entry, name);
                    self.record_classfile_notes(class, file, notes, member_inner);
                }
                Ok(info)
            }
            ClassSource::Bytes(bytes) => reader::read_class(self, class, bytes),
            ClassSource::Source(completer) => completer.complete(self, class),
            ClassSource::Missing => Err(not_found()),
        }
    }

    pub fn class_file_path(&self, class: ClassId) -> Option<PathBuf> {
        let name = self.class_name(class);
        match self.source(class) {
            ClassSource::Platform => Some(joined_class_file(Path::new(""), name.as_str())),
            ClassSource::ClassPath(i) => Some(entry_class_file(
                &self.class_path[*i as usize],
                name.as_str(),
            )),
            _ => None,
        }
    }

    pub fn is_completed(&self, class: ClassId) -> bool {
        self.class_entry(class).info_cell().get().is_some()
    }

    pub fn object_class(&self) -> ClassId {
        *self
            .object
            .get_or_init(|| self.enter_class(ModuleId::UNNAMED, "java/lang/Object"))
    }

    #[inline]
    pub fn field(&self, field: FieldId) -> Option<&FieldInfo> {
        self.completed(field.class)?
            .fields
            .get(field.index as usize)
    }

    #[inline]
    pub fn method(&self, method: MethodId) -> Option<&MethodInfo> {
        self.completed(method.class)?
            .methods
            .get(method.index as usize)
    }

    pub fn type_var_info(&self, var: TypeVarId) -> Option<&TypeVarInfo> {
        if var.index >= SYNTHETIC_TYPE_VAR_BASE {
            return self
                .synthetic_type_vars
                .get(var.index - SYNTHETIC_TYPE_VAR_BASE)?
                .get();
        }
        self.completed(var.class)?.type_vars.get(var.index as usize)
    }

    pub fn reserve_synthetic_type_var(&self, class: ClassId) -> TypeVarId {
        let slot = self.synthetic_type_vars.push(OnceLock::new());
        TypeVarId {
            class,
            index: SYNTHETIC_TYPE_VAR_BASE + slot,
        }
    }

    pub fn define_synthetic_type_var(&self, var: TypeVarId, info: TypeVarInfo) {
        if var.index >= SYNTHETIC_TYPE_VAR_BASE
            && let Some(cell) = self
                .synthetic_type_vars
                .get(var.index - SYNTHETIC_TYPE_VAR_BASE)
        {
            let _ = cell.set(info);
        }
    }
}

impl TypeContext for Model {
    fn class_name(&self, class: ClassId) -> Symbol {
        Model::class_name(self, class)
    }

    fn type_var(&self, var: TypeVarId) -> Option<&TypeVarInfo> {
        self.type_var_info(var)
    }

    fn object_class(&self) -> ClassId {
        Model::object_class(self)
    }

    fn generic_local(&self, ty: &ClassType) -> Option<Option<ClassId>> {
        if !self.class_name(ty.class).as_str().contains('$') {
            return None;
        }
        let info = self.complete(ty.class).ok()?;
        if !info.flags.contains(Flags::GENERIC_LOCAL)
            || ty.args.is_empty() && !info.type_params.is_empty()
        {
            return None;
        }
        let Nesting::Member { outer } = info.nesting else {
            return Some(None);
        };
        let outer_type = match &ty.outer {
            Some(t) => t.clone(),
            None => Type::class(outer),
        };
        if !crate::types::any_params(&outer_type)
            && let Type::Class(outer_type) = &outer_type
        {
            self.generic_local(outer_type)?;
        }
        Some(Some(outer))
    }
}

impl Model {
    pub fn has_generic_local(&self, t: &Type) -> bool {
        match t {
            Type::Class(c) => self.generic_local(c).is_some(),
            Type::Array(e) => self.has_generic_local(e),
            _ => false,
        }
    }
}

#[cold]
#[inline(never)]
fn clone_error(error: &Error) -> Error {
    error.clone()
}

fn entry_class_file(entry: &Entry, name: &str) -> PathBuf {
    match entry {
        Entry::Directory(dir) => joined_class_file(dir.path(), name),
        Entry::Jar(_) => PathBuf::from(format!("{}(/{name}.class)", entry.path().display())),
    }
}

fn directories(entries: &[Entry]) -> impl Iterator<Item = &Arc<Directory>> {
    entries.iter().filter_map(|entry| match entry {
        Entry::Directory(dir) => Some(dir),
        Entry::Jar(_) => None,
    })
}

fn joined_class_file(base: &Path, name: &str) -> PathBuf {
    let mut path = base.to_path_buf();
    if cfg!(windows) {
        path = PathBuf::from(path.to_string_lossy().replace('/', "\\"));
    }
    let mut segments: Vec<&str> = name.split('/').collect();
    let last = segments.pop().unwrap_or_default();
    for segment in segments {
        path.push(segment);
    }
    path.push(format!("{last}.class"));
    path
}
