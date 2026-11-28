use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use merapi_jimage::Platform;
use merapi_span::Symbol;
use parking_lot::RwLock;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::arena::AppendVec;
use crate::classpath::Entry;
use crate::error::{Error, ErrorKind, Result};
use crate::ids::{ClassId, FieldId, MethodId, ModuleId, PackageId, TypeVarId};
use crate::reader;
use crate::symbols::{ClassInfo, FieldInfo, MethodInfo, ModuleInfo};
use crate::types::{TypeContext, TypeVarInfo};

pub trait SourceCompleter: Send + Sync {
    fn complete(&self, model: &Model, class: ClassId) -> Result<ClassInfo>;

    fn simple_name(&self) -> Option<Symbol> {
        None
    }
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
}

#[derive(Default)]
pub struct ModelOptions {
    pub platform: Option<Platform>,
    pub class_path: Vec<PathBuf>,
}

struct ModuleEntry {
    name: Symbol,
    kind: ModuleKind,
    info: OnceLock<Result<Option<ModuleInfo>>>,
    reads: OnceLock<Box<[ModuleId]>>,
}

struct ModuleTable {
    entries: Box<[ModuleEntry]>,
    by_name: FxHashMap<Symbol, ModuleId>,
}

struct PackageEntry {
    name: Symbol,
    module: ModuleId,
    classes: OnceLock<Box<[Symbol]>>,
}

struct ClassEntry {
    name: Symbol,
    module: ModuleId,
    package: PackageId,
    located: OnceLock<ClassSource>,
    located_info: OnceLock<Result<ClassInfo>>,
    defined: OnceLock<ClassSource>,
    defined_info: OnceLock<Result<ClassInfo>>,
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

pub struct Model {
    id: u64,
    platform: Option<Platform>,
    modular: bool,
    class_path: Vec<Entry>,
    bad_class_path: Vec<(PathBuf, Error)>,
    modules: OnceLock<ModuleTable>,
    packages: AppendVec<PackageEntry>,
    package_ids: RwLock<FxHashMap<(ModuleId, Symbol), PackageId>>,
    visible: RwLock<FxHashMap<(ModuleId, Symbol), PackageId>>,
    package_modules: RwLock<FxHashMap<Symbol, Arc<[ModuleId]>>>,
    platform_packages: OnceLock<Box<[Symbol]>>,
    classes: AppendVec<ClassEntry>,
    class_ids: RwLock<FxHashMap<(ModuleId, Symbol), ClassId>>,
    class_refs: RwLock<FxHashMap<(ModuleId, Symbol), ClassId>>,
    object: OnceLock<ClassId>,
    source_dirs: Vec<PathBuf>,
    prefer_source: bool,
    requested_sources: parking_lot::Mutex<Vec<(Symbol, PathBuf)>>,
}

thread_local! {
    static COMPLETING: RefCell<Vec<(u64, ClassId)>> = const { RefCell::new(Vec::new()) };
}

fn split_package(internal: &str) -> &str {
    internal.rfind('/').map_or("", |slash| &internal[..slash])
}

fn read_by_default(name: &str) -> bool {
    !name.starts_with("jdk.incubator.")
}

impl Model {
    pub fn new(options: ModelOptions) -> Result<Model> {
        let mut class_path = Vec::new();
        let mut bad_class_path = Vec::new();
        for path in &options.class_path {
            match Entry::open(path) {
                Ok(Some(entry)) => class_path.push(entry),
                Ok(None) => {}
                Err(e) => bad_class_path.push((path.clone(), e)),
            }
        }
        let modular = options.platform.as_ref().is_some_and(Platform::is_modular);
        Ok(Model {
            id: NEXT_MODEL_ID.fetch_add(1, Ordering::Relaxed),
            platform: options.platform,
            modular,
            class_path,
            bad_class_path,
            modules: OnceLock::new(),
            packages: AppendVec::new(),
            package_ids: RwLock::new(FxHashMap::default()),
            visible: RwLock::new(FxHashMap::default()),
            package_modules: RwLock::new(FxHashMap::default()),
            platform_packages: OnceLock::new(),
            classes: AppendVec::new(),
            class_ids: RwLock::new(FxHashMap::default()),
            class_refs: RwLock::new(FxHashMap::default()),
            object: OnceLock::new(),
            source_dirs: Vec::new(),
            prefer_source: false,
            requested_sources: parking_lot::Mutex::new(Vec::new()),
        })
    }

    pub fn set_source_path(&mut self, source_path: Option<Vec<PathBuf>>, prefer_source: bool) {
        self.source_dirs = match source_path {
            Some(dirs) => dirs.into_iter().filter(|d| d.is_dir()).collect(),
            None => self
                .class_path
                .iter()
                .filter_map(|e| match e {
                    Entry::Directory(d) => Some(d.clone()),
                    Entry::Jar(_) => None,
                })
                .collect(),
        };
        self.prefer_source = prefer_source;
    }

    pub fn requested_sources(&self) -> Vec<(Symbol, PathBuf)> {
        let mut out = self.requested_sources.lock().clone();
        out.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.as_str().cmp(b.0.as_str())));
        out
    }

    fn find_source(&self, internal: &str) -> Option<PathBuf> {
        if self.source_dirs.is_empty() || internal.is_empty() {
            return None;
        }
        let relative = format!("{internal}.java");
        self.source_dirs
            .iter()
            .map(|d| d.join(&relative))
            .find(|p| p.is_file())
    }

    fn source_wins(&self, source: &std::path::Path, class: Option<&Entry>, name: &str) -> bool {
        let Some(entry) = class else {
            return true;
        };
        if self.prefer_source {
            return true;
        }
        let Entry::Directory(root) = entry else {
            return false;
        };
        let modified = |p: &std::path::Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        match (
            modified(source),
            modified(&root.join(format!("{name}.class"))),
        ) {
            (Some(s), Some(c)) => s > c,
            _ => false,
        }
    }

    fn request_source(&self, name: Symbol, path: PathBuf) {
        let mut requested = self.requested_sources.lock();
        if !requested.iter().any(|(n, p)| *n == name && *p == path) {
            requested.push((name, path));
        }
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

    pub fn class_path(&self) -> impl Iterator<Item = &std::path::Path> {
        self.class_path.iter().map(Entry::path)
    }

    fn module_table(&self) -> &ModuleTable {
        self.modules.get_or_init(|| {
            let mut entries = vec![ModuleEntry {
                name: Symbol::intern(""),
                kind: ModuleKind::Unnamed,
                info: OnceLock::new(),
                reads: OnceLock::new(),
            }];
            let mut by_name = FxHashMap::default();
            if self.modular
                && let Some(platform) = &self.platform
            {
                for name in platform.modules().unwrap_or_default() {
                    let name = Symbol::intern(&name);
                    by_name.insert(name, ModuleId(entries.len() as u32));
                    entries.push(ModuleEntry {
                        name,
                        kind: ModuleKind::Platform,
                        info: OnceLock::new(),
                        reads: OnceLock::new(),
                    });
                }
            }
            ModuleTable {
                entries: entries.into_boxed_slice(),
                by_name,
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

    pub fn module_info(&self, module: ModuleId) -> Result<Option<&ModuleInfo>> {
        let entry = self.module_entry(module);
        entry
            .info
            .get_or_init(|| {
                if entry.kind != ModuleKind::Platform {
                    return Ok(None);
                }
                let Some(platform) = &self.platform else {
                    return Ok(None);
                };
                match platform.module_info(entry.name.as_str())? {
                    Some(bytes) => reader::read_module_info(&bytes).map(Some),
                    None => Ok(None),
                }
            })
            .as_ref()
            .map(Option::as_ref)
            .map_err(Clone::clone)
    }

    pub fn reads(&self, module: ModuleId) -> &[ModuleId] {
        let entry = self.module_entry(module);
        entry.reads.get_or_init(|| match entry.kind {
            ModuleKind::Unnamed => self
                .modules()
                .filter(|&m| {
                    let e = self.module_entry(m);
                    e.kind == ModuleKind::Platform && read_by_default(e.name.as_str())
                })
                .collect(),
            ModuleKind::Platform => self.compute_reads(module),
        })
    }

    fn requires(&self, module: ModuleId, transitive_only: bool) -> Vec<ModuleId> {
        let Ok(Some(info)) = self.module_info(module) else {
            return Vec::new();
        };
        info.requires
            .iter()
            .filter(|r| !transitive_only || r.flags.contains(crate::Flags(0x0020)))
            .filter_map(|r| self.module(r.module.as_str()))
            .collect()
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

    fn platform_modules_of(&self, package: Symbol) -> Arc<[ModuleId]> {
        if let Some(found) = self.package_modules.read().get(&package) {
            return found.clone();
        }
        let modules: Arc<[ModuleId]> = match &self.platform {
            Some(platform) if self.modular => platform
                .package_modules(package.as_str())
                .unwrap_or_default()
                .iter()
                .filter_map(|m| self.module(m))
                .collect(),
            _ => Arc::new([]),
        };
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
        let owner = self.visible_owner(from, name).unwrap_or(from);
        let id = self.package_sym(owner, name);
        self.visible.write().insert((from, name), id);
        id
    }

    fn visible_owner(&self, from: ModuleId, package: Symbol) -> Option<ModuleId> {
        let candidates = self.platform_modules_of(package);
        if candidates.contains(&from) {
            return Some(from);
        }
        let reads = self.reads(from);
        let from_name = match self.module_kind(from) {
            ModuleKind::Unnamed => None,
            ModuleKind::Platform => Some(self.module_name(from)),
        };
        candidates.iter().copied().find(|&m| {
            reads.contains(&m)
                && self
                    .module_info(m)
                    .ok()
                    .flatten()
                    .is_some_and(|info| info.exports_to(package, from_name))
        })
    }

    pub fn package_classes(&self, package: PackageId) -> &[Symbol] {
        let entry = self.package_entry(package);
        entry.classes.get_or_init(|| {
            let name = entry.name.as_str();
            let mut out: Vec<String> = Vec::new();
            let module = self.module_entry(entry.module);
            if let Some(platform) = &self.platform {
                match module.kind {
                    ModuleKind::Platform => {
                        out.extend(
                            platform
                                .classes(Some(module.name.as_str()), name)
                                .unwrap_or_default(),
                        );
                    }
                    ModuleKind::Unnamed if !self.modular => {
                        out.extend(platform.classes(None, name).unwrap_or_default());
                    }
                    ModuleKind::Unnamed => {}
                }
            }
            if module.kind == ModuleKind::Unnamed {
                for cp in &self.class_path {
                    out.extend(cp.classes(name));
                }
                for dir in &self.source_dirs {
                    out.extend(crate::classpath::source_classes(dir, name));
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

    pub fn platform_packages(&self) -> &[Symbol] {
        self.platform_packages.get_or_init(|| match &self.platform {
            Some(platform) => platform
                .packages()
                .unwrap_or_default()
                .iter()
                .map(|p| Symbol::intern(p))
                .collect(),
            None => Box::new([]),
        })
    }

    pub fn enter_class(&self, from: ModuleId, internal_name: &str) -> ClassId {
        self.enter_class_sym(from, Symbol::intern(internal_name))
    }

    pub(crate) fn enter_class_sym(&self, from: ModuleId, name: Symbol) -> ClassId {
        if let Some(&id) = self.class_refs.read().get(&(from, name)) {
            return id;
        }
        let package = self.lookup_package_sym(from, Symbol::intern(split_package(name.as_str())));
        let module = self.package_module(package);
        let id = self.canonical_class(module, name, package);
        *self.class_refs.write().entry((from, name)).or_insert(id)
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
        let mut ids = self.class_ids.write();
        let id = *ids
            .entry((module, name))
            .or_insert_with(|| ClassId(self.classes.push(ClassEntry::new(name, module, package))));
        let entry = self.class_entry(id);
        let already = || {
            Error::new(
                ErrorKind::AlreadyDefined,
                format!("class {internal_name} is already defined"),
            )
        };
        if entry.module != module || entry.name != name {
            return Err(already());
        }
        if entry.defined.get().is_some()
            || entry
                .located
                .get()
                .is_some_and(|s| !matches!(s, ClassSource::Missing))
        {
            return Err(already());
        }
        entry.defined.set(source).map_err(|_| already())?;
        drop(ids);
        Ok(id)
    }

    pub fn find_class(&self, from: ModuleId, internal_name: &str) -> Option<ClassId> {
        let id = self.enter_class(from, internal_name);
        self.exists(id).then_some(id)
    }

    pub fn find(&self, internal_name: &str) -> Option<ClassId> {
        self.find_class(ModuleId::UNNAMED, internal_name)
    }

    fn class_entry(&self, class: ClassId) -> &ClassEntry {
        self.classes
            .get(class.0)
            .unwrap_or_else(|| panic!("unknown {class:?}"))
    }

    pub fn class_name(&self, class: ClassId) -> Symbol {
        self.class_entry(class).name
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

    pub fn exists(&self, class: ClassId) -> bool {
        !matches!(self.source(class), ClassSource::Missing)
    }

    fn locate(&self, entry: &ClassEntry) -> ClassSource {
        let name = entry.name.as_str();
        let module = self.module_entry(entry.module);
        if let Some(platform) = &self.platform {
            match module.kind {
                ModuleKind::Platform => {
                    if let Some(image) = platform.image() {
                        if matches!(
                            image.find_resource(module.name.as_str(), &format!("{name}.class")),
                            Ok(Some(_))
                        ) {
                            return ClassSource::Platform;
                        }
                        return ClassSource::Missing;
                    }
                    return match platform.class(module.name.as_str(), name) {
                        Ok(Some(bytes)) => ClassSource::Bytes(Arc::from(&*bytes)),
                        _ => ClassSource::Missing,
                    };
                }
                ModuleKind::Unnamed if !self.modular => {
                    if let Ok(Some(data)) = platform.find_class(name) {
                        return ClassSource::Bytes(Arc::from(&*data.bytes));
                    }
                }
                ModuleKind::Unnamed => {}
            }
        }
        if module.kind == ModuleKind::Unnamed {
            let found = self.class_path.iter().position(|cp| cp.contains(name));
            if let Some(source) = self.find_source(name)
                && self.source_wins(&source, found.map(|i| &self.class_path[i]), name)
            {
                self.request_source(entry.name, source);
                return ClassSource::Missing;
            }
            if let Some(i) = found {
                return ClassSource::ClassPath(i as u32);
            }
        }
        ClassSource::Missing
    }

    pub fn complete(&self, class: ClassId) -> Result<&ClassInfo> {
        let entry = self.class_entry(class);
        let cell = entry.info_cell();
        if let Some(done) = cell.get() {
            return done.as_ref().map_err(Clone::clone);
        }
        let key = (self.id, class);
        let reentrant = COMPLETING.with(|c| c.borrow().contains(&key));
        if reentrant {
            return Err(Error::new(
                ErrorKind::Cycle,
                format!("cyclic completion of {}", entry.name),
            ));
        }
        COMPLETING.with(|c| c.borrow_mut().push(key));
        let guard = CompletionGuard { key };
        let result = cell.get_or_init(|| self.do_complete(class, entry));
        drop(guard);
        result.as_ref().map_err(Clone::clone)
    }

    fn do_complete(&self, class: ClassId, entry: &ClassEntry) -> Result<ClassInfo> {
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
                reader::read_class(self, class, &bytes)
            }
            ClassSource::ClassPath(i) => {
                let bytes = self.class_path[*i as usize]
                    .read(name)?
                    .ok_or_else(not_found)?;
                reader::read_class(self, class, &bytes)
            }
            ClassSource::Bytes(bytes) => reader::read_class(self, class, bytes),
            ClassSource::Source(completer) => completer.complete(self, class),
            ClassSource::Missing => Err(not_found()),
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

    pub fn field(&self, field: FieldId) -> Option<&FieldInfo> {
        self.complete(field.class)
            .ok()?
            .fields
            .get(field.index as usize)
    }

    pub fn method(&self, method: MethodId) -> Option<&MethodInfo> {
        self.complete(method.class)
            .ok()?
            .methods
            .get(method.index as usize)
    }

    pub fn type_var_info(&self, var: TypeVarId) -> Option<&TypeVarInfo> {
        self.complete(var.class)
            .ok()?
            .type_vars
            .get(var.index as usize)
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
}
