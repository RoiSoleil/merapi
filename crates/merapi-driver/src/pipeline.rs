use std::path::{Path, PathBuf};

use rustc_hash::{FxHashMap, FxHashSet};

use merapi_check::{CheckOptions, ParsedFile, Types};
use merapi_codegen::CodegenOptions;
use merapi_diag::{Diagnostic, Emitter, messages};
use merapi_jimage::Platform;
use merapi_model::{Model, ModelOptions};
use merapi_span::{FileId, SourceMap};
use merapi_syntax::ParseOptions;
use merapi_syntax::stack;
use rayon::prelude::*;

use crate::options::{CompileState, Options};
use crate::{ExitCode, JAVA_FEATURE, Output};

fn is_jdk(home: &Path) -> bool {
    home.join("lib").join("modules").is_file() || home.join("lib").join("ct.sym").is_file()
}

thread_local! {
    pub(crate) static JAVA_HOME_OVERRIDE: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
    pub(crate) static JAVAX_TOOLS_TASK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn find_java_home() -> Option<PathBuf> {
    if let Some(home) = JAVA_HOME_OVERRIDE.with(|h| h.borrow().clone()) {
        return is_jdk(&home).then_some(home);
    }
    if let Some(home) = crate::env::var_os("JAVA_HOME") {
        let home = PathBuf::from(home);
        if is_jdk(&home) {
            return Some(home);
        }
    }
    let path = crate::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        for tool in ["javac", "java"] {
            let candidate = dir.join(tool);
            if !candidate.is_file() {
                continue;
            }
            let Ok(real) = std::fs::canonicalize(&candidate) else {
                continue;
            };
            if let Some(home) = real.parent().and_then(Path::parent)
                && is_jdk(home)
            {
                return Some(home.to_path_buf());
            }
        }
    }
    None
}

pub(crate) fn valid_system(home: &Path) -> bool {
    let current = find_java_home().and_then(|h| std::fs::canonicalize(h).ok());
    if current.is_some() && std::fs::canonicalize(home).ok() == current {
        return true;
    }
    home.join("lib").join("jrt-fs.jar").is_file() && home.join("lib").join("modules").is_file()
}

#[derive(Clone)]
enum JavaRoot {
    Relative,
    Root,
    Rooted,
    Drive(char),
    DriveRoot(char),
    Unc(String, String),
    UncPrefix,
}

struct JavaParsed {
    root: JavaRoot,
    segments: Vec<String>,
}

fn java_segments(text: &str, windows: bool) -> Vec<String> {
    text.split(|c| c == '/' || (windows && c == '\\'))
        .filter(|segment| !segment.is_empty())
        .map(str::to_string)
        .collect()
}

fn parse_java_path(text: &str, windows: bool) -> JavaParsed {
    if !windows {
        let root = if text.starts_with('/') {
            JavaRoot::Root
        } else {
            JavaRoot::Relative
        };
        return JavaParsed {
            root,
            segments: java_segments(text, false),
        };
    }
    let stripped = match text.strip_prefix("\\\\?\\UNC\\") {
        Some(rest) => format!("\\\\{rest}"),
        None => match text.strip_prefix("\\\\?\\") {
            Some(rest) => rest.to_string(),
            None => text.to_string(),
        },
    };
    let bytes = stripped.as_bytes();
    let is_separator = |byte: u8| byte == b'/' || byte == b'\\';
    if bytes.len() >= 2 && is_separator(bytes[0]) && is_separator(bytes[1]) {
        let mut segments = java_segments(&stripped, true).into_iter();
        return match (segments.next(), segments.next()) {
            (Some(host), Some(share)) => JavaParsed {
                root: JavaRoot::Unc(host, share),
                segments: segments.collect(),
            },
            (Some(host), None) => JavaParsed {
                root: JavaRoot::Unc(host, String::new()),
                segments: Vec::new(),
            },
            _ => JavaParsed {
                root: JavaRoot::UncPrefix,
                segments: Vec::new(),
            },
        };
    }
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        let drive = bytes[0] as char;
        let root = if bytes.len() >= 3 && is_separator(bytes[2]) {
            JavaRoot::DriveRoot(drive)
        } else {
            JavaRoot::Drive(drive)
        };
        return JavaParsed {
            root,
            segments: java_segments(&stripped[2..], true),
        };
    }
    if !bytes.is_empty() && is_separator(bytes[0]) {
        return JavaParsed {
            root: JavaRoot::Rooted,
            segments: java_segments(&stripped, true),
        };
    }
    JavaParsed {
        root: JavaRoot::Relative,
        segments: java_segments(&stripped, true),
    }
}

fn render_java_path(root: &JavaRoot, segments: &[String], windows: bool) -> String {
    let separator = if windows { '\\' } else { '/' };
    let mut out = match root {
        JavaRoot::Relative => String::new(),
        JavaRoot::Root | JavaRoot::Rooted => separator.to_string(),
        JavaRoot::Drive(drive) => format!("{drive}:"),
        JavaRoot::DriveRoot(drive) => format!("{drive}:{separator}"),
        JavaRoot::Unc(host, share) => {
            if share.is_empty() {
                format!("{separator}{separator}{host}")
            } else {
                format!("{separator}{separator}{host}{separator}{share}")
            }
        }
        JavaRoot::UncPrefix => format!("{separator}{separator}"),
    };
    if !segments.is_empty() {
        if !out.is_empty() && !out.ends_with(separator) && !matches!(root, JavaRoot::Drive(_)) {
            out.push(separator);
        }
        out.push_str(&segments.join(&separator.to_string()));
    }
    out
}

fn java_file_string(text: &str, windows: bool) -> String {
    let parsed = parse_java_path(text, windows);
    render_java_path(&parsed.root, &parsed.segments, windows)
}

pub(crate) fn java_file_path(path: &Path) -> String {
    java_file_string(&path.to_string_lossy(), cfg!(windows))
}

fn java_absolute_string(text: &str, windows: bool, cwd: Option<&str>) -> String {
    let parsed = parse_java_path(text, windows);
    match &parsed.root {
        JavaRoot::Root | JavaRoot::DriveRoot(_) | JavaRoot::Unc(_, _) | JavaRoot::UncPrefix => {
            render_java_path(&parsed.root, &parsed.segments, windows)
        }
        JavaRoot::Rooted => {
            let Some(cwd) = cwd else {
                return render_java_path(&parsed.root, &parsed.segments, windows);
            };
            let cwd_parsed = parse_java_path(cwd, windows);
            match &cwd_parsed.root {
                JavaRoot::DriveRoot(drive) | JavaRoot::Drive(drive) => {
                    render_java_path(&JavaRoot::DriveRoot(*drive), &parsed.segments, windows)
                }
                JavaRoot::Unc(_, _) => {
                    render_java_path(&cwd_parsed.root, &parsed.segments, windows)
                }
                _ => render_java_path(&parsed.root, &parsed.segments, windows),
            }
        }
        JavaRoot::Relative | JavaRoot::Drive(_) => {
            let Some(cwd) = cwd else {
                return render_java_path(&parsed.root, &parsed.segments, windows);
            };
            let cwd_parsed = parse_java_path(cwd, windows);
            if let JavaRoot::Drive(drive) = &parsed.root
                && !matches!(&cwd_parsed.root, JavaRoot::DriveRoot(word) | JavaRoot::Drive(word) if word.eq_ignore_ascii_case(drive))
            {
                return render_java_path(&JavaRoot::DriveRoot(*drive), &parsed.segments, windows);
            }
            let mut segments = cwd_parsed.segments.clone();
            segments.extend(parsed.segments.iter().cloned());
            let root = if matches!(parsed.root, JavaRoot::Drive(_)) {
                match &cwd_parsed.root {
                    JavaRoot::DriveRoot(drive) | JavaRoot::Drive(drive) => {
                        JavaRoot::DriveRoot(*drive)
                    }
                    other => other.clone(),
                }
            } else {
                cwd_parsed.root.clone()
            };
            render_java_path(&root, &segments, windows)
        }
    }
}

pub(crate) fn java_absolute_path(path: &Path) -> String {
    let cwd = std::env::current_dir()
        .ok()
        .map(|dir| dir.to_string_lossy().into_owned());
    java_absolute_string(&path.to_string_lossy(), cfg!(windows), cwd.as_deref())
}

pub(crate) fn release_value(home: &Path, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(home.join("release")).ok()?;
    let prefix = format!("{key}=");
    let value = text.lines().find_map(|l| l.strip_prefix(prefix.as_str()))?;
    Some(value.trim().trim_matches('"').to_string())
}

pub(crate) fn host_javac() -> u32 {
    find_java_home()
        .as_deref()
        .and_then(jdk_feature)
        .unwrap_or(JAVA_FEATURE)
        .min(JAVA_FEATURE)
}

pub(crate) fn jdk_feature(home: &Path) -> Option<u32> {
    let text = std::fs::read_to_string(home.join("release")).ok()?;
    let version = text
        .lines()
        .find_map(|l| l.strip_prefix("JAVA_VERSION="))?
        .trim()
        .trim_matches('"');
    let mut parts = version.split(['.', '_', '-', '+']);
    let first: u32 = parts.next()?.parse().ok()?;
    if first == 1 {
        parts.next()?.parse().ok()
    } else {
        Some(first)
    }
}

type LoadedModuleInfo = (PathBuf, FileId, ParsedFile, Vec<Diagnostic>);

fn load_source(
    sources: &SourceMap,
    charset: crate::encoding::Charset,
    encoding_name: &str,
    replace_malformed: bool,
    path: &Path,
) -> Result<(FileId, Option<Diagnostic>), Box<Diagnostic>> {
    let shown = merapi_diag::display_path(path);
    let bytes = merapi_model::read_source(&absolute(path)).map_err(|e| {
        Box::new(
            Diagnostic::error(messages::ERROR_READING_FILE)
                .arg(shown.clone())
                .arg(e.to_string()),
        )
    })?;
    if replace_malformed {
        let text = charset.decode_ecj(&bytes);
        return Ok((sources.add(path.to_path_buf(), text), None));
    }
    Ok(match charset.decode_source(&bytes) {
        Ok(text) => (sources.add(path.to_path_buf(), text), None),
        Err(unmappable) => {
            let valid = charset
                .decode(&bytes[..unmappable.offset])
                .unwrap_or_default();
            let offset = merapi_span::TextSize::of(valid.as_str());
            let file = sources.add(path.to_path_buf(), charset.decode_lossy(&bytes));
            let span = merapi_span::Span::new(file, merapi_span::TextRange::empty(offset));
            let diagnostic = Diagnostic::error(messages::UNMAPPABLE_CHARACTER)
                .arg(format!("{:X}", unmappable.byte))
                .arg(encoding_name)
                .arg(shown)
                .at(span);
            (file, Some(diagnostic))
        }
    })
}

fn ecj_restricted_type_name(d: &Diagnostic) -> bool {
    let rewritten = d.key.code == merapi_syntax::messages::RESTRICTED_TYPE_NOT_ALLOWED.code
        && d.args
            .first()
            .is_some_and(|n| merapi_check::ecj_spans::restricted_feature(n).is_some());
    rewritten
        || d.key.code == merapi_check::ecj_messages::VAR_IS_RESERVED.code
        || d.key.code == merapi_check::ecj_messages::VAR_IS_RESERVED_IN_FUTURE.code
}

fn ecj_restricted_type_names(diagnostics: &mut [Diagnostic], compliance: u32, source: u32) {
    for d in diagnostics {
        if (d.key.code == merapi_syntax::messages::RESTRICTED_TYPE_NOT_ALLOWED.code
            || d.key.code == merapi_check::messages::RESTRICTED_TYPE_NOT_ALLOWED_LATER.code)
            && d.args.first().is_some_and(|n| n == "var")
        {
            if source >= 10 {
                d.key = merapi_check::ecj_messages::VAR_IS_RESERVED;
                d.severity = merapi_diag::Severity::Error;
            } else {
                d.key = merapi_check::ecj_messages::VAR_IS_RESERVED_IN_FUTURE;
                d.severity = merapi_diag::Severity::Warning;
            }
            if let Some(label) = d.primary.as_mut()
                && label.span.range.is_empty()
            {
                let start = label.span.range.start();
                label.span.range = merapi_span::TextRange::at(start, 3.into());
            }
            d.args.clear();
            continue;
        }
        if d.key.code != merapi_syntax::messages::RESTRICTED_TYPE_NOT_ALLOWED.code
            && d.key.code != merapi_syntax::messages::RESTRICTED_TYPE_NOT_ALLOWED_HERE.code
        {
            continue;
        }
        let Some(feature) = d
            .args
            .first()
            .and_then(|n| merapi_check::ecj_spans::restricted_feature(n))
        else {
            continue;
        };
        d.key = merapi_syntax::messages::RESTRICTED_TYPE_NOT_ALLOWED;
        if compliance >= feature {
            d.severity = merapi_diag::Severity::Error;
            d.args.truncate(1);
            d.args.push(feature.to_string());
        } else {
            d.severity = merapi_diag::Severity::Warning;
            d.args.truncate(1);
            d.args.push(compliance.to_string());
        }
    }
}

const LARGEST_BLOCK: usize = 64;

#[derive(Default)]
struct Deepest(std::sync::Mutex<std::collections::BTreeSet<(usize, FileId)>>);

impl Deepest {
    fn note(&self, file: FileId, parse: &merapi_syntax::Parse) {
        let load = if parse.is_too_deep() {
            usize::MAX
        } else {
            parse.load()
        };
        if load > stack::SHALLOW {
            let mut deep = self.0.lock().unwrap_or_else(|e| e.into_inner());
            deep.insert((load, file));
        }
    }

    fn get(&self) -> Option<(usize, FileId)> {
        let deep = self.0.lock().unwrap_or_else(|e| e.into_inner());
        deep.last().copied()
    }

    fn files(&self) -> Vec<FileId> {
        let deep = self.0.lock().unwrap_or_else(|e| e.into_inner());
        deep.iter().map(|&(_, file)| file).collect()
    }
}

fn parse_file(
    sources: &SourceMap,
    file: FileId,
    lang: merapi_check::features::Lang,
    deepest: &Deepest,
    no_line_doc_comments: bool,
) -> (FileId, ParsedFile, Vec<Diagnostic>) {
    let source = sources.get(file);
    let source_level = lang.source;
    let options = ParseOptions {
        reject_module_decl: lang.ecj && source_level < 9,
        no_yield_statements: source_level < 14,
        no_var_type: source_level < 10,
        no_records: lang.ecj && source_level < 16,
        string_templates: lang.string_templates(),
        no_value_classes: lang.javac < 28,
        value_restricted: lang.value_classes(),
        source_level: if lang.ecj { 0 } else { source_level },
        ecj: lang.ecj,
        restricted_array_bracket: lang.javac <= 27 && !lang.ecj,
        javac: if lang.ecj { 0 } else { lang.javac },
        no_line_doc_comments,
        ..ParseOptions::for_path(source.path())
    };
    let parse = merapi_syntax::parse_with(source.text(), options);
    deepest.note(file, &parse);
    let mut diagnostics = parse.diagnostics(file);
    if lang.string_templates() && !lang.preview {
        diagnostics.retain(|d| {
            d.key.code != merapi_syntax::messages::PROCESSOR_MISSING_FROM_STRING_TEMPLATE.code
        });
    }
    if source_level < 21 {
        for d in &mut diagnostics {
            if d.key.code == merapi_syntax::messages::EXTRANEOUS_SEMICOLON.code {
                d.severity = merapi_diag::Severity::Warning;
                if !lang.ecj {
                    d.key = merapi_syntax::messages::WARN_EXTRANEOUS_SEMICOLON;
                }
            }
        }
    }
    let implicit_class = parse.implicit_class_start();
    let (mut green, _, _) = parse.into_parts();
    let root = merapi_syntax::SyntaxNode::new_root(green.clone());
    let features = merapi_check::features::source_diagnostics(file, &root, lang, implicit_class);
    if !features.is_empty() {
        diagnostics = merge_by_position(diagnostics, features);
    }
    if lang.ecj {
        let mut reparse = |repairs: &[merapi_syntax::Repair]| {
            let parse = merapi_syntax::parse_repaired(source.text(), options, repairs);
            deepest.note(file, &parse);
            let mut diagnostics = parse.diagnostics(file);
            let implicit_class = parse.implicit_class_start();
            let (repaired, _, _) = parse.into_parts();
            let root = merapi_syntax::SyntaxNode::new_root(repaired.clone());
            let features =
                merapi_check::features::source_diagnostics(file, &root, lang, implicit_class);
            if !features.is_empty() {
                diagnostics = merge_by_position(diagnostics, features);
            }
            green = repaired;
            (root, diagnostics)
        };
        let options = crate::ecj::syntax::Options {
            source: source_level,
            preview: lang.preview,
            module: options.module_info && source_level >= 9,
        };
        diagnostics =
            crate::ecj::syntax::rediagnose(file, source.text(), options, diagnostics, &mut reparse);
    }
    if implicit_class.is_some() && !lang.ecj && !diagnostics.is_empty() {
        diagnostics.extend(merapi_check::features::package_of_implicit_class(
            file, &root, lang.javac,
        ));
    }
    (
        file,
        ParsedFile {
            file,
            path: source.path().to_path_buf(),
            green,
            module: merapi_model::ModuleId::UNNAMED,
        },
        diagnostics,
    )
}

fn module_path_classpath_entries(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for path in paths {
        if path.is_dir() && merapi_model::exact_file(path, "module-info.class").is_none() {
            let Ok(children) = std::fs::read_dir(path) else {
                continue;
            };
            let mut children: Vec<PathBuf> = children.flatten().map(|e| e.path()).collect();
            children.sort();
            out.extend(children.into_iter().filter(|child| {
                let is_jar = child.extension().is_some_and(|e| e == "jar");
                (is_jar && child.is_file())
                    || merapi_model::exact_file(child, "module-info.class").is_some()
            }));
            continue;
        }
        out.push(path.clone());
    }
    out
}

static IDLE_POOLS: std::sync::Mutex<Vec<rayon::ThreadPool>> = std::sync::Mutex::new(Vec::new());
static ACTIVE_POOLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

struct ActivePool;

impl Drop for ActivePool {
    fn drop(&mut self) {
        ACTIVE_POOLS.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

fn own_pool_threads(jobs: Option<usize>, cores: usize, active: usize) -> usize {
    jobs.unwrap_or(cores / active.max(1)).max(1)
}

pub fn in_own_pool<R: Send>(work: impl FnOnce() -> R + Send) -> R {
    in_own_pool_with(None, work)
}

pub fn in_own_pool_with<R: Send>(jobs: Option<usize>, work: impl FnOnce() -> R + Send) -> R {
    let active = ACTIVE_POOLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    let _active = ActivePool;
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let threads = own_pool_threads(jobs, cores, active);
    let idle = IDLE_POOLS.lock().ok().and_then(|mut idle| {
        let index = idle
            .iter()
            .rposition(|pool| pool.current_num_threads() == threads)?;
        Some(idle.remove(index))
    });
    let pool = idle.or_else(|| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .stack_size(crate::WORKER_STACK_SIZE)
            .build()
            .ok()
    });
    let Some(pool) = pool else {
        return work();
    };
    let result = pool.install(work);
    pool.broadcast(|_| merapi_check::clear_thread_caches());
    if let Ok(mut idle) = IDLE_POOLS.lock() {
        let limit = 2 * cores.max(threads);
        let mut kept: usize = idle
            .iter()
            .map(rayon::ThreadPool::current_num_threads)
            .sum();
        while kept + threads > limit && !idle.is_empty() {
            kept -= idle.remove(0).current_num_threads();
        }
        idle.push(pool);
    }
    result
}

pub(crate) fn build_pool(options: &Options) {
    if rayon::current_thread_index().is_some() {
        return;
    }
    let mut pool = rayon::ThreadPoolBuilder::new().stack_size(crate::WORKER_STACK_SIZE);
    if let Some(jobs) = options.jobs {
        pool = pool.num_threads(jobs);
    }
    let _ = pool.build_global();
}

fn largest_first<I: Sync, T: Send + Sync>(
    items: &[I],
    size: impl Fn(&I) -> usize,
    work: impl Fn(&I) -> T + Sync,
) -> Vec<T> {
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(size(&items[i])));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let slots: Vec<std::sync::OnceLock<T>> = (0..items.len())
        .map(|_| std::sync::OnceLock::new())
        .collect();
    rayon::scope(|scope| {
        for _ in 0..rayon::current_num_threads().min(items.len()) {
            scope.spawn(|_| {
                loop {
                    let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(&i) = order.get(k) else {
                        break;
                    };
                    let _ = slots[i].set(work(&items[i]));
                }
            });
        }
    });
    slots
        .into_iter()
        .map(|slot| slot.into_inner().expect("every item is processed"))
        .collect()
}

fn path_warnings(options: &Options) -> Vec<Diagnostic> {
    use crate::options::SearchPathKind;
    let mut out = Vec::new();
    let mut lists: Vec<(SearchPathKind, Vec<PathBuf>)> = options
        .search_paths
        .iter()
        .map(|(kind, value)| (*kind, std::env::split_paths(value).collect()))
        .collect();
    if !lists.iter().any(|(kind, _)| *kind == SearchPathKind::Class)
        && let Some(cp) = crate::env::var_os("CLASSPATH")
    {
        lists.push((SearchPathKind::Class, std::env::split_paths(&cp).collect()));
    }
    for (kind, list) in &lists {
        let mut search = SearchPath {
            kind: *kind,
            seen: Vec::new(),
            canonical: Vec::new(),
        };
        for path in list {
            if !path.as_os_str().is_empty() {
                search.add_file(path, &mut out);
            }
        }
    }
    out
}

struct SearchPath {
    kind: crate::options::SearchPathKind,
    seen: Vec<PathBuf>,
    canonical: Vec<PathBuf>,
}

fn invalid_path(path: &Path) -> bool {
    let text = path.to_string_lossy();
    if text.contains('\0') {
        return true;
    }
    if !cfg!(windows) {
        return false;
    }
    let bytes = text.as_bytes();
    let drive_colon = |index: usize| {
        bytes[index] == b':'
            && ((index == 1 && bytes[0].is_ascii_alphabetic())
                || (index == 5 && text.starts_with("\\\\?\\") && bytes[4].is_ascii_alphabetic()))
    };
    text.char_indices().any(|(index, c)| {
        c < '\u{20}'
            || matches!(c, '<' | '>' | '"' | '|' | '?' | '*')
            || (c == ':' && !drive_colon(index))
    })
}

impl SearchPath {
    fn add_file(&mut self, path: &Path, out: &mut Vec<Diagnostic>) {
        use crate::options::SearchPathKind;
        use merapi_check::lint_messages as lm;
        if self.seen.iter().any(|p| p == path) {
            return;
        }
        let shown = merapi_diag::display_path(path);
        let warning = |key| Diagnostic::warning(key).lint("path").arg(shown.clone());
        if invalid_path(path) {
            out.push(
                Diagnostic::warning(lm::INVALID_PATH)
                    .lint("path")
                    .arg(path.to_string_lossy().into_owned()),
            );
            return;
        }
        if !path.exists() {
            out.push(warning(lm::PATH_ELEMENT_NOT_FOUND));
            self.seen.push(path.to_path_buf());
            return;
        }
        let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if self.canonical.contains(&canonical) {
            return;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let checked = !matches!(
            self.kind,
            SearchPathKind::Module | SearchPathKind::UpgradeModule
        );
        if checked && path.is_file() && !name.ends_with(".jmod") && name != "modules" {
            let lower = name.to_ascii_lowercase();
            if !lower.ends_with(".jar") && !lower.ends_with(".zip") {
                let mut magic = [0u8; 4];
                let zip = std::fs::File::open(path)
                    .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut magic))
                    .is_ok()
                    && (magic == *b"PK\x03\x04" || magic == *b"PK\x05\x06");
                if !zip {
                    out.push(warning(lm::INVALID_ARCHIVE_FILE));
                    return;
                }
                out.push(warning(lm::UNEXPECTED_ARCHIVE_FILE));
            }
        }
        self.seen.push(path.to_path_buf());
        self.canonical.push(canonical);
        if self.kind == SearchPathKind::Class && path.is_file() && name != "modules" {
            for entry in jar_class_path(path) {
                self.add_file(&entry, out);
            }
        }
    }
}

fn jar_class_path(jar: &Path) -> Vec<PathBuf> {
    let Ok(zip) = merapi_jimage::Zip::open(jar) else {
        return Vec::new();
    };
    let manifest = zip.find_name_ci(b"META-INF/MANIFEST.MF");
    let Some(text) = manifest.and_then(|o| zip.read(o).ok()) else {
        return Vec::new();
    };
    let jar = std::path::absolute(jar).unwrap_or_else(|_| jar.to_path_buf());
    let base = jar.parent().unwrap_or(Path::new("/"));
    crate::processing::manifest_class_path_entries(&String::from_utf8_lossy(&text))
        .into_iter()
        .map(|entry| normalize(&base.join(entry)))
        .collect()
}

fn expand_manifest_class_path(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = FxHashSet::default();
    for path in paths {
        add_manifest_path(&path, &mut out, &mut seen);
    }
    out
}

fn add_manifest_path(path: &Path, out: &mut Vec<PathBuf>, seen: &mut FxHashSet<PathBuf>) {
    let key = canonical(path);
    if !seen.insert(key) {
        return;
    }
    if !path.exists() {
        out.push(path.to_path_buf());
        return;
    }
    let entries = if path.is_file() {
        jar_class_path(path)
    } else {
        Vec::new()
    };
    out.push(path.to_path_buf());
    for entry in entries {
        add_manifest_path(&entry, out, seen);
    }
}

fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                if !out.pop() {
                    out.push(c);
                }
            }
            other => out.push(other),
        }
    }
    out
}

fn newer_classfiles(model: &Model, options: &Options) -> Vec<(u64, Diagnostic)> {
    let newer = model.take_newer_classfiles();
    if options.ecj.is_some() {
        return Vec::new();
    }
    newer
        .into_iter()
        .map(|(key, path, major)| {
            let d = Diagnostic::warning(messages::BIG_MAJOR_VERSION)
                .arg(merapi_diag::display_path(&path))
                .arg(major.to_string())
                .arg((major - 1).to_string());
            (key, d)
        })
        .collect()
}

fn first_class_errors(
    model: &Model,
    units: &[merapi_check::ir::ClassUnit],
    errors: Vec<Vec<Diagnostic>>,
) -> Vec<Diagnostic> {
    let mut first = None;
    let mut out: Vec<Diagnostic> = Vec::new();
    for (unit, diags) in units.iter().zip(errors) {
        if !diags.is_empty() {
            let class = merapi_check::outermost_class(model, unit.class);
            if *first.get_or_insert(class) == class {
                out.extend(diags);
            }
        }
    }
    if out.iter().any(|d| !d.lower) {
        out.retain(|d| !d.lower);
    }
    out
}

fn drain_newer(model: &Model, options: &Options) -> Vec<Diagnostic> {
    newer_classfiles(model, options)
        .into_iter()
        .map(|(_, d)| d)
        .collect()
}

fn preview_classfiles(
    model: &Model,
    options: &Options,
    reporter: &crate::report::Reporter<'_, '_, '_>,
) -> Vec<Diagnostic> {
    let found = model.take_preview_classfiles();
    if options.ecj.is_some() {
        return Vec::new();
    }
    let enabled = options.flags.iter().any(|f| f == "--enable-preview");
    let lint = reporter
        .lint
        .is_enabled(merapi_check::lint::category_bit("preview"));
    found
        .into_iter()
        .filter(|_| !enabled || lint)
        .map(|(path, major)| {
            let shown = merapi_diag::display_path(&path);
            let release = major.saturating_sub(44).to_string();
            let key = if enabled {
                messages::PREVIEW_FEATURE_USE_CLASSFILE
            } else {
                messages::PREVIEW_DISABLED_CLASSFILE
            };
            let d = if enabled {
                Diagnostic::warning(key).lint("preview")
            } else {
                Diagnostic::error(key)
            };
            d.arg(shown).arg(release)
        })
        .collect()
}

fn invalid_utf8_warnings(model: &Model) -> Vec<Diagnostic> {
    model
        .take_utf8_warnings()
        .into_iter()
        .map(|(path, at)| {
            Diagnostic::warning(messages::INVALID_UTF8_IN_CLASSFILE)
                .arg(merapi_diag::display_path(&path))
                .arg(at.to_string())
        })
        .collect()
}

fn enter_diag_key(sources_db: &merapi_check::Sources, d: &Diagnostic) -> u64 {
    let (file_id, pos) = match &d.primary {
        Some(label) => (label.span.file, label.span.range.start()),
        None => match d.file {
            Some(file) => (file, merapi_span::TextSize::from(0)),
            None => return u64::MAX,
        },
    };
    let Some(file_index) = sources_db.files.iter().position(|f| f.file == file_id) else {
        return u64::MAX;
    };
    let classes = &sources_db.files[file_index].classes;
    let mut best: Option<(usize, merapi_span::TextSize)> = None;
    for &i in classes {
        if let Some(node) = sources_db.class_node(i) {
            let range = node.text_range();
            if pos >= range.start()
                && pos < range.end()
                && best.is_none_or(|(_, s)| range.start() >= s)
            {
                best = Some((i, range.start()));
            }
        }
    }
    match best {
        Some((i, _)) => ((i as u64) << 4) | 4,
        None => match classes.first() {
            Some(&i) => ((i as u64) << 4) | 1,
            None => u64::MAX,
        },
    }
}

fn merge_enter_newer(
    sources_db: &merapi_check::Sources,
    header_diags: &[Diagnostic],
    newer: Vec<(u64, Diagnostic)>,
) -> Vec<Diagnostic> {
    let keys: Vec<u64> = header_diags
        .iter()
        .map(|d| enter_diag_key(sources_db, d))
        .collect();
    let mut out = Vec::with_capacity(header_diags.len() + newer.len());
    let mut newer = newer.into_iter().peekable();
    for (d, k) in header_diags.iter().zip(keys) {
        while newer.peek().is_some_and(|(wk, _)| *wk <= k) {
            if let Some((_, w)) = newer.next() {
                out.push(w);
            }
        }
        out.push(d.clone());
    }
    out.extend(newer.map(|(_, d)| d));
    out
}

fn classfile_warnings(
    model: &Model,
    sources: &SourceMap,
    options: merapi_model::ClassfileLintOptions,
    state: &mut merapi_model::ClassfileWalkState,
) -> Vec<(u64, Diagnostic)> {
    let javac = options.javac;
    use merapi_check::lint_messages as lm;
    use merapi_model::ClassfileFinding;
    let simple = |internal: &str| {
        let name = internal.rsplit('/').next().unwrap_or(internal);
        name.rsplit('$').next().unwrap_or(name).to_string()
    };
    let qualified = |internal: &str| internal.replace(['/', '$'], ".");
    let files: std::cell::RefCell<FxHashMap<PathBuf, FileId>> = Default::default();
    let file = |path: &PathBuf| {
        *files
            .borrow_mut()
            .entry(path.clone())
            .or_insert_with(|| sources.add(path.clone(), ""))
    };
    let tagged = |d: Diagnostic, tag: bool| if tag { d.lint("classfile") } else { d };
    model
        .classfile_findings(options, state)
        .into_iter()
        .map(|(key, finding)| {
            let d = match finding {
                ClassfileFinding::FutureAttr {
                    file: path,
                    name,
                    major,
                    class_major,
                    class_minor,
                } => Diagnostic::warning(lm::FUTURE_ATTR)
                    .lint("classfile")
                    .arg(name)
                    .arg(major.to_string())
                    .arg("0")
                    .arg(class_major.to_string())
                    .arg(class_minor.to_string())
                    .in_file(file(&path)),
                ClassfileFinding::AnnotationMethodNotFound {
                    file: path,
                    annotation,
                    element,
                    missing,
                } => {
                    let d = match missing {
                        Some(m) => Diagnostic::warning(lm::ANNOTATION_METHOD_NOT_FOUND_REASON)
                            .arg(simple(&annotation))
                            .arg(element)
                            .arg(format!("class file for {m} not found")),
                        None => Diagnostic::warning(lm::ANNOTATION_METHOD_NOT_FOUND)
                            .arg(simple(&annotation))
                            .arg(element)
                            .arg(""),
                    }
                    .arg(qualified(&annotation));
                    tagged(d, javac >= 25).in_file(file(&path))
                }
                ClassfileFinding::UnknownEnumConstant {
                    file: path,
                    current,
                    enum_type,
                    name,
                    missing,
                } => {
                    let d = match missing {
                        Some(m) => Diagnostic::warning(lm::UNKNOWN_ENUM_CONSTANT_REASON)
                            .arg(simple(&enum_type))
                            .arg(name)
                            .arg(format!("class file for {m} not found")),
                        None => Diagnostic::warning(lm::UNKNOWN_ENUM_CONSTANT)
                            .arg(simple(&enum_type))
                            .arg(name)
                            .arg(""),
                    }
                    .arg(qualified(&enum_type))
                    .arg(current.to_string_lossy().into_owned());
                    if javac >= 27 {
                        d.lint("classfile").in_file(file(&path))
                    } else {
                        d
                    }
                }
                ClassfileFinding::InconsistentInnerClasses {
                    file: path,
                    member,
                    display,
                } => Diagnostic::warning(lm::INCONSISTENT_INNER_CLASSES)
                    .lint("classfile")
                    .arg(display)
                    .arg(path.to_string_lossy().into_owned())
                    .arg(qualified(&member)),
                ClassfileFinding::ParamAnnotationsMismatch { file: path } => {
                    Diagnostic::warning(lm::RUNTIME_VISIBLE_INVISIBLE_PARAM_ANNOTATIONS_MISMATCH)
                        .lint("classfile")
                        .arg(path.to_string_lossy().into_owned())
                }
                ClassfileFinding::ParamAnnotationsDropped { file: path } => {
                    Diagnostic::warning(lm::RUNTIME_INVISIBLE_PARAMETER_ANNOTATIONS)
                        .lint("classfile")
                        .arg(path.to_string_lossy().into_owned())
                }
            };
            (key, d)
        })
        .collect()
}

fn merge_classfile(
    diagnostics: &[Diagnostic],
    warnings: &mut Vec<(u64, Diagnostic)>,
    unit: usize,
    own_only: bool,
) -> Vec<Diagnostic> {
    let unit = unit as u64 + 1;
    let mut reached = Vec::with_capacity(diagnostics.len());
    let mut max = 0u32;
    for d in diagnostics {
        let pos = d
            .primary
            .as_ref()
            .map_or(u32::MAX, |l| u32::from(l.span.range.start()));
        max = max.max(pos);
        reached.push(max);
    }
    let mut slots: Vec<Vec<Diagnostic>> = vec![Vec::new(); diagnostics.len() + 1];
    let mut rest = Vec::new();
    for (k, w) in std::mem::take(warnings) {
        let u = k >> 32;
        if u == unit {
            slots[reached.partition_point(|&p| p < k as u32)].push(w);
        } else if !own_only && u < unit {
            slots[0].push(w);
        } else {
            rest.push((k, w));
        }
    }
    *warnings = rest;
    let mut out = Vec::with_capacity(diagnostics.len());
    let mut slots = slots.into_iter();
    for d in diagnostics {
        out.extend(slots.next().into_iter().flatten());
        out.push(d.clone());
    }
    out.extend(slots.flatten());
    out
}

fn merge_by_position(syntax: Vec<Diagnostic>, features: Vec<Diagnostic>) -> Vec<Diagnostic> {
    let pos = |d: &Diagnostic| d.primary.as_ref().map(|l| u32::from(l.span.range.start()));
    let mut out = Vec::with_capacity(syntax.len() + features.len());
    let mut features = features.into_iter().peekable();
    for d in syntax {
        let lexical = d.key == merapi_syntax::messages::PROCESSOR_MISSING_FROM_STRING_TEMPLATE;
        while let Some(f) = features.next_if(|f| pos(f) < pos(&d) || (lexical && pos(f) == pos(&d)))
        {
            out.push(f);
        }
        out.push(d);
    }
    out.extend(features);
    out
}

struct DebugInfo {
    lines: bool,
    vars: bool,
    source: bool,
}

fn debug_info(options: &Options) -> DebugInfo {
    let mut plain = false;
    let mut custom = false;
    let mut keys = DebugInfo {
        lines: false,
        vars: false,
        source: false,
    };
    for flag in &options.flags {
        if flag == "-g" {
            plain = true;
        } else if flag == "-g:none" {
            custom = true;
        } else if let Some(list) = flag.strip_prefix("-g:") {
            custom = true;
            for item in list.split(',') {
                match item {
                    "lines" => keys.lines = true,
                    "vars" => keys.vars = true,
                    "source" => keys.source = true,
                    _ => {}
                }
            }
        }
    }
    if custom {
        keys
    } else {
        DebugInfo {
            lines: true,
            vars: plain,
            source: true,
        }
    }
}

pub fn compile(
    options: &Options,
    files: &[FileId],
    sources: &SourceMap,
    emitter: &mut Emitter,
    out: &mut Output<'_>,
    charset: crate::encoding::Charset,
) -> ExitCode {
    if !crate::processing::annotated_eligible(options) {
        return attempt(options, files, sources, emitter, out, charset, None);
    }
    let trial = crate::processing::Trial::new();
    let mut tried = emitter.clone();
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let mut held = Output {
        stdout: &mut stdout,
        stderr: &mut stderr,
        stderr_is_terminal: out.stderr_is_terminal,
    };
    let code = attempt(
        options,
        files,
        sources,
        &mut tried,
        &mut held,
        charset,
        Some(&trial),
    );
    if trial.failed() {
        trial.undo();
        return attempt(options, files, sources, emitter, out, charset, Some(&trial));
    }
    *emitter = tried;
    let _ = out.stdout.write_all(&stdout);
    let _ = out.stderr.write_all(&stderr);
    code
}

fn attempt(
    options: &Options,
    files: &[FileId],
    sources: &SourceMap,
    emitter: &mut Emitter,
    out: &mut Output<'_>,
    charset: crate::encoding::Charset,
    trial: Option<&crate::processing::Trial>,
) -> ExitCode {
    let encoding_name = options
        .encoding
        .as_deref()
        .unwrap_or_else(|| charset.name());
    let mut reporter = crate::report::Reporter::new(options, emitter, out, sources);
    reporter.trial = trial;
    if let Some(reason) = trial.and_then(|trial| trial.reason()) {
        reporter.times.host(&[], &[(format!("full.{reason}"), 1)]);
    }
    let java_home = find_java_home();
    let jdk = java_home
        .as_deref()
        .and_then(jdk_feature)
        .unwrap_or(JAVA_FEATURE)
        .min(JAVA_FEATURE);
    let lint_javac = if options.mode == merapi_diag::Mode::Ecj {
        JAVA_FEATURE
    } else {
        jdk
    };
    reporter.set_javac(options, JAVA_FEATURE, lint_javac);
    let task = JAVAX_TOOLS_TASK.with(|t| t.get());
    let (validation, outcome) = crate::release::validate(options, jdk, java_home.as_deref(), task);
    let path_lint = !task
        && reporter
            .lint
            .is_enabled(merapi_check::lint::category_bit("path"));
    let option_error = validation
        .iter()
        .any(|d| d.key == messages::INVALID_SOURCE || d.key == messages::INVALID_TARGET);
    if path_lint && !matches!(outcome, crate::release::Outcome::Usage) {
        reporter.emit(&path_warnings(options));
    }
    reporter.emit(&validation);
    let levels = match outcome {
        crate::release::Outcome::Ok(levels) => {
            reporter.set_javac(options, levels.source, lint_javac);
            levels
        }
        crate::release::Outcome::Usage => {
            if options.ecj.is_some() {
                if path_lint && option_error {
                    reporter.emit(&path_warnings(options));
                }
                let _ = reporter.finish();
                let _ = write!(reporter.out.stderr, "{}", crate::usage_text(options.mode));
            } else {
                let _ = write!(reporter.out.stderr, "{}", crate::usage_text(options.mode));
                if path_lint && option_error {
                    reporter.emit(&path_warnings(options));
                }
            }
            return ExitCode::CommandLine;
        }
        crate::release::Outcome::Fail => {
            if options.ecj.is_some() {
                let _ = reporter.finish();
            }
            return ExitCode::CommandLine;
        }
    };
    reporter.times.mark("setup");
    let mut files: Vec<FileId> = files.to_vec();
    let mut generated_classes = false;
    let mut intercepted = None;
    let mut host_warnings: Vec<(String, String)> = Vec::new();
    let mut implicit_rewritten: FxHashMap<PathBuf, FileId> = FxHashMap::default();
    let source_level = levels.source;
    let warn_on_illegal_utf8 = options.ecj.is_none() && source_level <= 21;
    let force_preview = options.ecj.is_none()
        && options
            .flags
            .iter()
            .any(|f| f == "-XDforcePreview" || f.starts_with("-XDforcePreview="));
    let mut lang = merapi_check::features::Lang::new(
        source_level,
        jdk,
        options.flags.iter().any(|f| f == "--enable-preview"),
        force_preview,
    );
    lang.ecj = options.ecj.is_some();
    let no_line_doc_comments = !lang.ecj
        && options
            .flags
            .iter()
            .any(|f| f == "--disable-line-doc-comments");
    if let Some(d) = options
        .ecj
        .as_ref()
        .and_then(|config| config.preview_not_allowed(source_level))
        && let Some(&first) = files.first()
    {
        let start = merapi_span::TextRange::new(0.into(), 1.into());
        reporter.emit(&[d.at(merapi_span::Span::new(first, start))]);
        return reporter.finish();
    }
    let mut parsed_cache: FxHashMap<FileId, (ParsedFile, Vec<Diagnostic>)> = FxHashMap::default();
    let implicit = jdk < 23 && !options.processing_requested() && !options.proc_mode_is("none");
    let requested = options.processing_enabled() || !options.plugins.is_empty() || implicit;
    let search_path = || -> Vec<PathBuf> {
        if options.class_path.is_empty() {
            match crate::env::var_os("CLASSPATH") {
                Some(cp) => std::env::split_paths(&cp).collect(),
                None => vec![PathBuf::from(".")],
            }
        } else {
            options.class_path.clone()
        }
    };
    let mut found = requested && crate::processing::processors_found(options, &search_path());
    if found
        && crate::processing::only_discovered(options)
        && let Some(home) = java_home.as_deref()
        && jdk_feature(home).is_some_and(|feature| feature < 21)
    {
        crate::processing::warn_unusable_jdk(options, home, reporter.out.stderr);
        found = false;
    }
    let ends_before =
        |state| options.ecj.is_none() && options.should_stop.should_stop(state, false);
    let host = requested && (found || crate::processing::host_forced(options));
    if found
        && implicit
        && !reporter
            .lint
            .is_disabled(merapi_check::lint::category_bit("options"))
    {
        reporter.emit(&[Diagnostic::new(
            merapi_diag::Severity::Note,
            messages::IMPLICIT_PROCESSING,
        )]);
    }
    let proc_only = requested && options.proc_mode_is("only");
    let enter_only = !host
        && (proc_only
            || ends_before(CompileState::Attr)
            || options.proc_mode_is("none") && options.flags.iter().any(|f| f == "-Xprint"));
    let mut generated_files: Vec<PathBuf> = Vec::new();
    let mut entered_times: FxHashMap<FileId, usize> = FxHashMap::default();
    let mut probe = None;
    if host
        && !ends_before(CompileState::Attr)
        && crate::processing::probe_eligible(options)
        && !(merapi_jvm::is_embedded() && !merapi_jvm::attached())
        && let Some(home) = java_home.as_deref()
    {
        let paths: Vec<PathBuf> = files
            .iter()
            .map(|&f| sources.get(f).path().to_path_buf())
            .collect();
        probe = Some(crate::processing::start_probe(
            options,
            home,
            &paths,
            trial.and_then(|trial| trial.backup()),
        ));
    }
    let mut run_host = host && probe.is_none();
    let mut host_pending: Option<merapi_jvm::Pending> = None;
    let mut parse_werror_checked = false;
    let roots = files.len();
    let mut explicit = files.len();
    let mut enter_phase: FxHashSet<FileId> = FxHashSet::default();
    let mut last_all_enter = true;
    let mut known: Option<FxHashMap<PathBuf, Option<FileId>>> = None;
    let mut implicit_diagnostics: Vec<Diagnostic> = Vec::new();
    let mut requested_classes: Vec<(merapi_span::Symbol, FileId, PathBuf)> = Vec::new();
    let mut requested_keys: FxHashSet<(merapi_span::Symbol, FileId)> = FxHashSet::default();
    let mut bad_sources: FxHashMap<(merapi_model::ModuleId, merapi_span::Symbol), PathBuf> =
        FxHashMap::default();
    let mut discovery: Option<FxHashSet<FileId>> = None;
    let mut exact_reads = false;
    let mut invalid_archives_shown = false;
    let text_blocks = reporter
        .lint
        .is_enabled(merapi_check::lint::category_bit("text-blocks"));
    let dangling = jdk >= 23
        && reporter
            .lint
            .is_enabled(merapi_check::lint::category_bit("dangling-doc-comments"));
    let defers_lints = options.ecj.is_none() && jdk < 26;
    let mut entered: Option<FxHashSet<FileId>> = None;
    type ParsedLints = (Vec<Diagnostic>, Vec<(merapi_span::TextSize, Diagnostic)>);
    let mut lint_cache: FxHashMap<FileId, ParsedLints> = FxHashMap::default();
    let deepest = Deepest::default();
    macro_rules! restart_with_host {
        () => {{
            reporter.times.mark("probe");
            reporter.buffer = None;
            files.truncate(roots);
            explicit = roots;
            enter_phase.clear();
            last_all_enter = true;
            known = None;
            implicit_diagnostics.clear();
            requested_classes.clear();
            requested_keys.clear();
            discovery = None;
            run_host = true;
            continue;
        }};
    }
    let accepted = std::cell::Cell::new(stack::WORKER);
    let deeper = std::cell::Cell::new(None);
    macro_rules! ensure_stack {
        () => {
            if let Some(found) = deepest.get()
                && stack::sizes(found.0)[0] > accepted.get()
            {
                deeper.set(Some(found));
                return ExitCode::Ok;
            }
        };
    }
    macro_rules! ensure_constants {
        ($sources:expr) => {
            let deep = &$sources.deep_constant;
            if deep.load(std::sync::atomic::Ordering::Relaxed) {
                let first = files.first().map(|&file| sources.get(file));
                let path = first.map_or_else(String::new, |f| merapi_diag::display_path(f.path()));
                let reason = "a constant needs too many others";
                return out_of_stack(options, &path, reason, &mut reporter);
            }
        };
    }
    let mut run = || loop {
        if std::mem::take(&mut run_host) {
            if merapi_jvm::is_embedded() && !merapi_jvm::attached() {
                return ExitCode::Delegate;
            }
            let Some(home) = java_home.as_deref() else {
                reporter.emit(&[Diagnostic::error(messages::NO_JDK)]);
                return reporter.finish();
            };
            let paths: Vec<PathBuf> = files
                .iter()
                .map(|&f| sources.get(f).path().to_path_buf())
                .collect();
            let pending = host_pending
                .take()
                .unwrap_or_else(|| crate::processing::start(options, home, &paths));
            let unparsed: Vec<FileId> = files
                .iter()
                .copied()
                .filter(|f| !parsed_cache.contains_key(f))
                .collect();
            let parsed = largest_first(
                &unparsed,
                |file| sources.get(*file).text().len(),
                |&file| parse_file(sources, file, lang, &deepest, no_line_doc_comments),
            );
            for (file, unit, diagnostics) in parsed {
                parsed_cache.insert(file, (unit, diagnostics));
            }
            reporter.times.mark("parse");
            let mut known = crate::processing::Files::new(sources, &files, charset);
            match crate::processing::finish(options, home, pending, &mut known, &mut reporter) {
                crate::processing::Outcome::Stop(code) => return code,
                crate::processing::Outcome::Fallback(path, reason) => {
                    return crate::processing::javac_compile(
                        options,
                        home,
                        &paths,
                        (path, reason),
                        &mut known,
                        &mut reporter,
                    );
                }
                crate::processing::Outcome::Continue {
                    sources: generated,
                    classes,
                    rewritten,
                    outputs,
                    report,
                    late,
                    warnings,
                    annotated,
                    enters,
                } => {
                    for (path, count) in enters {
                        if let Some(id) = known.load(Path::new(&path)) {
                            entered_times.insert(id, count as usize + 1);
                        }
                    }
                    generated_classes = classes;
                    intercepted = outputs;
                    host_warnings = warnings;
                    for path in generated {
                        if let Some(id) = known.load(&path)
                            && !files.contains(&id)
                        {
                            files.push(id);
                            generated_files.push(canonical(&path));
                        }
                    }
                    for unit in rewritten {
                        let Some(original) = known.load(&unit.path) else {
                            continue;
                        };
                        let path = sources.get(original).path().to_path_buf();
                        let id = crate::processing::add_rewritten(sources, original, unit);
                        reporter.rewritten.insert(id, original);
                        if let Some(&times) = entered_times.get(&original) {
                            entered_times.insert(id, times);
                        }
                        let (_, unit, diagnostics) =
                            parse_file(sources, id, lang, &deepest, no_line_doc_comments);
                        if diagnostics
                            .iter()
                            .any(|d| d.severity == merapi_diag::Severity::Error)
                        {
                            let reason = "the re-emitted text does not parse".to_string();
                            return crate::processing::javac_compile(
                                options,
                                home,
                                &paths,
                                (path, reason),
                                &mut known,
                                &mut reporter,
                            );
                        }
                        parsed_cache.insert(id, (unit, diagnostics));
                        match files.iter_mut().find(|f| **f == original) {
                            Some(slot) => *slot = id,
                            None => {
                                implicit_rewritten.insert(canonical(&path), id);
                            }
                        }
                    }
                    match (trial, annotated) {
                        (Some(trial), Some(annotated)) => {
                            let chosen = annotated.roots.iter().map(|&index| files[index]);
                            entered = Some(chosen.chain(files[roots..].iter().copied()).collect());
                            trial.hold(crate::processing::Held {
                                report: *report,
                                round: *annotated,
                            });
                        }
                        _ => crate::processing::emit_report(*report, &mut reporter),
                    }
                    reporter.times.mark("processing");
                    if let Some(pending) = late {
                        let files = known.clone();
                        reporter.late =
                            Some(Box::new(move || crate::processing::late(pending, files)));
                    }
                    if options.ecj.is_none() {
                        let errors = reporter.emitted_errors();
                        if options
                            .should_stop
                            .should_stop(CompileState::Attr, reporter.error_count() > 0)
                        {
                            if errors == 0 {
                                reporter.discard_late();
                            }
                            return reporter.finish();
                        }
                    }
                }
            }
            explicit = files.len();
        }
        reporter.buffer = Some(Vec::new());
        reporter.emit(&implicit_diagnostics);
        let emitted_implicit = implicit_diagnostics.len();
        let missing: Vec<FileId> = files
            .iter()
            .copied()
            .filter(|f| !parsed_cache.contains_key(f))
            .collect();
        let size = |file: &FileId| sources.get(*file).text().len();
        let fresh = largest_first(&missing, size, |&file| {
            parse_file(sources, file, lang, &deepest, no_line_doc_comments)
        });
        for (file, unit, mut diagnostics) in fresh {
            if let Some(config) = &options.ecj {
                ecj_restricted_type_names(&mut diagnostics, config.compliance_level(), lang.source);
            }
            parsed_cache.insert(file, (unit, diagnostics));
        }
        ensure_stack!();
        if text_blocks || dangling {
            let unlinted: Vec<FileId> = files
                .iter()
                .copied()
                .filter(|f| !lint_cache.contains_key(f))
                .collect();
            let linted = largest_first(&unlinted, size, |&file| {
                let (unit, diagnostics) = &parsed_cache[&file];
                let root = merapi_syntax::SyntaxNode::new_root(unit.green.clone());
                let mut all = diagnostics.clone();
                let mut deferred = Vec::new();
                if text_blocks {
                    let warnings = merapi_check::lint::text_block_warnings(file, &root, jdk >= 26);
                    if jdk >= 26 {
                        deferred.extend(warnings.into_iter().map(|d| (0.into(), d)));
                    } else {
                        all = merge_by_position(all, warnings);
                    }
                }
                if dangling {
                    deferred.extend(merapi_check::dangling_doc_comments(file, &root, jdk < 26));
                }
                (all, deferred)
            });
            lint_cache.extend(unlinted.into_iter().zip(linted));
        }
        let mut syntax_errors = false;
        let mut broken_files: Vec<FileId> = Vec::new();
        let mut restricted_errors: Vec<(FileId, merapi_span::TextSize)> = Vec::new();
        let parser_preview_lost = jdk >= 25
            && files.iter().any(|file| {
                parsed_cache[file].1.iter().any(|d| {
                    d.severity == merapi_diag::Severity::Error
                        && !(options.ecj.is_some() && ecj_restricted_type_name(d))
                })
            })
            && options.should_stop.should_stop(CompileState::Enter, true);
        let only_processed = options.ecj.is_some() && options.proc_mode_is("only");
        let kept = |diagnostics: &[Diagnostic]| -> Vec<Diagnostic> {
            if only_processed {
                return Vec::new();
            }
            diagnostics
                .iter()
                .filter(|d| {
                    !parser_preview_lost
                        || (d.key != merapi_check::messages::PREVIEW_FEATURE_USE
                            && d.key != merapi_check::messages::PREVIEW_FEATURE_USE_PLURAL)
                })
                .cloned()
                .collect()
        };
        let mut deferred_lints: Vec<Diagnostic> = Vec::new();
        let mut dangling_lints = merapi_check::DanglingLints::default();
        let mut units = Vec::with_capacity(files.len());
        for file in &files {
            let (unit, diagnostics) = &parsed_cache[file];
            reporter.add_tree(*file, &unit.green);
            let in_bodies = options.ecj.is_some() && ecj_bodies_only(unit, diagnostics);
            for d in diagnostics
                .iter()
                .filter(|d| d.severity == merapi_diag::Severity::Error)
            {
                if options.ecj.is_some() && ecj_restricted_type_name(d) {
                    if let Some(l) = &d.primary {
                        restricted_errors.push((l.span.file, l.span.range.start()));
                    }
                } else if in_bodies {
                    syntax_errors = true;
                    let at = d.primary.iter().map(|l| l.span.range.start());
                    restricted_errors.extend(at.map(|at| (*file, at)));
                } else if !broken_files.contains(file) {
                    syntax_errors = true;
                    broken_files.push(*file);
                }
            }
            match lint_cache.get(file) {
                Some((all, deferred)) => {
                    reporter.emit(&kept(all));
                    for (at, d) in deferred {
                        if defers_lints {
                            dangling_lints
                                .entry((*file, *at))
                                .or_default()
                                .push(d.clone());
                        } else {
                            deferred_lints.push(d.clone());
                        }
                    }
                }
                None => reporter.emit(&kept(diagnostics)),
            }
            units.push(ParsedFile {
                file: unit.file,
                path: unit.path.clone(),
                green: unit.green.clone(),
                module: merapi_model::ModuleId::UNNAMED,
            });
        }
        reporter.times.mark("parse");
        if let Some(pending) = probe.as_mut().and_then(|p| {
            p.mentions(|| {
                trial
                    .filter(|trial| trial.active() && !syntax_errors)
                    .and_then(|_| {
                        let warned = |file: FileId| match lint_cache.get(&file) {
                            Some((all, deferred)) => {
                                !all.is_empty() || defers_lints && !deferred.is_empty()
                            }
                            None => !parsed_cache[&file].1.is_empty(),
                        };
                        let auxiliary = reporter
                            .lint
                            .is_enabled(merapi_check::lint::category_bit("auxiliaryclass"));
                        crate::present::shapes(&units[..roots], warned, auxiliary)
                    })
                    .unwrap_or_else(|| crate::present::mentions(&units[..roots]))
            })
        }) {
            probe = None;
            host_pending = Some(pending);
            restart_with_host!();
        }
        if probe.is_some() {
            reporter.times.mark("probe");
        }
        if options.ecj.is_none()
            && options
                .should_stop
                .should_stop(CompileState::Enter, syntax_errors)
        {
            if enter_only && proc_only {
                reporter.emit(&[Diagnostic::warning(messages::PROC_ONLY_NO_PROCESSORS)]);
            }
            return reporter.finish();
        }
        if only_processed
            && options
                .ecj
                .as_ref()
                .is_none_or(|c| c.class_names.is_empty())
        {
            return reporter.finish();
        }
        if !host
            && !std::mem::replace(&mut parse_werror_checked, true)
            && options.should_stop.should_stop(CompileState::Enter, true)
            && reporter.buffered_werror()
        {
            if reporter.error_count() > 0 {
                if enter_only && proc_only {
                    reporter.emit(&[Diagnostic::warning(messages::PROC_ONLY_NO_PROCESSORS)]);
                }
                return reporter.finish();
            }
            reporter.buffer = Some(Vec::new());
        }
        let Some(java_home) = java_home.clone() else {
            reporter.emit(&[Diagnostic::error(messages::NO_JDK)]);
            return reporter.finish();
        };
        let release = levels.release;
        let system_option = options
            .modules
            .system
            .as_deref()
            .filter(|_| !(task && release.is_some()));
        let system = match system_option {
            Some("none") => None,
            Some(home) => Some(PathBuf::from(home)),
            None => Some(java_home.clone()),
        };
        let boot = options
            .ecj
            .as_ref()
            .and_then(|config| config.platform_home());
        let system = boot.unwrap_or(system);
        if system_option.is_some()
            && options.ecj.is_none()
            && options.mode != merapi_diag::Mode::Ecj
            && let Some(feature) = system.as_deref().and_then(jdk_feature)
            && feature > jdk
        {
            reporter.emit(&[Diagnostic::error(messages::BAD_CLASS_FILE)
                .arg("module-info")
                .arg("/modules/java.base/module-info.class")
                .arg(format!(
                    "class file has wrong version {}.0, should be {}.0",
                    44 + feature,
                    44 + jdk
                ))]);
            return reporter.finish();
        }
        let from_release = release.is_some_and(|r| r < jdk);
        let javac = options.ecj.is_none() && options.mode != merapi_diag::Mode::Ecj;
        let symbol_file_ignored = javac
            && options
                .flags
                .iter()
                .any(|f| f == "-XDignore.symbol.file" || f.starts_with("-XDignore.symbol.file="));
        let symbol_file = source_level < 9
            && javac
            && !symbol_file_ignored
            && options.modules.boot_class_path.is_empty();
        let platform = match (release, &system) {
            (Some(r), _) if r < jdk => Platform::release(&java_home, r).map(Some),
            (_, Some(home)) => Platform::current_with_preview(home, lang.value_classes())
                .map(|p| {
                    if release.is_some() {
                        p.as_current_release()
                    } else if symbol_file {
                        p.with_symbol_file()
                    } else {
                        p
                    }
                })
                .map(Some),
            (_, None) => Ok(None),
        };
        let platform = match platform {
            Ok(p) => p,
            Err(e) if !from_release && system_option.is_some() => {
                let home = system.unwrap_or_default();
                reporter.emit(&[Diagnostic::error(messages::ERROR_READING_FILE)
                    .arg(merapi_diag::display_path(&home))
                    .arg(e.to_string())]);
                return reporter.finish();
            }
            Err(_) => {
                let shown = options.release.clone().unwrap_or_default();
                reporter.emit(&[Diagnostic::error(messages::RELEASE_NOT_SUPPORTED)
                    .arg(shown)
                    .arg(merapi_diag::display_path(&java_home))]);
                return reporter.finish();
            }
        };
        let major_version = (44 + levels.target) as u16;
        let preview = options.flags.iter().any(|f| f == "--enable-preview");
        let source = source_level;
        let class_path = if options.class_path.is_empty() {
            match crate::env::var_os("CLASSPATH") {
                Some(cp) => std::env::split_paths(&cp).collect(),
                None => vec![PathBuf::from(".")],
            }
        } else {
            options.class_path.clone()
        };
        let mut class_path = class_path;
        let given = class_path.len();
        if generated_classes {
            class_path.push(
                options
                    .output_dir
                    .clone()
                    .unwrap_or_else(|| PathBuf::from(".")),
            );
        }
        let user_first = options.flags.iter().any(|f| f == "-XXuserPathsFirst");
        let mut user_class_entries = None;
        let mut platform_after = 0;
        let mut platform_replaced = false;
        if options.ecj.is_none() {
            class_path = expand_manifest_class_path(class_path);
            let prepend = options.boot_prepend.clone();
            let append = options.boot_append.clone();
            if let Some(replacement) = &options.boot_class_path {
                platform_replaced = true;
                let mut boot = prepend;
                boot.extend(replacement.iter().cloned());
                boot.extend(append);
                if user_first {
                    user_class_entries = Some(class_path.len());
                    class_path.extend(boot);
                } else {
                    boot.append(&mut class_path);
                    class_path = boot;
                }
            } else if user_first {
                user_class_entries = Some(class_path.len());
                class_path.extend(prepend.iter().cloned());
                platform_after = class_path.len();
                class_path.extend(append);
            } else {
                let mut entries = prepend;
                platform_after = entries.len();
                entries.extend(append);
                entries.extend(class_path);
                class_path = entries;
            }
        }
        let loaded: std::cell::RefCell<Option<LoadedModuleInfo>> = std::cell::RefCell::new(None);
        let parse_module_info = |path: &Path| {
            let key = canonical(path);
            let (id, unit, diagnostics) = match implicit_rewritten
                .get(&key)
                .and_then(|id| parsed_cache.get(id).map(|parsed| (*id, parsed)))
            {
                Some((id, (unit, diagnostics))) => (id, unit.clone(), diagnostics.clone()),
                None => {
                    let (id, _) = load_source(sources, charset, encoding_name, lang.ecj, path)?;
                    let (_, unit, diagnostics) =
                        parse_file(sources, id, lang, &deepest, no_line_doc_comments);
                    (id, unit, diagnostics)
                }
            };
            *loaded.borrow_mut() = Some((key, id, unit.clone(), diagnostics.clone()));
            Ok((unit, diagnostics))
        };
        let setup = crate::modules::setup(
            options,
            &units,
            explicit,
            source_level >= 9,
            warn_on_illegal_utf8,
            jdk < 25,
            (44 + jdk) as u16,
            &parse_module_info,
            &generated_files,
        );
        if let Some((key, id, unit, diagnostics)) = loaded.into_inner() {
            implicit_rewritten.insert(key, id);
            parsed_cache.entry(id).or_insert((unit, diagnostics));
        }
        ensure_stack!();
        if let Some(parsed) = &setup.unparsable {
            let (unit, diagnostics) = &**parsed;
            reporter.add_tree(unit.file, &unit.green);
            reporter.emit(diagnostics);
            reporter.flush();
            return reporter.finish();
        }
        let mut module_options = setup.options.clone();
        if options.ecj.is_some() && source_level < 9 {
            class_path.extend(module_path_classpath_entries(&module_options.module_path));
            module_options.module_path.clear();
        }
        let search_path = options.ecj.as_ref().map_or_else(Vec::new, |config| {
            let mut entries = config.search_entries();
            let added = class_path.iter().skip(given);
            entries.extend(added.map(|path| merapi_model::SearchEntry {
                path: path.clone(),
                kind: merapi_model::SearchKind::Classes,
                rules: None,
            }));
            entries
        });
        let mut model = match Model::new(ModelOptions {
            platform,
            class_path,
            platform_after,
            platform_replaced,
            user_paths_first: user_first,
            user_class_entries,
            modules: module_options,
            multi_release: match &options.ecj {
                Some(config) if config.release.is_none() => None,
                _ => Some(levels.target),
            },
            target: Some(levels.target),
            member_annotations: options.ecj.is_some(),
            type_annotations: options.ecj.as_ref().is_some_and(|c| {
                c.get("org.eclipse.jdt.core.compiler.annotation.nullanalysis") == "enabled"
            }),
            unnamed_reads_module_path: options.ecj.is_some() && source_level >= 9,
            ecj_class_reader: options.ecj.is_some(),
            warn_on_illegal_utf8,
            raw_utf8_names: jdk < 25,
            search_path,
        }) {
            Ok(m) => m,
            Err(e) => {
                reporter.emit(&[Diagnostic::error(messages::ERROR_READING_FILE)
                    .arg(merapi_diag::display_path(&java_home))
                    .arg(e.message)]);
                return reporter.finish();
            }
        };
        if source_level < 9 {
            model.disable_modules();
        }
        if symbol_file_ignored {
            model.ignore_symbol_file();
        }
        if let Some(config) = &options.ecj
            && !std::mem::replace(&mut invalid_archives_shown, true)
        {
            for (path, _) in model.bad_class_path() {
                let mut entries = config.search_path.iter();
                if let Some(entry) = entries.find(|entry| Path::new(&entry.path) == path) {
                    let _ = writeln!(
                        reporter.out.stderr,
                        "File provided via {} is not a valid jar: {}",
                        entry.kind.option(),
                        entry.absolute().display()
                    );
                }
            }
        }
        if let Some(config) = &options.ecj
            && config.get("org.eclipse.jdt.core.compiler.processAnnotations") == crate::ecj::ENABLED
            && let Some((key, name)) = config.class_names.iter().find_map(|name| {
                let (module, class) = match name.split_once('/') {
                    Some((module, class)) if !module.is_empty() && source_level >= 9 => {
                        (Some(module), class)
                    }
                    _ => (None, name.as_str()),
                };
                if let Some(module) = module
                    && model.module(module).is_none()
                {
                    return Some(("configure.invalidModuleName", module));
                }
                model
                    .find_class(merapi_model::ModuleId::UNNAMED, &class.replace('.', "/"))
                    .is_none()
                    .then_some(("configure.invalidClassName", name.as_str()))
            })
        {
            let _ = writeln!(reporter.out.stderr, "{}", crate::ecj::bind(key, &[name]));
            return ExitCode::Error;
        }
        if only_processed {
            return reporter.finish();
        }
        model.set_source_path(
            options.source_path.clone(),
            options.flags.iter().any(|f| f == "-Xprefer:source"),
            options.ecj.is_none(),
        );
        model.set_fail_complete(options.fail_complete.clone());
        if options.mode == merapi_diag::Mode::Ecj {
            model.set_known_file_names(&options.sources);
        }
        if options.ecj.is_some() {
            model.set_unresolvable_sources(bad_sources.keys().map(|(_, n)| *n).collect());
        } else {
            model.set_bad_sources(bad_sources.clone());
        }
        let model = std::sync::Arc::new(model);
        let classfile_lint = reporter
            .lint
            .is_enabled(merapi_check::lint::category_bit("classfile"));
        let classfile_notes = classfile_lint || lint_javac < 27;
        if classfile_notes {
            model.enable_classfile_lint(classfile_lint, lint_javac, reporter.emit_warnings);
            if exact_reads {
                model.track_completion_reads();
            }
        }
        if options.mode != merapi_diag::Mode::Ecj {
            model.set_max_class_major((44 + jdk) as u16);
            model.enable_read_tracking();
        }
        let patch_only_dirs: Vec<PathBuf> = setup
            .options
            .patch
            .iter()
            .filter(|(name, _)| {
                !setup
                    .options
                    .source_modules
                    .iter()
                    .any(|module| module.name == *name)
            })
            .flat_map(|(_, dirs)| dirs.iter().map(|dir| absolute(dir)))
            .collect();
        let mut output_modules: FxHashMap<FileId, String> = FxHashMap::default();
        let output_segments: FxHashMap<&str, String> = setup
            .options
            .source_modules
            .iter()
            .filter_map(|module| {
                let segment = module
                    .output
                    .as_ref()
                    .and_then(|output| output.file_name())
                    .and_then(|name| name.to_str())?;
                Some((module.name.as_str(), segment.to_string()))
            })
            .collect();
        for (unit, name) in units.iter_mut().zip(&setup.file_modules) {
            if let Some(name) = name {
                if let Some(id) = model.module(name) {
                    unit.module = id;
                }
                if setup.multi {
                    let segment = output_segments
                        .get(name.as_str())
                        .cloned()
                        .unwrap_or_else(|| name.clone());
                    output_modules.insert(unit.file, segment);
                }
            }
        }
        let (clash_roots, clash_spanned) = crate::modules::clash_roots(&model, &units);
        let mut structure = setup.diagnostics.clone();
        structure.extend(crate::modules::graph_diagnostics(
            options, &model, &units, lint_javac,
        ));
        if options.mode == merapi_diag::Mode::Ecj {
            structure.extend(crate::modules::structure_diagnostics(
                &model, &units, lang, false,
            ));
        } else {
            structure.extend(crate::modules::structure_and_completed_diagnostics(
                options,
                &model,
                &units,
                lang,
                lint_javac >= 26,
            ));
        }
        if let Some(config) = &options.ecj
            && source_level >= 9
        {
            let mut roots: Vec<String> = Vec::new();
            for value in options
                .modules
                .add_modules
                .iter()
                .chain(&options.modules.limit_modules)
            {
                for name in value
                    .split(',')
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                {
                    if !roots.iter().any(|root| root == name) {
                        roots.push(name.to_string());
                    }
                }
            }
            let is_root = |d: &Diagnostic| {
                d.key == messages::MODULE_OPTION_NOT_FOUND
                    && d.args
                        .first()
                        .is_some_and(|name| roots.iter().any(|root| root == name))
            };
            let invalid_root = roots.iter().find(|root| {
                model.module(root).is_none()
                    || structure
                        .iter()
                        .any(|d| is_root(d) && d.args.first().is_some_and(|name| name == *root))
            });
            if let Some(name) = invalid_root.cloned() {
                if config.get("org.eclipse.jdt.core.compiler.processAnnotations")
                    == crate::ecj::ENABLED
                {
                    let _ = writeln!(
                        reporter.out.stderr,
                        "{}",
                        crate::ecj::bind("configure.invalidModuleName", &[&name])
                    );
                    return ExitCode::CommandLine;
                }
                structure.retain(|d| !is_root(d));
            }
        }
        let host_warning = |d: &Diagnostic| {
            entered
                .as_ref()
                .is_some_and(|entered| crate::processing::host_warning(d, entered))
        };
        let structure_warned = structure.iter().any(host_warning);
        let mut reported = host_warnings.clone();
        structure.retain(|d| !crate::processing::reported_by_host(d, &mut reported));
        if defers_lints {
            let (held, now): (Vec<Diagnostic>, Vec<Diagnostic>) = structure
                .iter()
                .cloned()
                .partition(|d| merapi_check::is_deferred(d, jdk));
            deferred_lints.extend(held);
            reporter.emit(&now);
        } else {
            reporter.emit(&structure);
        }
        let missing_boot_java_lang = options.ecj.is_none()
            && options.boot_class_path.is_some()
            && source_level < 9
            && !model
                .package_exists(model.lookup_package(merapi_model::ModuleId::UNNAMED, "java/lang"));
        let missing_module_java_lang = system_option == Some("none")
            && source_level >= 9
            && model
                .module("java.base")
                .is_none_or(|module| model.find_class(module, "java/lang/Object").is_none());
        if missing_boot_java_lang || missing_module_java_lang {
            reporter.emit(&[Diagnostic::error(messages::NO_JAVA_LANG)]);
            reporter.flush();
            reporter.emit(&drain_newer(&model, options));
            return reporter.finish();
        }
        if structure
            .iter()
            .any(|d| d.severity == merapi_diag::Severity::Error)
            && options.ecj.is_none()
            && options.should_stop.should_stop(CompileState::Attr, true)
        {
            reporter.flush();
            reporter.emit(&crate::modules::recovered_module_clash_diagnostics(
                options,
                &model,
                &clash_roots,
                &clash_spanned,
                lint_javac >= 26,
            ));
            reporter.emit(&drain_newer(&model, options));
            return reporter.finish();
        }
        for module in setup
            .options
            .source_modules
            .iter()
            .filter(|m| !m.info_from_class)
        {
            if let Some(id) = model.module(&module.name)
                && model.in_graph(id)
                && !units.iter().any(|u| {
                    u.module == id && u.path.file_name().is_some_and(|n| n == "module-info.java")
                })
                && let Some(path) = module
                    .source_dirs
                    .iter()
                    .find_map(|d| merapi_model::exact_file(d, "module-info.java"))
            {
                model.request_source(merapi_span::Symbol::intern("module-info"), path);
            }
        }
        for (name, path) in &setup.options.patch_module_infos {
            if let Some(id) = model.module(name)
                && model.in_graph(id)
                && !units.iter().any(|u| {
                    u.module == id && u.path.file_name().is_some_and(|n| n == "module-info.java")
                })
            {
                model.request_source(merapi_span::Symbol::intern("module-info"), path.clone());
            }
        }
        let file_modules: FxHashMap<FileId, merapi_model::ModuleId> =
            units.iter().map(|u| (u.file, u.module)).collect();
        reporter.times.mark("model");
        let null_annotations: Vec<String> = options
            .ecj
            .as_ref()
            .filter(|c| c.get("org.eclipse.jdt.core.compiler.annotation.nullanalysis") == "enabled")
            .map(|c| {
                ["nullable", "nonnull", "nonnullbydefault"]
                    .iter()
                    .flat_map(|k| {
                        let key = format!("org.eclipse.jdt.core.compiler.annotation.{k}");
                        let secondary = format!("{key}.secondary");
                        let mut names: Vec<String> = vec![c.get(&key).to_string()];
                        names.extend(c.get(&secondary).split(',').map(str::to_string));
                        names
                    })
                    .filter_map(|n| n.trim().rsplit('.').next().map(str::to_string))
                    .filter(|n| !n.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let ecj_unused_private = options.ecj.as_ref().is_some_and(|c| {
            [
                "unusedPrivateMember",
                "unusedLocal",
                "unusedParameter",
                "unusedImport",
                "unusedLambdaParameter",
                "unusedExceptionParameter",
                "unusedTypeParameter",
                "unusedDeclaredThrownException",
            ]
            .iter()
            .any(|k| c.enabled(&format!("org.eclipse.jdt.core.compiler.problem.{k}")))
        });
        let ecj_analyses = options.ecj.as_ref().map_or_else(Default::default, |c| {
            let key = |k: &str| format!("org.eclipse.jdt.core.compiler.problem.{k}");
            let on = |k: &str| c.enabled(&key(k));
            let documentation =
                c.get("org.eclipse.jdt.core.compiler.doc.comment.support") == "enabled";
            merapi_check::ecj_analyses::Options {
                parameter_assignment: on("parameterAssignment"),
                boxing: on("autoboxing"),
                redundant_superinterface: on("redundantSuperinterface"),
                missing_deprecated: on("missingDeprecatedAnnotation"),
                static_methods: on("reportMethodCanBeStatic")
                    || on("reportMethodCanBePotentiallyStatic"),
                synthetic_access: on("syntheticAccessEmulation"),
                nestmates: levels.target >= 11,
                missing_tags: merapi_check::ecj_javadoc::MissingTags {
                    enabled: documentation && on("missingJavadocTags"),
                    overriding: c.get(&key("missingJavadocTagsOverriding")) == "enabled",
                    type_parameters: c.get(&key("missingJavadocTagsMethodTypeParameters"))
                        == "enabled",
                    visibility: merapi_check::ecj_javadoc::Visibility::named(
                        c.get(&key("missingJavadocTagsVisibility")),
                    ),
                },
                missing_comments: merapi_check::ecj_javadoc::MissingComments {
                    enabled: documentation && on("missingJavadocComments"),
                    overriding: c.get(&key("missingJavadocCommentsOverriding")) == "enabled",
                    visibility: merapi_check::ecj_javadoc::Visibility::named(
                        c.get(&key("missingJavadocCommentsVisibility")),
                    ),
                },
                documentation,
            }
        });
        let formatter = reporter.emitter.features();
        let entered = merapi_check::enter(
            &model,
            units,
            CheckOptions {
                major_version,
                preview,
                force_preview,
                source,
                compact_diags: compact_diags(options),
                raw_diags: reporter.emitter.raw(),
                formatter_simple: formatter.simple,
                formatter_where: formatter.where_clauses,
                formatter_unique: formatter.unique_tvars,
                javac: jdk,
                lints: reporter.lint.enabled,
                record_uses: ecj_unused_private
                    || ecj_analyses.needs_uses()
                    || options.ecj.as_ref().is_some_and(|c| c.verbose),
                ecj: options
                    .ecj
                    .as_ref()
                    .map(|c| {
                        let problem =
                            |k: &str| format!("org.eclipse.jdt.core.compiler.problem.{k}");
                        merapi_check::EcjChecks {
                            active: true,
                            local_hiding: c.enabled(&problem("localVariableHiding")),
                            field_hiding: c.enabled(&problem("fieldHiding")),
                            special_param_hiding: c.get(&problem("specialParameterHidingField"))
                                == "enabled",
                            type_hiding: c.enabled(&problem("typeParameterHiding")),
                            unlikely_collection: c
                                .enabled(&problem("unlikelyCollectionMethodArgumentType")),
                            unlikely_equals: c.enabled(&problem("unlikelyEqualsArgumentType")),
                            unlikely_strict: c
                                .get(&problem("unlikelyCollectionMethodArgumentTypeStrict"))
                                == "enabled",
                            override_interface: c.get(&problem(
                                "missingOverrideAnnotationForInterfaceMethodImplementation",
                            )) == "enabled",
                            super_invocation: c
                                .enabled(&problem("overridingMethodWithoutSuperInvocation")),
                            deprecation: [
                                "deprecation",
                                "terminalDeprecation",
                                "memberOfDeprecatedTypeNotDeprecated",
                            ]
                            .iter()
                            .any(|k| c.enabled(&problem(k))),
                            unnecessary_type_check: c.enabled(&problem("unnecessaryTypeCheck")),
                            avoidable_generics_only: c
                                .get(&problem("unavoidableGenericTypeProblems"))
                                == "disabled",
                            api_leak: c.enabled(&problem("APILeak")),
                            missing_default: c.enabled(&problem("missingDefaultCase")),
                            enum_case_despite_default: c
                                .get(&problem("missingEnumCaseDespiteDefault"))
                                == "enabled"
                                && c.enabled(&problem("incompleteEnumSwitch")),
                            boxing: ecj_analyses.boxing,
                            redundant_type_arguments: c
                                .enabled(&problem("redundantSpecificationOfTypeArguments")),
                            unqualified_field: c.enabled(&problem("unqualifiedFieldAccess")),
                            invalid_docs: merapi_check::ecj_doc_references::InvalidDocs {
                                enabled: ecj_analyses.documentation
                                    && c.enabled(&problem("invalidJavadoc")),
                                tags: c.get(&problem("invalidJavadocTags")) == "enabled",
                                deprecated: c.get(&problem("invalidJavadocTagsDeprecatedRef"))
                                    == "enabled",
                                hidden: c.get(&problem("invalidJavadocTagsNotVisibleRef"))
                                    == "enabled",
                                visibility: merapi_check::ecj_javadoc::Visibility::named(
                                    c.get(&problem("invalidJavadocTagsVisibility")),
                                ),
                                descriptions: match c.get(&problem("missingJavadocTagDescription"))
                                {
                                    "no_tag" => {
                                        merapi_check::ecj_doc_references::Descriptions::None
                                    }
                                    "all_standard_tags" => {
                                        merapi_check::ecj_doc_references::Descriptions::All
                                    }
                                    _ => merapi_check::ecj_doc_references::Descriptions::Return,
                                },
                            },
                            overriding_deprecated: c
                                .get(&problem("deprecationWhenOverridingDeprecatedMethod"))
                                == "enabled",
                            unused_type_arguments: c
                                .enabled(&problem("unusedTypeArgumentsForMethodInvocation")),
                            deprecation_everywhere: c.get(&problem("deprecationInDeprecatedCode"))
                                == "enabled",
                            null_types: c
                                .get("org.eclipse.jdt.core.compiler.annotation.nullanalysis")
                                == "enabled",
                        }
                    })
                    .unwrap_or_default(),
                exhaustive_details: !options
                    .flags
                    .iter()
                    .any(|f| f == "-XDexhaustivityMaxBaseChecks=0"),
                string_concat_inline: options.string_concat_inline,
                save_parameter_names: found || options.flags.iter().any(|f| f == "-parameters"),
                module_version: options
                    .module_version
                    .as_deref()
                    .map(merapi_span::Symbol::intern),
                explicit_files: explicit,
                warn_on_access: options
                    .flags
                    .iter()
                    .any(|f| f == "-XDwarnOnAccessToMembers"),
                use_before_decl_warning: options.ecj.is_none()
                    && options
                        .flags
                        .iter()
                        .any(|f| f == "-XDuseBeforeDeclarationWarning"),
                find: if options.ecj.is_some() {
                    0
                } else {
                    merapi_check::find::modes(&options.flags, source)
                },
            },
        );
        let sources_db = entered.sources.clone();
        sources_db.set_dangling(std::mem::take(&mut dangling_lints));
        sources_db.set_entered_times(entered_times.clone());
        if sources_db.syms.names {
            reporter.emitter.resolve_names(Some(std::sync::Arc::new(
                merapi_check::types::NameTable::new(model.clone(), sources_db.clone()),
            )));
        }
        reporter.set_decls(
            sources_db
                .classes()
                .iter()
                .enumerate()
                .filter(|(_, c)| c.kind == merapi_check::NestKind::Top)
                .filter_map(|(i, c)| {
                    Some((
                        sources_db.files[c.file].file,
                        sources_db.class_node(i)?.text_range(),
                    ))
                })
                .collect(),
        );
        reporter.emit(&entered.diagnostics);
        reporter.times.mark("enter");
        let mut header_diags = sources_db.complete_all(&model);
        merapi_check::evaluate_deep_constants(&model, &sources_db, &deepest.files());
        ensure_constants!(sources_db);
        let is_entered = |d: &Diagnostic| {
            d.key == merapi_check::lint_messages::SUN_PROPRIETARY
                || lint_javac <= 25
                    && d.key == merapi_check::lint_messages::AUXILIARY_CLASS_ACCESSED
        };
        let mut held_entered: Vec<Diagnostic> = Vec::new();
        if options.ecj.is_none()
            && lint_javac >= 26
            && !enter_only
            && header_diags
                .iter()
                .all(|d| d.severity == merapi_diag::Severity::Warning)
        {
            held_entered.extend(header_diags.extract_if(.., |d| is_entered(d)));
        }
        let (enter_newer, mut held_newer): (Vec<_>, Vec<_>) = newer_classfiles(&model, options)
            .into_iter()
            .partition(|(k, _)| *k >> 32 == 0);
        if options.ecj.is_none() {
            reporter.emit(&merapi_check::import_deprecations(&model, &sources_db));
        }
        reporter.emit(&preview_classfiles(&model, options, &reporter));
        reporter.emit(&invalid_utf8_warnings(&model));
        reporter.emit(&merge_enter_newer(&sources_db, &header_diags, enter_newer));
        if !enter_only
            && (!host || options.plugins.is_empty())
            && crate::processing::doclint_requested(options)
        {
            let paths: Vec<PathBuf> = files
                .iter()
                .map(|&f| sources.get(f).path().to_path_buf())
                .collect();
            let mut doc_files = crate::processing::Files::new(sources, &files, charset);
            match crate::processing::doclint(options, &java_home, &paths, &mut doc_files) {
                Ok(diagnostics) => reporter.emit(&diagnostics),
                Err(error) => reporter.emit(&[crate::processing::jvm_unavailable(
                    &java_home,
                    &merapi_jvm::JvmError::Java(error),
                )]),
            }
        }
        reporter.times.mark("complete");
        if enter_only {
            reporter.emit(&crate::modules::recovered_module_clash_diagnostics(
                options,
                &model,
                &clash_roots,
                &clash_spanned,
                lint_javac >= 26,
            ));
            if proc_only {
                reporter.emit(&[Diagnostic::warning(messages::PROC_ONLY_NO_PROCESSORS)]);
            }
            reporter.emit(&drain_newer(&model, options));
            reporter.emit(&held_newer.into_iter().map(|(_, d)| d).collect::<Vec<_>>());
            return reporter.finish();
        }
        let header_requests: FxHashSet<PathBuf> = model
            .requested_sources()
            .into_iter()
            .map(|(_, p)| canonical(&p))
            .collect();
        let count = sources_db.classes().len();
        let mut mtypes = merapi_types::Types::new(&model);
        mtypes.ecj = options.ecj.is_some();
        if !mtypes.ecj {
            mtypes.javac = jdk;
        }
        let implicit: FxHashSet<FileId> = files[explicit..].iter().copied().collect();
        if found && !implicit.is_empty() && options.ecj.is_none() && options.implicit.is_none() {
            reporter.unprocessed_implicit = Some(match options.processing_requested() {
                true => merapi_check::messages::PROC_USE_IMPLICIT,
                false => merapi_check::messages::PROC_USE_PROC_OR_IMPLICIT,
            });
        }
        let implicit_none = options.implicit == Some(crate::options::Implicit::None);
        let skipped = if implicit_none {
            skipped_implicit(&model, &sources_db, &enter_phase)
        } else {
            vec![false; count]
        };
        model.end_early_reads();
        if options.ecj.is_none() {
            sources_db.set_read_units(javac_read_units(&model, &sources_db, &skipped));
        }
        for (i, &skip) in skipped.iter().enumerate() {
            let class = &sources_db.classes()[i];
            if class.kind != merapi_check::NestKind::Local || skip {
                continue;
            }
            if let Some(only) = &discovery {
                let file = sources_db.files[class.file].file;
                if !only.contains(&file) {
                    continue;
                }
            }
            let _read = sources_db.local_enter_unit(&model, i);
            let _ = sources_db.supers(&model, i);
        }
        let attribute_one = |&i: &usize| {
            let read = merapi_model::ReadUnit::enter(
                &model,
                sources_db.read_unit(i),
                sources_db.files[sources_db.classes()[i].file].file,
            );
            let a = merapi_check::attribute(&model, Some(&mtypes), &sources_db, i);
            drop(read);
            a.map(|a| (i, a))
        };
        let top_levels: Vec<_> = (0..count)
            .filter(|&i| {
                let class = &sources_db.classes()[i];
                !skipped[i]
                    && class.kind == merapi_check::NestKind::Top
                    && class.supported
                    && discovery
                        .as_ref()
                        .is_none_or(|only| only.contains(&sources_db.files[class.file].file))
            })
            .collect();
        let attributed = largest_first(
            &top_levels,
            |&i| u32::from(sources_db.classes()[i].node.range.len()) as usize,
            attribute_one,
        );
        drop(top_levels);
        reporter.times.mark("attribute");
        ensure_constants!(sources_db);
        if !null_annotations.is_empty() {
            for file in &sources_db.files {
                let package = file.package.as_str();
                if !package.is_empty() {
                    let _ = model.find(&format!("{package}/package-info"));
                }
            }
        }
        let mut added = FxHashSet::default();
        let mut all_enter = true;
        for (name, path) in model.requested_sources() {
            let known = known.get_or_insert_with(|| {
                files
                    .iter()
                    .map(|&f| (canonical(sources.get(f).path()), Some(f)))
                    .collect()
            });
            let key = canonical(&path);
            if let Some(entry) = known.get(&key) {
                if let Some(file) = *entry
                    && requested_keys.insert((name, file))
                {
                    requested_classes.push((name, file, path.clone()));
                }
                continue;
            }
            known.insert(key.clone(), None);
            let file = if let Some(&file) = implicit_rewritten.get(&key) {
                file
            } else {
                let archived = model.archived_source(&path).map(|bytes| {
                    let text = charset.decode_ecj(&bytes);
                    (sources.add(path.clone(), text), None)
                });
                let loaded = archived.map_or_else(
                    || load_source(sources, charset, encoding_name, lang.ecj, &path),
                    Ok,
                );
                match loaded {
                    Ok((file, unmappable)) => {
                        implicit_diagnostics.extend(unmappable);
                        file
                    }
                    Err(diagnostic) => {
                        implicit_diagnostics.push(*diagnostic);
                        continue;
                    }
                }
            };
            files.push(file);
            known.insert(key.clone(), Some(file));
            requested_keys.insert((name, file));
            requested_classes.push((name, file, path.clone()));
            if header_requests.contains(&key) && last_all_enter {
                enter_phase.insert(file);
            } else {
                all_enter = false;
            }
            added.insert(file);
        }
        if !added.is_empty() {
            last_all_enter = all_enter;
            discovery = Some(added);
            continue;
        }
        let mut fresh_bad_sources: FxHashMap<
            (merapi_model::ModuleId, merapi_span::Symbol),
            PathBuf,
        > = FxHashMap::default();
        for (name, file, path) in &requested_classes {
            if name.as_str() == "module-info" {
                continue;
            }
            let module = file_modules
                .get(file)
                .copied()
                .unwrap_or(merapi_model::ModuleId::UNNAMED);
            let defined = model
                .find_class(module, name.as_str())
                .is_some_and(|c| matches!(model.source(c), merapi_model::ClassSource::Source(_)));
            if !defined {
                fresh_bad_sources.insert((module, *name), path.clone());
            }
        }
        let bad_sources_changed = fresh_bad_sources != bad_sources;
        bad_sources = fresh_bad_sources;
        if discovery.take().is_some() || bad_sources_changed {
            continue;
        }
        if !exact_reads && rayon::current_num_threads() > 1 && model.ambiguous_enum_reads() {
            exact_reads = true;
            continue;
        }
        let mut recovered_clashes = crate::modules::recovered_module_clash_diagnostics(
            options,
            &model,
            &clash_roots,
            &clash_spanned,
            lint_javac >= 26,
        );
        let bad_source_errors: Vec<(merapi_span::Symbol, String, Diagnostic)> = requested_classes
            .iter()
            .filter(|(name, file, _)| {
                let module = file_modules
                    .get(file)
                    .copied()
                    .unwrap_or(merapi_model::ModuleId::UNNAMED);
                name.as_str() != "module-info"
                    && !model.find_class(module, name.as_str()).is_some_and(|c| {
                        matches!(model.source(c), merapi_model::ClassSource::Source(_))
                    })
            })
            .map(|(name, _, path)| {
                let shown = merapi_diag::display_path(path);
                let d = Diagnostic::error(messages::BAD_SOURCE_FILE)
                    .arg(name.as_str().rsplit('/').next().unwrap_or_default())
                    .arg(shown.clone())
                    .arg(name.as_str().replace('/', "."));
                (*name, shown, d)
            })
            .collect();
        if options.ecj.is_none() && !bad_source_errors.is_empty() {
            let mut duplicates = FxHashMap::default();
            let root_files: FxHashSet<FileId> = files[..roots].iter().copied().collect();
            let bad_names: FxHashSet<merapi_span::Symbol> =
                bad_source_errors.iter().map(|(n, _, _)| *n).collect();
            for (name, file, path) in &requested_classes {
                if !bad_names.contains(name) || !root_files.contains(file) {
                    continue;
                }
                if let Some(index) = sources_db.files.iter().position(|f| f.file == *file) {
                    duplicates.insert(
                        merapi_diag::display_path(path),
                        sources_db.reread_duplicates(index),
                    );
                }
            }
            reporter.set_reread_duplicates(duplicates);
        }
        if let Some(pending) = probe.take() {
            held_newer.extend(newer_classfiles(&model, options));
            let werror = if jdk >= 26 {
                reporter.lint.werror & merapi_check::lint::category_bit("processing") != 0
            } else {
                reporter.lint.werror_nonlint || reporter.lint.werror != 0
            };
            let unrecoverable = |d: &merapi_diag::Diagnostic| {
                jdk < 27
                    || match d.lint {
                        None | Some("text-blocks" | "preview") => true,
                        Some("incubating") => false,
                        Some(category) => !merapi_check::lint::suppressible(category),
                    }
            };
            let mut quiet = reporter.buffer.as_ref().is_none_or(|b| {
                b.iter().all(|d| {
                    d.severity != merapi_diag::Severity::Error
                        && !(werror
                            && d.severity == merapi_diag::Severity::Warning
                            && unrecoverable(d))
                })
            }) && recovered_clashes.is_empty()
                && bad_source_errors.is_empty()
                && implicit_diagnostics.len() == emitted_implicit
                && held_newer.is_empty()
                && attributed.iter().flatten().all(|(_, a)| {
                    a.diagnostics
                        .iter()
                        .chain(&a.annotate_diagnostics)
                        .chain(&a.validate_diagnostics)
                        .chain(&a.signature_diagnostics)
                        .chain(&a.receiver_diagnostics)
                        .chain(&a.find)
                        .all(|d| {
                            crate::processing::after_processing(d)
                                || (defers_lints
                                    && matches!(d.lint, Some("strictfp" | "dangling-doc-comments")))
                        })
                });
            if quiet && classfile_notes {
                let lint_options = merapi_model::ClassfileLintOptions {
                    javac: lint_javac,
                    lint: classfile_lint,
                    save_parameter_names: true,
                };
                quiet = model
                    .classfile_findings(lint_options, &mut Default::default())
                    .is_empty();
            }
            let present = if quiet {
                let units: std::collections::HashMap<
                    merapi_model::ClassId,
                    &merapi_check::ir::ClassUnit,
                > = attributed
                    .iter()
                    .flatten()
                    .flat_map(|(_, a)| a.units.iter().map(|u| (u.class, u)))
                    .collect();
                crate::present::compute(
                    &model,
                    &sources_db,
                    &units,
                    &files[..roots],
                    source_level >= 9,
                )
            } else {
                None
            };
            let mut host_files = crate::processing::Files::new(sources, &files, charset);
            match crate::processing::probe_decide(pending, present, &structure, &mut host_files) {
                crate::processing::Decision::Skip(report) => {
                    crate::processing::report_skip(report, &mut reporter);
                    reporter.times.mark("probe");
                }
                crate::processing::Decision::Host(pending) => {
                    host_pending = Some(pending);
                    restart_with_host!()
                }
            }
        }
        if let Some(trial) = trial
            && let Some(crate::processing::Held { report, round }) = trial.take()
        {
            let error = |d: &Diagnostic| d.severity == merapi_diag::Severity::Error;
            let clean = !reporter
                .buffer
                .as_ref()
                .is_some_and(|b| b.iter().any(error))
                && !implicit_diagnostics.iter().any(error)
                && recovered_clashes.is_empty()
                && bad_source_errors.is_empty()
                && attributed.iter().flatten().all(|(_, a)| {
                    !a.diagnostics
                        .iter()
                        .chain(&a.annotate_diagnostics)
                        .chain(&a.validate_diagnostics)
                        .chain(&a.signature_diagnostics)
                        .chain(&a.receiver_diagnostics)
                        .chain(&a.find)
                        .any(error)
                });
            let silent = !structure_warned
                && !reporter
                    .buffer
                    .as_ref()
                    .is_some_and(|b| b.iter().any(host_warning))
                && !implicit_diagnostics.iter().any(host_warning)
                && attributed.iter().flatten().all(|(_, a)| {
                    !a.diagnostics
                        .iter()
                        .chain(&a.annotate_diagnostics)
                        .chain(&a.validate_diagnostics)
                        .chain(&a.signature_diagnostics)
                        .chain(&a.receiver_diagnostics)
                        .chain(&a.find)
                        .any(host_warning)
                })
                && (!classfile_notes
                    || model
                        .classfile_findings(
                            merapi_model::ClassfileLintOptions {
                                javac: lint_javac,
                                lint: classfile_lint,
                                save_parameter_names: true,
                            },
                            &mut Default::default(),
                        )
                        .is_empty());
            let same = clean && silent && {
                let units: std::collections::HashMap<
                    merapi_model::ClassId,
                    &merapi_check::ir::ClassUnit,
                > = attributed
                    .iter()
                    .flatten()
                    .flat_map(|(_, a)| a.units.iter().map(|u| (u.class, u)))
                    .collect();
                crate::present::same_as_full(&model, &sources_db, &units, &files[..roots], &round)
            };
            if !same {
                trial.fail(match (clean, silent) {
                    (false, _) => "errors",
                    (_, false) => "warnings",
                    _ => "annotations",
                });
                return ExitCode::Error;
            }
            trial.settle();
            let buffer = reporter.buffer.take();
            crate::processing::emit_report(report, &mut reporter);
            if reporter.error_count() > 0
                && options.should_stop.should_stop(CompileState::Attr, true)
            {
                reporter.emit(&held_entered);
                return reporter.finish();
            }
            reporter.buffer = buffer;
        }
        reporter.emit(&implicit_diagnostics[emitted_implicit..]);
        if let Some(buffer) = &mut reporter.buffer {
            crate::modules::insert_recovered_clashes(&model, buffer, &mut recovered_clashes);
        }
        reporter.flush();
        reporter.error_count();
        let mut late_bad_sources: Vec<(merapi_span::Symbol, String, Diagnostic)> = Vec::new();
        for (name, shown, d) in bad_source_errors {
            if options.ecj.is_some() {
                reporter.emit(std::slice::from_ref(&d));
            }
            late_bad_sources.push((name, shown, d));
        }
        let types = Types::with(&model, &sources_db.syms, Some(&mtypes));
        let mut attributed: Vec<_> = attributed.into_iter().flatten().collect();
        if options.ecj.is_some() {
            attributed
                .par_iter_mut()
                .with_max_len(LARGEST_BLOCK)
                .for_each(|(_, a)| {
                    let errors: Vec<Diagnostic> = a
                        .units
                        .iter()
                        .flat_map(|u| merapi_check::transtypes::ecj_cast_errors(&types, u))
                        .collect();
                    a.diagnostics.extend(errors);
                });
        }
        if options.ecj.is_none() && jdk >= 26 {
            for (i, a) in &mut attributed {
                let member = merapi_check::order_class_annotations(
                    &sources_db,
                    *i,
                    &mut a.annotate_diagnostics,
                    &mut a.signature_diagnostics,
                );
                a.signature_diagnostics.extend(member);
            }
        }
        for (_, a) in &attributed {
            reporter.emit(&a.annotate_diagnostics);
        }
        reporter.emitter.finish_headers();
        for (_, a) in &attributed {
            reporter.emit(&a.validate_diagnostics);
        }
        let stop = |state, errors: usize| options.should_stop.should_stop(state, errors > 0);
        let mut clean = reporter.error_count() == 0;
        let wanted: Vec<bool> = attributed
            .iter()
            .map(|(_, a)| {
                let lower = |d: &Diagnostic| {
                    options.ecj.is_none() && merapi_check::find::lower_phase_error(d)
                };
                clean &= !a
                    .diagnostics
                    .iter()
                    .any(|d| d.severity == merapi_diag::Severity::Error && !lower(d));
                let wanted = options.ecj.is_some()
                    || !stop(CompileState::Flow, 1)
                    || (clean && !stop(CompileState::Flow, 0));
                clean &= !a.diagnostics.iter().any(lower);
                wanted
            })
            .collect();
        let this_escape = reporter
            .lint
            .is_enabled(merapi_check::lint::category_bit("this-escape"));
        let owning_names = options.ecj.as_ref().and_then(|c| {
            (c.get("org.eclipse.jdt.core.compiler.annotation.resourceanalysis") == "enabled").then(
                || {
                    (
                        c.get("org.eclipse.jdt.core.compiler.annotation.owning")
                            .to_string(),
                        c.get("org.eclipse.jdt.core.compiler.annotation.notowning")
                            .to_string(),
                    )
                },
            )
        });
        let ecj_flow = options
            .ecj
            .as_ref()
            .map(|c| merapi_check::ecjflow::Options {
                dead_code: c.enabled("org.eclipse.jdt.core.compiler.problem.deadCode"),
                unnecessary_else: c
                    .enabled("org.eclipse.jdt.core.compiler.problem.unnecessaryElse"),
                trivial_if: c
                    .get("org.eclipse.jdt.core.compiler.problem.deadCodeInTrivialIfStatement")
                    == "enabled",
                null: [
                    "org.eclipse.jdt.core.compiler.problem.nullReference",
                    "org.eclipse.jdt.core.compiler.problem.potentialNullReference",
                    "org.eclipse.jdt.core.compiler.problem.redundantNullCheck",
                ]
                .iter()
                .any(|k| c.enabled(k))
                    || c.get("org.eclipse.jdt.core.compiler.annotation.nullanalysis") == "enabled"
                        && c.get(
                            "org.eclipse.jdt.core.compiler.problem.pessimisticNullAnalysisForFreeTypeVariables",
                        ) != "ignore",
                asserts: c.get("org.eclipse.jdt.core.compiler.problem.includeNullInfoFromAsserts")
                    == "enabled",
                comparing_identical: c
                    .enabled("org.eclipse.jdt.core.compiler.problem.comparingIdentical"),
                empty_statement: c.enabled("org.eclipse.jdt.core.compiler.problem.emptyStatement"),
                unused_label: c.enabled("org.eclipse.jdt.core.compiler.problem.unusedLabel"),
                unused_allocation: c
                    .enabled("org.eclipse.jdt.core.compiler.problem.unusedObjectAllocation"),
                leak: [
                    "org.eclipse.jdt.core.compiler.problem.unclosedCloseable",
                    "org.eclipse.jdt.core.compiler.problem.potentiallyUnclosedCloseable",
                    "org.eclipse.jdt.core.compiler.problem.explicitlyClosedAutoCloseable",
                ]
                .iter()
                .any(|k| c.enabled(k)),
                leak_owning: owning_names.is_some(),
            });
        let mut use_index = options.ecj.is_some().then(|| {
            let errors = entered
                .diagnostics
                .iter()
                .chain(&header_diags)
                .chain(attributed.iter().flat_map(|(_, a)| {
                    a.diagnostics
                        .iter()
                        .chain(&a.annotate_diagnostics)
                        .chain(&a.validate_diagnostics)
                }))
                .filter(|d| d.severity == merapi_diag::Severity::Error && !ecj_flow_error(d))
                .filter(|d| {
                    !options.ecj.as_ref().is_some_and(|c| {
                        merapi_check::ecj_spans::only_restricted_name(
                            &sources_db,
                            d,
                            c.compliance_level(),
                        )
                    })
                })
                .filter_map(|d| {
                    merapi_check::unused::tag_position(&sources_db, d).map(|(file, pos)| {
                        (
                            file,
                            pos,
                            d.key == merapi_check::messages::TRY_RESOURCE_MAY_NOT_BE_ASSIGNED
                                || d.key == merapi_check::messages::CANT_ASSIGN_FINAL,
                        )
                    })
                })
                .chain(
                    restricted_errors
                        .iter()
                        .copied()
                        .map(|(f, p)| (f, p, false)),
                );
            let fatal_optional = options.ecj.as_ref().is_some_and(|c| {
                c.enabled("org.eclipse.jdt.core.compiler.problem.fatalOptionalError")
            });
            let tagged = entered
                .diagnostics
                .iter()
                .chain(&header_diags)
                .chain(attributed.iter().flat_map(|(_, a)| {
                    a.diagnostics
                        .iter()
                        .chain(&a.annotate_diagnostics)
                        .chain(&a.validate_diagnostics)
                }))
                .filter(|d| {
                    d.severity == merapi_diag::Severity::Error
                        && !ecj_flow_error(d)
                        && !merapi_check::unused::is_lambda_missing_return(&sources_db, d)
                        && (fatal_optional || ecj_mandatory(d))
                })
                .filter_map(|d| merapi_check::unused::tag_position(&sources_db, d))
                .chain(restricted_errors.iter().copied());
            let mut tainted = merapi_check::unused::Tainted::new(
                &sources_db,
                &model,
                errors,
                tagged,
                &broken_files,
            );
            tainted.add_body_syntax_errors(
                &sources_db,
                parsed_cache.iter().flat_map(|(file, (_, diagnostics))| {
                    diagnostics
                        .iter()
                        .filter(|d| {
                            d.severity == merapi_diag::Severity::Error
                                && merapi_syntax::breaks_the_syntax(d.key)
                                && d.key != merapi_syntax::messages::INSERT_CLOSING_SCOPE
                                && !(d.key == merapi_syntax::messages::INSERT_TO_COMPLETE
                                    && matches!(
                                        d.args.get(1).map(String::as_str),
                                        Some("Block" | "ClassBody" | "MethodBody")
                                    ))
                        })
                        .filter_map(|d| d.primary.as_ref().map(|l| (*file, l.span.range)))
                }),
            );
            tainted.add_recovery_syntax(
                &sources_db,
                parsed_cache.iter().flat_map(|(file, (_, diagnostics))| {
                    diagnostics.iter().filter_map(|d| {
                        if d.severity == merapi_diag::Severity::Error
                            && (merapi_syntax::breaks_the_syntax(d.key)
                                || d.key == merapi_syntax::messages::PREMATURE_EOF)
                        {
                            d.primary.as_ref().map(|l| {
                                (
                                    *file,
                                    l.span.range,
                                    d.key == merapi_syntax::messages::INSERT_TO_COMPLETE
                                        || d.key == merapi_syntax::messages::INSERT_CLOSING_SCOPE,
                                )
                            })
                        } else {
                            None
                        }
                    })
                }),
            );
            (merapi_check::unused::UseIndex::new(&sources_db), tainted)
        });
        let missing_default_ignored = options.ecj.as_ref().is_some_and(|c| {
            c.get("org.eclipse.jdt.core.compiler.problem.missingDefaultCase") == "ignore"
        });
        let null_env = options
            .ecj
            .as_ref()
            .filter(|c| c.get("org.eclipse.jdt.core.compiler.annotation.nullanalysis") == "enabled")
            .map(|c| {
                let list = |k: &str| -> Vec<String> {
                    let key = format!("org.eclipse.jdt.core.compiler.annotation.{k}");
                    let mut names = vec![c.get(&key).trim().to_string()];
                    names.extend(
                        c.get(&format!("{key}.secondary"))
                            .split(',')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty()),
                    );
                    names
                };
                merapi_check::ecjflow::nulls::NullEnv {
                    options: merapi_check::ecjflow::nulls::NullOptions {
                        nonnull: list("nonnull"),
                        nullable: list("nullable"),
                        nonnull_by_default: list("nonnullbydefault"),
                        syntactic_fields: c.get(
                            "org.eclipse.jdt.core.compiler.problem.syntacticNullAnalysisForFields",
                        ) == "enabled",
                        external: std::sync::Arc::new(c.external_annotations()),
                        inherit: c
                            .get("org.eclipse.jdt.core.compiler.annotation.inheritNullAnnotations")
                            == "enabled",
                        pessimistic_free_type_variables: c.get(
                            "org.eclipse.jdt.core.compiler.problem.pessimisticNullAnalysisForFreeTypeVariables",
                        ) != "ignore",
                        missing_default_ignored: c
                            .get("org.eclipse.jdt.core.compiler.problem.missingDefaultCase")
                            == "ignore",
                    },
                    units: attributed
                        .iter()
                        .flat_map(|(_, a)| a.units.iter().map(|u| (u.class, u)))
                        .collect(),
                }
            });
        let flows: Vec<Option<(Vec<Diagnostic>, Vec<Diagnostic>)>> = attributed
            .par_iter()
            .with_max_len(LARGEST_BLOCK)
            .zip(&wanted)
            .map(|((i, a), &wanted)| {
                wanted.then(|| {
                    let mut flow = merapi_check::flow_nest(
                        &a.units,
                        &types,
                        null_env.as_ref().map(|e| (&*sources_db, e)),
                        |diagnostics| {
                            shows_several(&sources_db, diagnostics)
                                .then(|| sources_db.class_node(*i))
                                .flatten()
                        },
                        sources_db.options.javac,
                        missing_default_ignored,
                    );
                    if options.ecj.is_some() {
                        merapi_check::ecj_spans::skip_unreachable(&sources_db, &mut flow);
                        for d in &mut flow {
                            merapi_check::ecj_spans::missing_return(&sources_db, d);
                        }
                        flow.retain(|d| {
                            !(d.key == merapi_check::lint_messages::POSSIBLE_FALL_THROUGH
                                && d.primary.as_ref().is_some_and(|l| {
                                    merapi_check::ecj_spans::documented_fallthrough(
                                        &sources_db,
                                        l.span.file,
                                        l.span.range.start(),
                                    )
                                }))
                        });
                    }
                    let warn = if this_escape {
                        merapi_check::this_escape(&types, &sources_db, &a.units)
                    } else {
                        Vec::new()
                    };
                    (flow, warn)
                })
            })
            .collect();
        let deferred_errors = options.ecj.is_some()
            && attributed
                .iter()
                .flat_map(|(_, a)| &a.diagnostics)
                .any(|d| d.severity == merapi_diag::Severity::Error && ecj_flow_error(d));
        let dead_code: Vec<merapi_check::ecjflow::Analysis> = match (&use_index, ecj_flow) {
            (Some((_, tainted)), Some(o))
                if null_env.is_some()
                    || deferred_errors
                    || o.dead_code
                    || o.unnecessary_else
                    || o.null
                    || o.comparing_identical
                    || o.empty_statement
                    || o.unused_label
                    || o.unused_allocation
                    || o.leak
                    || o.leak_owning
                    || ecj_analyses.any()
                    || ecj_unused_private =>
            {
                attributed
                    .par_iter()
                    .with_max_len(LARGEST_BLOCK)
                    .map(|(_, a)| {
                        merapi_check::ecjflow::analyse(
                            &sources_db,
                            &types,
                            &a.units,
                            tainted,
                            o,
                            owning_names.as_ref().map(|(o, n)| (o.as_str(), n.as_str())),
                            null_env.as_ref(),
                        )
                    })
                    .collect()
            }
            _ => vec![(Vec::new(), Vec::new()); attributed.len()],
        };
        if options.ecj.as_ref().is_some_and(|c| {
            c.enabled("org.eclipse.jdt.core.compiler.problem.undocumentedEmptyBlock")
        }) {
            reporter.emit(&merapi_check::ecjflow::undocumented_empty_blocks(
                &sources_db,
            ));
        }
        if options.ecj.as_ref().is_some_and(|c| {
            c.enabled("org.eclipse.jdt.core.compiler.problem.nonExternalizedStringLiteral")
        }) {
            reporter.emit(&merapi_check::ecj_analyses::string_literals(&sources_db));
        }
        if ecj_analyses.missing_tags.enabled {
            reporter.emit(&merapi_check::ecj_javadoc::missing_module_tags(&sources_db));
        }
        if ecj_analyses.missing_comments.enabled {
            reporter.emit(&merapi_check::ecj_javadoc::missing_module_comments(
                &sources_db,
            ));
        }
        if let Some(env) = &null_env
            && options.ecj.as_ref().is_some_and(|c| {
                c.enabled(
                    "org.eclipse.jdt.core.compiler.annotation.missingNonNullByDefaultAnnotation",
                )
            })
        {
            reporter.emit(&merapi_check::ecjflow::missing_defaults(
                &sources_db,
                &types,
                env,
            ));
        }
        drop(null_env);
        if ecj_flow.is_some_and(|o| o.empty_statement) {
            reporter.emit(&merapi_check::ecjflow::compilation_unit_empty_statements(
                &sources_db,
            ));
        }
        if let Some((_, tainted)) = &mut use_index {
            tainted.add_dead_code(dead_code.iter().flat_map(|(_, d)| d.iter().copied()));
            let all = attributed.iter().flat_map(|(_, a)| &a.diagnostics);
            let missing = all.filter(|d| merapi_check::unused::missing_instance(d));
            let live = missing.filter(|d| {
                let label = d.primary.as_ref().map(|l| l.span);
                label.is_none_or(|at| !tainted.unreachable(at.file, at.range.start()))
            });
            let abandoned: Vec<_> = live
                .flat_map(|d| merapi_check::unused::abandoned_lambdas(&sources_db, d))
                .collect();
            tainted.add_abandoned_lambdas(abandoned);
            tainted.add_flow_errors(
                &sources_db,
                flows
                    .iter()
                    .flatten()
                    .flat_map(|(flow, _)| flow)
                    .chain(
                        attributed
                            .iter()
                            .flat_map(|(_, a)| &a.diagnostics)
                            .filter(|d| {
                                d.severity == merapi_diag::Severity::Error
                                    && ecj_flow_error(d)
                                    && !merapi_check::unused::missing_instance(d)
                            }),
                    )
                    .filter(|d| d.severity == merapi_diag::Severity::Error)
                    .filter_map(|d| d.primary.as_ref())
                    .map(|l| (l.span.file, l.span.range.start())),
            );
        }
        let signature_checks = options.ecj.as_ref().map_or_else(Default::default, |c| {
            let key = |k: &str| format!("org.eclipse.jdt.core.compiler.problem.{k}");
            let flag = |k: &str| c.get(&key(k)) == "enabled";
            let docs = c.get("org.eclipse.jdt.core.compiler.doc.comment.support") == "enabled";
            merapi_check::unused::SignatureChecks {
                preserved_locals: c.get("org.eclipse.jdt.core.compiler.codegen.unusedLocal")
                    == "preserve",
                parameters: c.enabled(&key("unusedParameter")),
                implementing_parameters: flag("unusedParameterWhenImplementingAbstract"),
                overriding_parameters: flag("unusedParameterWhenOverridingConcrete"),
                documented_parameters: docs && flag("unusedParameterIncludeDocCommentReference"),
                exception_parameters: c.enabled(&key("unusedExceptionParameter")),
                type_parameters: c.enabled(&key("unusedTypeParameter")),
                thrown: c.enabled(&key("unusedDeclaredThrownException")),
                overriding_thrown: flag("unusedDeclaredThrownExceptionWhenOverriding"),
                documented_thrown: docs
                    && flag("unusedDeclaredThrownExceptionIncludeDocCommentReference"),
                exempt_thrown: flag("unusedDeclaredThrownExceptionExemptExceptionAndThrowable"),
            }
        });
        let mut ecj_warnings: Vec<Vec<Diagnostic>> = attributed
            .par_iter()
            .with_max_len(LARGEST_BLOCK)
            .map(|(_, a)| match &use_index {
                Some((index, tainted)) if ecj_unused_private => {
                    merapi_check::unused::unused_declarations(
                        &model,
                        &mtypes,
                        &sources_db,
                        index,
                        tainted,
                        &a.units,
                        &null_annotations,
                        &types,
                        signature_checks,
                    )
                }
                _ => Vec::new(),
            })
            .collect();
        let analysed: Vec<Vec<Diagnostic>> = match &use_index {
            Some((_, tainted)) if ecj_analyses.any() => {
                let uses = merapi_check::ecj_analyses::Uses::new(&sources_db, ecj_analyses, &model);
                attributed
                    .par_iter()
                    .with_max_len(LARGEST_BLOCK)
                    .map(|(_, a)| {
                        merapi_check::ecj_analyses::analyse(
                            &sources_db,
                            &types,
                            &a.units,
                            &uses,
                            tainted,
                            ecj_analyses,
                        )
                    })
                    .collect()
            }
            _ => Vec::new(),
        };
        reporter.times.mark("flow");
        let mut attributed_files = FxHashSet::default();
        let mut collected = sources_db.take_ecj_diags();
        if let Some((_, tainted)) = &use_index {
            collected.retain(|d| {
                d.primary
                    .as_ref()
                    .is_none_or(|l| !tainted.syntax_suppressed(l.span.file, l.span.range.start()))
            });
        }
        reporter.emit(&collected);
        let (indirect_resolution, indirect_analysis) = sources_db.ecj_indirect_files();
        let unit_file =
            |class_index: usize| sources_db.files[sources_db.classes()[class_index].file].file;
        let flows: Vec<Option<(Vec<Diagnostic>, Vec<Diagnostic>)>> = flows
            .into_iter()
            .zip(&attributed)
            .map(|(flow, (i, _))| {
                if indirect_resolution.contains(&unit_file(*i)) {
                    flow.map(|(_, w)| (Vec::new(), w))
                } else {
                    flow
                }
            })
            .collect();
        for (warnings, found) in ecj_warnings.iter_mut().zip(analysed) {
            warnings.extend(found);
        }
        let ecj_warnings: Vec<Vec<Diagnostic>> = ecj_warnings
            .into_iter()
            .zip(dead_code)
            .zip(&attributed)
            .map(|((w, (d, _)), (i, _))| {
                let file = unit_file(*i);
                if indirect_resolution.contains(&file) {
                    return Vec::new();
                }
                let (locals, mut w): (Vec<Diagnostic>, Vec<Diagnostic>) =
                    w.into_iter().partition(|x| {
                        x.key == merapi_check::ecj_messages::UNUSED_LOCAL
                            || x.key == merapi_check::ecj_messages::UNUSED_LAMBDA_PARAMETER
                    });
                w.extend(d);
                if !indirect_analysis.contains(&file) {
                    w.extend(locals);
                }
                w
            })
            .collect();
        let classfile_options = merapi_model::ClassfileLintOptions {
            javac: lint_javac,
            lint: classfile_lint,
            save_parameter_names: found || options.flags.iter().any(|f| f == "-parameters"),
        };
        let mut classfile_state = merapi_model::ClassfileWalkState::default();
        let (early_classfile, late_classfile): (Vec<_>, Vec<_>) = if classfile_notes {
            classfile_warnings(&model, sources, classfile_options, &mut classfile_state)
        } else {
            Vec::new()
        }
        .into_iter()
        .partition(|(k, _)| *k != u64::MAX);
        let mut early_classfile = early_classfile;
        held_newer.extend(newer_classfiles(&model, options));
        let (newer, late_newer): (Vec<_>, Vec<_>) =
            held_newer.into_iter().partition(|(k, _)| *k != u64::MAX);
        if !newer.is_empty() {
            early_classfile.extend(newer);
            early_classfile.sort_by_key(|(k, _)| *k);
        }
        let mut ecj_error_files = reporter.ecj_error_files();
        if options.ecj.is_some() {
            for (((class_index, a), flow), ecj_diags) in
                attributed.iter().zip(&flows).zip(&ecj_warnings)
            {
                let tainted = use_index.as_ref().map(|(_, tainted)| tainted);
                let has_error = a
                    .annotate_diagnostics
                    .iter()
                    .chain(&a.validate_diagnostics)
                    .chain(ecj_diags)
                    .any(|d| reporter.ecj_reports_error(d))
                    || a.diagnostics.iter().any(|d| {
                        tainted.is_none_or(|t| ecj_attribution_shown(t, &sources_db, d))
                            && reporter.ecj_reports_error(d)
                    })
                    || flow.iter().flat_map(|(f, w)| f.iter().chain(w)).any(|d| {
                        tainted.is_none_or(|t| ecj_flow_shown(t, &sources_db, d))
                            && reporter.ecj_reports_error(d)
                    });
                if has_error {
                    ecj_error_files
                        .insert(sources_db.files[sources_db.classes()[*class_index].file].file);
                }
            }
        }
        let mut results: Vec<_> = attributed
            .into_iter()
            .zip(flows)
            .zip(ecj_warnings)
            .map(Some)
            .collect();
        let mut schedule = if options.ecj.is_none() {
            let classes: Vec<usize> = results
                .iter()
                .map(|r| r.as_ref().map_or(usize::MAX, |(((i, _), _), _)| *i))
                .collect();
            Schedule::new(&model, &sources_db, &classes)
        } else {
            Schedule::in_order(&model, &sources_db, results.len())
        };
        let debug = debug_info(options);
        let opts = CodegenOptions {
            major_version,
            parameters: options.flags.iter().any(|f| f == "-parameters"),
            lines: debug.lines,
            vars: debug.vars,
            source: debug.source,
            value_classes: lang.value_classes(),
            string_concat_inline: options.string_concat_inline,
            ecj: options.ecj.is_some(),
            javac: jdk,
            separate_names: false,
        };
        let probe_enclosing = options.ecj.is_none()
            && sources_db
                .probe_binary_dependencies
                .load(std::sync::atomic::Ordering::Relaxed);
        let silent = !reporter.holds_warnings()
            && deferred_lints.is_empty()
            && held_entered.is_empty()
            && results.iter().flatten().all(|(((_, a), flow), _)| {
                let flow = flow.iter().flat_map(|(flow, warn)| flow.iter().chain(warn));
                !a.diagnostics
                    .iter()
                    .chain(&a.annotate_diagnostics)
                    .chain(&a.validate_diagnostics)
                    .chain(&a.signature_diagnostics)
                    .chain(flow)
                    .any(|d| is_shown(&sources_db, d))
            });
        let mut lowered: Vec<Vec<Diagnostic>> = vec![Vec::new(); results.len()];
        let pending_bad = late_bad_sources.len();
        if options.ecj.is_none() {
            for &k in &schedule.envs {
                if let Some(Some((((_, a), _), _))) = results.get_mut(k) {
                    held_entered.extend(a.signature_diagnostics.extract_if(.., |d| is_entered(d)));
                }
            }
            reporter.emit(&merapi_check::sort_entered(
                &model,
                &sources_db,
                held_entered,
            ));
        }
        let file_classes = std::cell::OnceCell::<Vec<Vec<usize>>>::new();
        let mut generated_units: Vec<(usize, Vec<merapi_check::ir::ClassUnit>)> = Vec::new();
        let mut paused: FxHashMap<usize, Vec<(usize, Vec<Diagnostic>)>> = FxHashMap::default();
        let verbose_policy = options.ecj.is_none()
            && options.flags.iter().any(|f| {
                f == "-XDverboseCompilePolicy" || f.starts_with("-XDverboseCompilePolicy=")
            });
        let mut policy = schedule.policy_steps(options, verbose_policy);
        loop {
            let (k, attr_part) = if let Some(steps) = &mut policy {
                let Some((k, state, boundary)) = steps.next() else {
                    break;
                };
                let errors = reporter.error_count() + pending_bad;
                if boundary && stop(CompileState::Attr, errors) {
                    break;
                }
                let Some((((i, a), flow), _)) = results[k].as_mut() else {
                    continue;
                };
                let class = &sources_db.classes()[*i];
                if state != CompileState::Attr && stop(state, errors) {
                    continue;
                }
                if verbose_policy
                    && state != CompileState::Generate
                    && (state != CompileState::Warn || jdk >= 25)
                {
                    let phase = match state {
                        CompileState::Attr => "attribute",
                        CompileState::Flow => "flow",
                        CompileState::Warn => "warn",
                        CompileState::TransTypes => "desugar",
                        _ => unreachable!(),
                    };
                    let _ = writeln!(
                        reporter.out.stderr,
                        "[{phase} {}]",
                        sources_db.canonical_name(&model, class.id)
                    );
                }
                match state {
                    CompileState::Attr => (k, true),
                    CompileState::Flow => {
                        if let Some((flow, _)) = flow {
                            reporter.emit(flow);
                            if !stop(CompileState::Flow, reporter.error_count() + pending_bad) {
                                reporter.emit(&a.find);
                            }
                        }
                        continue;
                    }
                    CompileState::Warn => {
                        if let Some((_, warn)) = flow {
                            reporter.emit(warn);
                        }
                        continue;
                    }
                    CompileState::TransTypes => {
                        reporter.emit(&std::mem::take(&mut lowered[k]));
                        continue;
                    }
                    CompileState::Generate => {
                        *flow = None;
                        if verbose_policy {
                            let mut emitted: Vec<_> = a.units.iter().collect();
                            emitted.sort_by_key(|u| {
                                sources_db
                                    .class_index(u.class)
                                    .map(|index| sources_db.classes()[index].node.range.end())
                            });
                            for unit in emitted {
                                let name = match sources_db
                                    .class_index(unit.class)
                                    .map(|i| &sources_db.classes()[i])
                                {
                                    Some(c) if c.kind == merapi_check::NestKind::Anonymous => {
                                        format!(
                                            "<anonymous {}>",
                                            unit.name.as_str().replace('/', ".")
                                        )
                                    }
                                    Some(c) if c.kind == merapi_check::NestKind::Local => {
                                        c.simple_name.to_string()
                                    }
                                    _ => sources_db.canonical_name(&model, unit.class),
                                };
                                let _ = writeln!(reporter.out.stderr, "[generate code {name}]");
                            }
                        }
                        (k, false)
                    }
                    _ => unreachable!(),
                }
            } else if let Some(step) = schedule.next(|| {
                silent
                    || stop(
                        CompileState::TransTypes,
                        reporter.error_count() + pending_bad,
                    )
            }) {
                step
            } else {
                break;
            };
            if !attr_part {
                let Some((((i, a), flow), ecj)) = results[k].take() else {
                    continue;
                };
                if let Some(node) = sources_db.class_node(i) {
                    let file = sources_db.files[sources_db.classes()[i].file].file;
                    reporter.attributed(file, node.text_range());
                }
                let mut lower = std::mem::take(&mut lowered[k]);
                if (options.ecj.is_some()
                    || !stop(CompileState::Flow, reporter.error_count() + pending_bad))
                    && let Some((flow, warn)) = flow
                {
                    if options.ecj.is_none() {
                        let mut rest = Vec::with_capacity(lower.len());
                        for d in lower {
                            if d.lower && d.key == merapi_check::messages::CANT_ACCESS_MISSING_OUTER
                            {
                                reporter.emit(&[d]);
                            } else {
                                rest.push(d);
                            }
                        }
                        lower = rest;
                    }
                    if let Some((_, tainted)) = &use_index {
                        let kept: Vec<Diagnostic> = flow
                            .into_iter()
                            .filter(|d| ecj_flow_shown(tainted, &sources_db, d))
                            .collect();
                        reporter.emit(&merapi_check::ecj_spans::adjust(&sources_db, &kept));
                    } else {
                        reporter.emit(&flow);
                    }
                    if !stop(CompileState::Flow, reporter.error_count() + pending_bad) {
                        let find: Vec<Diagnostic> = a
                            .find
                            .into_iter()
                            .filter(|d| {
                                d.primary.as_ref().is_none_or(|l| {
                                    use_index.as_ref().is_none_or(|(_, tainted)| {
                                        !tainted
                                            .syntax_suppressed(l.span.file, l.span.range.start())
                                    })
                                })
                            })
                            .collect();
                        reporter.emit(&find);
                    }
                    if jdk < 25 || !stop(CompileState::Warn, reporter.error_count() + pending_bad) {
                        reporter.emit(&warn);
                    }
                }
                if !stop(
                    CompileState::TransTypes,
                    reporter.error_count() + pending_bad,
                ) {
                    reporter.emit(&lower);
                }
                reporter.emit(&ecj);
                let push_todo = if options.ecj.is_some() {
                    options.ecj.as_ref().is_some_and(|c| c.proceed_on_error)
                        || !ecj_error_files
                            .contains(&sources_db.files[sources_db.classes()[i].file].file)
                } else {
                    (reporter.error_count() + pending_bad) == 0
                };
                if push_todo && !stop(CompileState::Generate, 0) {
                    let units: Vec<merapi_check::ir::ClassUnit> = a
                        .units
                        .into_iter()
                        .filter(|unit| {
                            !(implicit_none && implicit.contains(&unit.file))
                                && (!unit.name.as_str().ends_with("/package-info")
                                    || needs_package_info(&model, unit, options.pkginfo))
                        })
                        .collect();
                    let mut generated: Vec<&merapi_check::ir::ClassUnit> = Vec::new();
                    if probe_enclosing {
                        generated = units.iter().collect();
                        generated.sort_by_key(|u| {
                            sources_db
                                .class_index(u.class)
                                .and_then(|i| sources_db.class_node(i))
                                .map_or(u32::MAX, |n| u32::from(n.text_range().end()))
                        });
                    }
                    for unit in generated {
                        let failed = reporter.missing_outers().clone();
                        if let Some(((owners, completed), at)) =
                            merapi_codegen::missing_enclosing_class(
                                &types,
                                unit,
                                &sources.get(unit.file),
                                &opts,
                                &failed,
                                (reporter.error_count() + pending_bad) > 0,
                            )
                        {
                            reporter.emit(
                                &merapi_check::missing_outer_access(
                                    &owners,
                                    completed,
                                    merapi_span::Span::new(
                                        unit.file,
                                        merapi_span::TextRange::empty(at.unwrap_or(unit.decl_pos)),
                                    ),
                                )
                                .into_iter()
                                .collect::<Vec<_>>(),
                            );
                        }
                    }
                    generated_units.push((schedule.positions[k], units));
                }
                continue;
            }
            let Some((((i, a), flow), ecj)) = results[k].as_mut() else {
                continue;
            };
            let i = *i;
            let mut attributed_diagnostics = std::mem::take(&mut a.diagnostics);
            if options.ecj.is_some() && !attributed_diagnostics.is_empty() {
                let unsafe_spans: Vec<_> = flow
                    .iter()
                    .flat_map(|(flow, warn)| flow.iter().chain(warn))
                    .chain(ecj.iter())
                    .filter(|d| d.key.code == merapi_check::ecj_messages::UNSAFE_NULLNESS_CAST.code)
                    .filter_map(|d| d.primary.as_ref().map(|l| (l.span.file, l.span.range)))
                    .collect();
                if !unsafe_spans.is_empty() {
                    attributed_diagnostics.retain(|d| {
                        !(d.cast_mismatch_guards
                            && d.key.code == merapi_check::ecj_messages::UNNECESSARY_CAST.code
                            && d.primary.as_ref().is_some_and(|l| {
                                unsafe_spans.contains(&(l.span.file, l.span.range))
                            }))
                    });
                }
            }
            if let Some(mut parts) = paused.remove(&k) {
                if let Some((_, part)) = parts.pop() {
                    attributed_diagnostics = part;
                }
                if let Some((superclass, _)) = parts.last() {
                    schedule.pause(k, *superclass);
                    paused.insert(k, parts);
                }
            } else if policy.is_none()
                && options.ecj.is_none()
                && !silent
                && (schedule.awaits_superclass(k)
                    || shows_several(&sources_db, &attributed_diagnostics))
            {
                let classes = sources_db.classes();
                let by_file = file_classes.get_or_init(|| {
                    let mut by_file = vec![Vec::new(); sources_db.files.len()];
                    for (c, class) in classes.iter().enumerate() {
                        by_file[class.file].push(c);
                    }
                    by_file
                });
                let (mut sorted, pauses) = merapi_check::sort_attribution(
                    &model,
                    &sources_db,
                    i,
                    &by_file[classes[i].file],
                    attributed_diagnostics,
                    |class| schedule.is_unattributed(class) && !schedule.returns_to(class, k),
                );
                let mut parts: Vec<(usize, Vec<Diagnostic>)> = Vec::new();
                for (at, superclass) in pauses.into_iter().rev() {
                    parts.push((superclass, sorted.split_off(at)));
                }
                if let Some((superclass, _)) = parts.last() {
                    schedule.pause(k, *superclass);
                    paused.insert(k, parts);
                }
                attributed_diagnostics = sorted;
            }
            if !a.signature_diagnostics.is_empty() {
                let mut signature = std::mem::take(&mut a.signature_diagnostics);
                signature.append(&mut attributed_diagnostics);
                attributed_diagnostics = signature;
            }
            if !deferred_lints.is_empty()
                && let Some(node) = sources_db.class_node(i)
            {
                let file = sources_db.files[sources_db.classes()[i].file].file;
                let range = node.text_range();
                let (mine, rest): (Vec<Diagnostic>, Vec<Diagnostic>) =
                    std::mem::take(&mut deferred_lints)
                        .into_iter()
                        .partition(|d| {
                            let label = d.secondary.first().or(d.primary.as_ref());
                            label.is_some_and(|l| {
                                let at = l.span.range.start();
                                l.span.file == file && (at == range.start() || range.contains(at))
                            })
                        });
                deferred_lints = rest;
                reporter.emit(&mine);
            }
            let (lower, diagnostics): (Vec<Diagnostic>, Vec<Diagnostic>) = if options.ecj.is_some()
            {
                (Vec::new(), attributed_diagnostics)
            } else {
                attributed_diagnostics
                    .into_iter()
                    .partition(merapi_check::find::lower_phase_error)
            };
            lowered[k].extend(lower);
            if let Some((_, tainted)) = &use_index {
                let kept: Vec<Diagnostic> = diagnostics
                    .iter()
                    .filter(|d| ecj_attribution_shown(tainted, &sources_db, d))
                    .cloned()
                    .collect();
                reporter.emit(&merapi_check::ecj_spans::adjust(&sources_db, &kept));
            } else if !early_classfile.is_empty() {
                let package_info =
                    sources_db.classes()[i].node.kind == merapi_syntax::SyntaxKind::PACKAGE_DECL;
                reporter.emit(&merge_classfile(
                    &diagnostics,
                    &mut early_classfile,
                    sources_db.read_unit(i),
                    package_info,
                ));
            } else {
                reporter.emit(&diagnostics);
            }
            if sources_db.class_node(i).is_some() {
                attributed_files.insert(sources_db.files[sources_db.classes()[i].file].file);
            }
        }
        let scheduled_errors = if policy.is_some() && !generated_units.is_empty() {
            reporter.error_count()
        } else {
            0
        };
        drop(results);
        drop(schedule);
        drop(lowered);
        generated_units.sort_by_key(|(position, _)| *position);
        let mut todo = Vec::with_capacity(generated_units.iter().map(|(_, u)| u.len()).sum());
        for (_, units) in generated_units {
            todo.extend(units);
        }
        if let Some((_, tainted)) = use_index.as_ref().filter(|_| deferred_errors) {
            merapi_check::dead_code::remove_dead_code(&mut todo, &|file, pos| {
                tainted.unreachable(file, pos)
            });
        }
        if options.ecj.is_some() {
            let reported = reporter.ecj_error_files();
            let mut silent_files = ecj_error_files.difference(&reported);
            if reporter.error_count() == 0
                && let Some(file) = silent_files.next()
            {
                let index = sources_db.files.iter().position(|f| f.file == *file);
                let mut classes = sources_db.classes().iter();
                let class = classes.find(|c| Some(c.file) == index);
                let name = class.map_or_else(String::new, |c| {
                    model.class_name(c.id).as_str().replace('/', ".")
                });
                reporter.emit(&[Diagnostic::error(messages::CODEGEN_FAILED)
                    .arg(name)
                    .arg("an error was found but not reported".to_string())]);
            }
        }
        if ecj_unused_private && let Some((index, tainted)) = &use_index {
            for file_index in 0..sources_db.files.len() {
                if attributed_files.contains(&sources_db.files[file_index].file) {
                    reporter.emit(&merapi_check::unused::unused_imports(
                        &model,
                        &sources_db,
                        index,
                        tainted,
                        file_index,
                        options.ecj.as_ref().is_some_and(|c| {
                            c.get("org.eclipse.jdt.core.compiler.doc.comment.support") == "enabled"
                        }),
                    ));
                }
            }
        }
        drop(use_index);
        for (name, shown, d) in late_bad_sources {
            if options.ecj.is_some() {
                let qualified = name.as_str().replace('/', ".");
                let (package, simple) = name
                    .as_str()
                    .rsplit_once('/')
                    .unwrap_or(("", name.as_str()));
                let in_context = |file: FileId| {
                    sources_db
                        .files
                        .iter()
                        .position(|f| f.file == file)
                        .is_some_and(|i| {
                            sources_db.files[i].package.as_str() == package
                                || sources_db
                                    .scope(&model, i)
                                    .on_demand
                                    .iter()
                                    .any(|p| p.as_str() == package)
                        })
                };
                if reporter.ecj_mentions_type(&qualified, simple, in_context) {
                    reporter.ecj_retract(&d);
                }
            } else if !reporter.reported_bad_class(&shown) {
                reporter.emit_reread_duplicates(&shown);
                reporter.emit(&[d]);
            }
        }
        let leftovers: Vec<Diagnostic> = std::mem::take(&mut deferred_lints)
            .into_iter()
            .filter(|d| {
                d.primary
                    .as_ref()
                    .is_some_and(|l| attributed_files.contains(&l.span.file))
            })
            .collect();
        reporter.emit(&leftovers);
        let (unmerged, early_classfile): (Vec<_>, Vec<_>) = std::mem::take(&mut early_classfile)
            .into_iter()
            .partition(|(_, d)| d.key == messages::BIG_MAJOR_VERSION);
        let late_newer: Vec<Diagnostic> = unmerged
            .into_iter()
            .chain(late_newer)
            .map(|(_, d)| d)
            .collect();
        reporter.emit(&late_newer);
        reporter.emit(&preview_classfiles(&model, options, &reporter));
        reporter.emit(&invalid_utf8_warnings(&model));
        if classfile_notes {
            let late: Vec<Diagnostic> = early_classfile
                .into_iter()
                .chain(late_classfile)
                .chain(classfile_warnings(
                    &model,
                    sources,
                    classfile_options,
                    &mut classfile_state,
                ))
                .map(|(_, d)| d)
                .collect();
            reporter.emit(&late);
        }
        reporter.drain_late();
        reporter.emit(&recovered_clashes);
        if options.ecj.as_ref().is_some_and(|c| c.proceed_on_error) {
            let problems: Vec<_> = reporter
                .ecj_buffered_errors()
                .into_iter()
                .enumerate()
                .filter_map(|(seq, (d, mandatory))| {
                    merapi_check::problem::problem_from(&d, mandatory, seq)
                })
                .collect();
            let fatal_optional = options.ecj.as_ref().is_some_and(|c| {
                c.get("org.eclipse.jdt.core.compiler.problem.fatalOptionalError")
                    == crate::ecj::ENABLED
            });
            merapi_check::problem::stub_units(
                &sources_db,
                &model,
                &mut todo,
                &problems,
                fatal_optional,
            );
        }
        if (reporter.error_count() > scheduled_errors && options.ecj.is_none())
            || reporter.late_failed()
        {
            reporter.times.mark("report");
            reporter.emit(&drain_newer(&model, options));
            return reporter.finish();
        }
        reporter.times.mark("report");
        let erasure_errors: Vec<Vec<merapi_diag::Diagnostic>> = todo
            .par_iter_mut()
            .with_max_len(LARGEST_BLOCK)
            .map(|unit| {
                let diags = merapi_check::translate_class(&types, unit, jdk);
                merapi_check::transpatterns::trans_patterns(&types, unit, major_version, jdk);
                diags
            })
            .collect();
        if options.ecj.is_none() {
            if erasure_errors.iter().any(|diags| !diags.is_empty()) {
                reporter.emit(&first_class_errors(&model, &todo, erasure_errors));
            }
            for u in todo.iter().filter(|u| u.preview) {
                reporter.uses_preview(u.file);
            }
            if reporter.error_count() > scheduled_errors {
                reporter.emit(&drain_newer(&model, options));
                return reporter.finish();
            }
        }
        reporter.flush();
        for u in todo.iter().filter(|u| u.preview) {
            reporter.uses_preview(u.file);
        }
        for u in todo.iter_mut() {
            u.preview = reporter.preview_files.contains(&u.file);
        }
        let mut nests: Vec<Vec<merapi_check::ir::ClassUnit>> = Vec::new();
        let mut nest_of: FxHashMap<merapi_model::ClassId, usize> = FxHashMap::default();
        for unit in todo {
            let key = unit.nest.host.unwrap_or(unit.class);
            let slot = *nest_of.entry(key).or_insert_with(|| {
                nests.push(Vec::new());
                nests.len() - 1
            });
            nests[slot].push(unit);
        }
        let optimize_outer = hidden_bool(options, "optimizeOuterThis");
        let null_check_outer = hidden_bool(options, "nullCheckOuterThis");
        nests
            .par_iter_mut()
            .with_max_len(LARGEST_BLOCK)
            .for_each(|units| {
                merapi_check::lower_nest(
                    &model,
                    units,
                    major_version,
                    jdk,
                    options.ecj.is_some(),
                    optimize_outer,
                    null_check_outer,
                )
            });
        let renumbered = merapi_check::class_order::final_names(&model, &sources_db);
        let debug = debug_info(options);
        let dedupe = options.ecj.is_none() && !debug.lines && !debug.vars;
        let verbose_dedup = hidden_set(options, "debug.dumpLambdaToMethodDeduplication");
        let verbose_deser =
            jdk >= 27 && hidden_set(options, "debug.dumpLambdaDeserializationStats");
        let lambda_flags = merapi_check::lambda_to_method::LambdaFlags {
            dedupe,
            verbose_dedup,
            verbose_deser,
        };
        let lambda_notes: Vec<Diagnostic> = nests
            .par_iter_mut()
            .with_max_len(LARGEST_BLOCK)
            .map(|units| {
                let mut owned = Vec::new();
                let mut notes = Vec::new();
                for unit in units.iter_mut() {
                    let (found, unit_notes) = merapi_check::lambda_to_method::lambda_to_method(
                        &types,
                        unit,
                        major_version,
                        jdk,
                        options.ecj.is_some(),
                        lambda_flags,
                        renumbered.get(&unit.file),
                    );
                    owned.extend(found);
                    notes.extend(unit_notes);
                }
                for (class, name, descriptor) in owned {
                    if let Some((_, method @ None)) = units
                        .iter_mut()
                        .find(|u| u.class == class)
                        .and_then(|u| u.nest.enclosing_method.as_mut())
                    {
                        *method = Some((name, descriptor));
                    }
                }
                merapi_check::order_switch_maps(&model, units, jdk);
                notes
            })
            .collect::<Vec<_>>()
            .into_iter()
            .flatten()
            .collect();
        reporter.emit(&lambda_notes);
        nests
            .par_iter_mut()
            .with_max_len(LARGEST_BLOCK)
            .for_each(|units| merapi_check::private_access(&model, units, major_version, jdk));
        merapi_check::init_return::place_returns(
            &mut nests,
            &sources_db,
            &model,
            jdk,
            options.ecj.is_some(),
        );
        let mut todo = Vec::with_capacity(nests.iter().map(Vec::len).sum());
        for units in nests {
            todo.extend(units);
        }
        if options.ecj.is_none() {
            let conflicts = merapi_check::lower::synthetic_conflicts(&types, &todo);
            if !conflicts.is_empty() {
                reporter.emit(&conflicts);
                reporter.emit(&drain_newer(&model, options));
                return reporter.finish();
            }
        }
        reporter.times.mark("lower");
        if let Some(dir) = header_dir(options) {
            let native = model.find("java/lang/annotation/Native");
            let check_all = options.flags.iter().any(|f| f == "-XDjavah:full");
            let all: Vec<&merapi_check::ir::ClassUnit> = todo.iter().collect();
            let mut written_names: FxHashMap<PathBuf, String> = FxHashMap::default();
            let mut collided = FxHashSet::default();
            for unit in &todo {
                if !crate::headers::needs_header(&model, unit, &all, native, check_all) {
                    continue;
                }
                let dir = match output_modules.get(&unit.file) {
                    Some(module) => dir.join(module),
                    None => dir.clone(),
                };
                let name = crate::headers::file_name(&model, unit);
                let path = dir.join(&name);
                let class_name = unit.name.as_str().replace('/', ".");
                if let Some(previous) = written_names.insert(path.clone(), class_name.clone()) {
                    let at = merapi_span::Span::new(
                        unit.file,
                        merapi_span::TextRange::empty(unit.decl_pos),
                    );
                    let simple = class_name
                        .rsplit('.')
                        .next()
                        .unwrap_or_default()
                        .to_string();
                    reporter.emit(&[Diagnostic::error(messages::NATIVE_HEADER_COLLISION)
                        .arg(simple)
                        .arg(previous)
                        .arg(class_name)
                        .arg(name)
                        .at(at)]);
                    collided.insert(unit.class);
                    continue;
                }
                let text = crate::headers::header(&model, unit, &all);
                let written = std::fs::create_dir_all(&dir).and_then(|_| {
                    std::fs::write(&path, merapi_diag::platform_lines(&text).as_bytes())
                });
                if let Err(e) = written {
                    reporter.emit(&[Diagnostic::error(messages::CANT_WRITE)
                        .arg(merapi_diag::display_path(&path))
                        .arg(e.to_string())]);
                }
            }
            todo.retain(|u| !collided.contains(&u.class));
        }
        let output_dir = options.output_dir.clone();
        let no_output = options.ecj.as_ref().is_some_and(|ecj| {
            (ecj.no_output() && !ecj.has_module_source_path())
                || (ecj.has_module_source_path() && ecj.destination.is_none())
        });
        if options.ecj.as_ref().is_some_and(|c| c.verbose) {
            let events = crate::ecj::session::events(&sources_db, &model);
            reporter.session.events = Some(events);
        }
        let created_dirs: std::sync::Mutex<FxHashSet<PathBuf>> =
            std::sync::Mutex::new(FxHashSet::default());
        let write = |path: &Path, bytes: Vec<u8>| {
            if let Some(parent) = path.parent() {
                let known = created_dirs.lock().is_ok_and(|dirs| dirs.contains(parent));
                if !known
                    && std::fs::create_dir_all(parent).is_ok()
                    && let Ok(mut dirs) = created_dirs.lock()
                {
                    dirs.insert(parent.to_path_buf());
                }
            }
            let written = std::fs::write(path, bytes);
            model.note_written(path);
            written
        };
        let separated = CodegenOptions {
            separate_names: true,
            ..opts
        };
        let destinations: FxHashMap<FileId, &str> = match &options.ecj {
            Some(config) if config.has_destinations() => {
                let explicit: FxHashMap<FileId, &Option<String>> =
                    files.iter().copied().zip(&config.destinations).collect();
                todo.iter()
                    .filter_map(|unit| {
                        let destination = match explicit.get(&unit.file) {
                            Some(destination) => destination.as_deref()?,
                            None => {
                                let source = sources.get(unit.file);
                                let name = unit.name.as_str();
                                let package = name.rsplit_once('/').map_or("", |(p, _)| p);
                                let (index, _) = model.source_entry(source.path(), package)?;
                                config.search_path.get(index)?.destination.as_deref()?
                            }
                        };
                        Some((unit.file, destination))
                    })
                    .collect()
            }
            _ => FxHashMap::default(),
        };
        for (&file, &destination) in &destinations {
            let destination = Some(destination.to_string());
            reporter.session.outputs.insert(file, destination);
        }
        let patch_only_files: FxHashSet<FileId> = if patch_only_dirs.is_empty() {
            FxHashSet::default()
        } else {
            todo.iter()
                .filter(|unit| {
                    implicit.contains(&unit.file)
                        && unit.name.as_str() != "module-info"
                        && patch_only_dirs
                            .iter()
                            .any(|dir| absolute(sources.get(unit.file).path()).starts_with(dir))
                })
                .map(|unit| unit.file)
                .collect()
        };
        let mut results: Vec<_> = todo
            .par_iter()
            .with_max_len(LARGEST_BLOCK)
            .map(|unit| {
                let source = sources.get(unit.file);
                let names = renumbered.get(&unit.file);
                let opts = names.map_or(&opts, |_| &separated);
                let bytes =
                    merapi_codegen::generate(&types, unit, &source, opts).map_err(|failure| {
                        crate::generation::errors(unit, failure, options.ecj.is_some())
                    });
                let name = names.and_then(|n| n.get(&unit.name)).copied();
                let name = name.unwrap_or(unit.name);
                let destination = destinations.get(&unit.file).copied();
                let no_output = destination.map_or(no_output, |d| d == "none");
                let output_dir = destination.map(Path::new).or(output_dir.as_deref());
                let path = match output_dir {
                    Some(dir) => match output_modules.get(&unit.file) {
                        Some(module) => dir.join(module).join(format!("{name}.class")),
                        None => dir.join(format!("{name}.class")),
                    },
                    None if options.ecj.is_none()
                        && merapi_span::archived::split(source.path()).is_some() =>
                    {
                        Path::new(".").join(format!(
                            "{}.class",
                            name.as_str().rsplit('/').next().unwrap_or_default()
                        ))
                    }
                    None => source
                        .path()
                        .parent()
                        .filter(|parent| options.ecj.is_none() || parent.is_dir())
                        .unwrap_or(Path::new("."))
                        .join(format!(
                            "{}.class",
                            name.as_str().rsplit('/').next().unwrap_or_default()
                        )),
                };
                let patch_only = patch_only_files.contains(&unit.file);
                let written = bytes.map(|bytes| {
                    let bytes = match names {
                        Some(names) => crate::generation::renamed(bytes, names),
                        None => bytes,
                    };
                    if no_output || patch_only {
                        return Ok(None);
                    }
                    if intercepted.as_ref().is_some_and(|o| o.intercepts(&bytes)) {
                        return Ok(Some(bytes));
                    }
                    if options.ecj.is_none()
                        && options.modules.module.is_some()
                        && options.sources.is_empty()
                        && path.exists()
                        && let (Ok(source_meta), Ok(output_meta)) =
                            (std::fs::metadata(source.path()), std::fs::metadata(&path))
                        && let (Ok(source_time), Ok(output_time)) =
                            (source_meta.modified(), output_meta.modified())
                        && source_time <= output_time
                    {
                        return Ok(None);
                    }
                    write(&path, bytes).map(|()| None)
                });
                (name, path, written)
            })
            .collect();
        if options.ecj.is_none() && results.iter().any(|(_, _, result)| result.is_err()) {
            results = crate::generation::stop_at_errors(&model, &todo, results, !no_output);
        }
        let mut reported: FxHashMap<usize, Vec<Diagnostic>> = FxHashMap::default();
        if let Some(outputs) = &intercepted {
            let (held, classes): (Vec<usize>, Vec<_>) = results
                .iter_mut()
                .enumerate()
                .filter_map(|(i, (name, _, result))| {
                    let bytes = result.as_mut().ok()?.as_mut().ok()?.take()?;
                    Some((i, (name.as_str().to_string(), bytes)))
                })
                .unzip();
            if !held.is_empty() {
                let mut known = crate::processing::Files::new(sources, &files, charset);
                match outputs.intercept(classes) {
                    Ok(answers) => {
                        for (i, answer) in held.into_iter().zip(answers) {
                            let (_, path, result) = &mut results[i];
                            *result = Ok(answer
                                .written
                                .map_err(std::io::Error::other)
                                .and_then(|bytes| write(path, bytes))
                                .map(|()| None));
                            reported.insert(
                                i,
                                crate::processing::intercepted(&answer.diagnostics, &mut known),
                            );
                        }
                    }
                    Err(error) => {
                        for i in held {
                            results[i].2 = Ok(Err(std::io::Error::other(error.to_string())));
                        }
                    }
                }
            }
        }
        let clash = reporter
            .lint
            .is_enabled(merapi_check::lint::category_bit("output-file-clash"));
        let dump_flags = debug_dump_modifiers(options);
        let mut dumps: Option<Vec<Option<String>>> = dump_flags.map(|_| vec![None; todo.len()]);
        let mut written_paths = FxHashSet::default();
        for (i, (name, path, result)) in results.into_iter().enumerate() {
            if let Some(diagnostics) = reported.remove(&i) {
                reporter.emit(&diagnostics);
            }
            match result {
                Ok(Ok(written)) => {
                    if let (Some(flags), Some(dumps)) = (dump_flags, dumps.as_mut()) {
                        let dump = match &written {
                            Some(bytes) => merapi_codegen::dump_modifiers(bytes, flags, jdk),
                            None => std::fs::read(&path)
                                .map(|bytes| merapi_codegen::dump_modifiers(&bytes, flags, jdk))
                                .unwrap_or_default(),
                        };
                        dumps[i] = Some(dump);
                    }
                    let file = todo[i].file;
                    let destination = destinations.get(&file);
                    if options.ecj.is_some() && !destination.map_or(no_output, |d| *d == "none") {
                        reporter.session.written.push(crate::ecj::session::Written {
                            file,
                            name: name.as_str().to_string(),
                            path: path.clone(),
                        });
                    }
                    if clash
                        && let Ok(real) = std::fs::canonicalize(&path)
                        && !written_paths.insert(real)
                    {
                        reporter.emit(&[Diagnostic::warning(
                            merapi_check::lint_messages::OUTPUT_FILE_CLASH,
                        )
                        .lint("output-file-clash")
                        .arg(merapi_diag::display_path(
                            &std::path::absolute(&path).unwrap_or(path.clone()),
                        ))]);
                    }
                }
                Ok(Err(e)) if options.ecj.is_some() && e.kind() != std::io::ErrorKind::Other => {
                    let file = path.file_name().map(PathBuf::from).unwrap_or_default();
                    let file = match name.as_str().rsplit_once('/') {
                        Some((package, _)) => Path::new(package).join(file),
                        None => file,
                    };
                    let root = path.ancestors().nth(file.components().count());
                    let blocked = root.and_then(|root| blocked_output(root, &file));
                    let message = crate::ecj::bind(
                        "output.noClassFileCreated",
                        &[
                            &root.map_or_else(String::new, |r| r.display().to_string()),
                            &file.display().to_string(),
                            &blocked.unwrap_or_else(|| java_io_message(&path, &e)),
                        ],
                    );
                    let _ = writeln!(reporter.out.stderr, "{message}");
                    if let Some(config) = &options.ecj {
                        crate::ecj::session::log_text(config, &format!("{message}\n"));
                    }
                    reporter.session.unwritten.push((todo[i].file, message));
                }
                Ok(Err(e)) => reporter.emit(&[Diagnostic::error(messages::CANT_WRITE)
                    .arg(merapi_diag::display_path(&path))
                    .arg(e.to_string())]),
                Err(errors) => reporter.emit(&errors),
            }
        }
        if let Some(mut dumps) = dumps {
            for group in crate::generation::generation_order(&model, &todo) {
                for i in group {
                    if let Some(dump) = dumps[i].take() {
                        let _ = write!(reporter.out.stderr, "{dump}");
                    }
                }
            }
        }
        if options.mode != merapi_diag::Mode::Ecj && options.flags.iter().any(|f| f == "-verbose") {
            for &file in &files[explicit..] {
                let _ = writeln!(
                    reporter.out.stderr,
                    "[loading {}]",
                    sources.get(file).path().display()
                );
            }
            for index in 0..model.class_count() {
                let class = merapi_model::ClassId::from_index(index);
                if matches!(model.source(class), merapi_model::ClassSource::ClassPath(_))
                    && let Some(path) = model.class_file_path(class)
                {
                    let _ = writeln!(reporter.out.stderr, "[loading {}]", path.display());
                }
            }
        }
        reporter.times.mark("generate");
        reporter.emit(&drain_newer(&model, options));
        let code = reporter.finish();
        reporter.emitter.resolve_names(None);
        if SkipTeardown::get() {
            std::mem::forget(todo);
            std::mem::forget(mtypes);
            std::mem::forget(entered);
            std::mem::forget(sources_db);
            std::mem::forget(model);
            std::mem::forget(std::mem::take(&mut parsed_cache));
        } else {
            drop(mtypes);
            let mut model = model;
            if let Some(model) = std::sync::Arc::get_mut(&mut model) {
                model.close_class_path();
            }
            let parsed_cache = std::mem::take(&mut parsed_cache);
            let garbage = (todo, entered, sources_db, model, parsed_cache);
            let _ = tear_down(garbage);
        }
        return code;
    };
    let mut pool = None;
    loop {
        let code = match &pool {
            Some(pool) => on_pool(pool, &mut run),
            None => run(),
        };
        let Some((load, file)) = deeper.take() else {
            return code;
        };
        match deep_pool(load) {
            DeepPool::Large(large) => pool = Some(large),
            DeepPool::Current => {}
            DeepPool::TooDeep => {
                let path = merapi_diag::display_path(sources.get(file).path());
                let reason = format!("{path} is nested too deeply");
                return out_of_stack(options, &path, &reason, &mut reporter);
            }
        }
        accepted.set(stack::sizes(load)[0]);
    }
}

enum DeepPool {
    Large(rayon::ThreadPool),
    Current,
    TooDeep,
}

fn room_for(threads: usize, size: usize) -> bool {
    let gate = std::sync::Arc::new(std::sync::Mutex::new(()));
    let closed = gate.lock();
    let sizes = std::iter::repeat_n(size, threads).chain([crate::WORKER_STACK_SIZE]);
    let waiting: Vec<_> = sizes
        .map(|size| {
            let gate = gate.clone();
            let thread = std::thread::Builder::new().stack_size(size);
            thread.spawn(move || drop(gate.lock()))
        })
        .collect();
    drop(closed);
    let joined: Vec<bool> = waiting
        .into_iter()
        .map(|thread| thread.is_ok_and(|thread| thread.join().is_ok()))
        .collect();
    joined.iter().all(|room| *room)
}

fn deep_pool(load: usize) -> DeepPool {
    if load == usize::MAX {
        return DeepPool::TooDeep;
    }
    let sizes = stack::sizes(load);
    let mut threads = rayon::current_num_threads();
    while threads > 0 {
        for size in sizes {
            let pool = rayon::ThreadPoolBuilder::new().num_threads(threads);
            if room_for(threads, size)
                && let Ok(pool) = pool.stack_size(size).build()
            {
                return DeepPool::Large(pool);
            }
        }
        threads /= 2;
    }
    if sizes[1] <= crate::WORKER_STACK_SIZE {
        DeepPool::Current
    } else {
        DeepPool::TooDeep
    }
}

struct Lent<'a>(&'a mut dyn FnMut() -> ExitCode);

unsafe impl Send for Lent<'_> {}

impl Lent<'_> {
    fn call(self) -> ExitCode {
        (self.0)()
    }
}

fn on_pool(pool: &rayon::ThreadPool, run: &mut dyn FnMut() -> ExitCode) -> ExitCode {
    let home = JAVA_HOME_OVERRIDE.with(|home| home.borrow().clone());
    let task = JAVAX_TOOLS_TASK.with(|task| task.get());
    let skip = SKIP_TEARDOWN_CELL.with(|skip| skip.get());
    let dir = WORKING_DIR.with(|dir| dir.borrow().clone());
    let collecting = crate::COLLECTING.with(|collecting| collecting.get());
    let attach = merapi_jvm::attach();
    let run = Lent(run);
    pool.install(move || {
        JAVA_HOME_OVERRIDE.with(|slot| *slot.borrow_mut() = home);
        JAVAX_TOOLS_TASK.with(|slot| slot.set(task));
        SKIP_TEARDOWN_CELL.with(|slot| slot.set(skip));
        WORKING_DIR.with(|slot| *slot.borrow_mut() = dir);
        crate::COLLECTING.with(|slot| slot.set(collecting));
        merapi_jvm::set_attach(attach);
        let code = run.call();
        merapi_jvm::set_attach(None);
        code
    })
}

fn out_of_stack(
    options: &Options,
    path: &str,
    reason: &str,
    reporter: &mut crate::report::Reporter<'_, '_, '_>,
) -> ExitCode {
    let reason = format!("java.lang.StackOverflowError: {reason}");
    let task = JAVAX_TOOLS_TASK.with(|t| t.get());
    let text = if options.ecj.is_some() {
        format!(
            "----------\n1. ERROR in {path} (at line 0)\n\t\n\t^\n\
             Internal compiler error: {reason}\n----------\n1 problem (1 error)\n"
        )
    } else if task {
        format!(
            "An exception has occurred in the compiler ({}). Please file a bug against the Java \
             compiler via the Java bug reporting page (https://bugreport.java.com) after checking \
             the Bug Database (https://bugs.java.com) for duplicates. Include your program, the \
             following diagnostic, and the parameters passed to the Java compiler in your report. \
             Thank you.\n{reason}\n",
            crate::version_text(merapi_diag::Mode::Merapi).trim_end()
        )
    } else {
        format!(
            "\n\nThe system is out of resources.\n\
             Consult the following stack trace for details.\n{reason}\n"
        )
    };
    let _ = write!(reporter.out.stderr, "{text}");
    if task {
        ExitCode::Abnormal
    } else {
        ExitCode::System
    }
}

fn tear_down(garbage: impl Send + 'static) -> std::io::Result<std::thread::JoinHandle<()>> {
    std::thread::Builder::new()
        .name("merapi-teardown".to_string())
        .stack_size(crate::WORKER_STACK_SIZE)
        .spawn(move || drop(garbage))
}

thread_local! {
    pub(crate) static SKIP_TEARDOWN_CELL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(crate) struct SkipTeardown;

impl SkipTeardown {
    pub(crate) fn enable() -> SkipTeardown {
        SKIP_TEARDOWN_CELL.with(|c| c.set(true));
        SkipTeardown
    }

    fn get() -> bool {
        SKIP_TEARDOWN_CELL.with(std::cell::Cell::get)
    }
}

impl Drop for SkipTeardown {
    fn drop(&mut self) {
        SKIP_TEARDOWN_CELL.with(|c| c.set(false));
    }
}

fn skipped_implicit(
    model: &Model,
    sources: &merapi_check::Sources,
    enter_phase: &FxHashSet<FileId>,
) -> Vec<bool> {
    let classes = sources.classes();
    let top = |mut i: usize| {
        while let Some(o) = classes[i].outer {
            i = o;
        }
        i
    };
    let mut skipped: Vec<bool> = classes
        .iter()
        .map(|c| enter_phase.contains(&sources.files[c.file].file))
        .collect();
    let mut work: Vec<usize> = (0..classes.len()).filter(|&i| !skipped[i]).collect();
    while let Some(i) = work.pop() {
        let Some(sup) = model
            .complete(classes[i].id)
            .ok()
            .and_then(|info| info.superclass_id())
        else {
            continue;
        };
        let Some(j) = sources.class_index(sup) else {
            continue;
        };
        for k in [j, top(j)] {
            if skipped[k] {
                skipped[k] = false;
                work.push(k);
            }
        }
    }
    skipped
}

fn java_io_message(path: &Path, error: &std::io::Error) -> String {
    use std::io::ErrorKind::{NotFound, PermissionDenied};
    let path = path.display();
    if matches!(error.kind(), NotFound | PermissionDenied) {
        return path.to_string();
    }
    let reason = error.to_string();
    let reason = reason.split(" (os error").next().unwrap_or_default();
    format!("{path}: {reason}")
}

fn blocked_output(root: &Path, file: &Path) -> Option<String> {
    let shown = |path: &Path| java_absolute_path(path);
    if !root.exists() {
        return Some(format!("Could not create output directory {}", shown(root)));
    }
    let packages: Vec<&Path> = file.parent()?.ancestors().collect();
    for package in packages.into_iter().rev() {
        let dir = match package.as_os_str().is_empty() {
            true => root.to_path_buf(),
            false => root.join(package),
        };
        if !dir.exists() {
            return Some(format!(
                "Could not create subdirectory {} into output directory {}",
                package.display(),
                root.display()
            ));
        }
        if !dir.is_dir() {
            return Some(format!(
                "Regular file {} cannot be used as output directory",
                shown(&dir)
            ));
        }
    }
    None
}

fn needs_package_info(
    model: &Model,
    unit: &merapi_check::ir::ClassUnit,
    policy: crate::options::PkgInfo,
) -> bool {
    match policy {
        crate::options::PkgInfo::Always => true,
        crate::options::PkgInfo::Legacy => unit.annotations.package_annotated,
        crate::options::PkgInfo::NonEmpty => unit.annotations.class.iter().any(|c| {
            model
                .complete(c.ty)
                .is_ok_and(|i| i.annotation_meta.retention() != merapi_model::Retention::Source)
        }),
    }
}

fn ecj_attribution_shown(
    tainted: &merapi_check::unused::Tainted,
    sources: &merapi_check::Sources,
    d: &Diagnostic,
) -> bool {
    let lambda_return = merapi_check::unused::is_lambda_should_return(sources, d);
    (!((ecj_flow_error(d) && !lambda_return) || unlikely_argument(d))
        || d.primary.as_ref().is_none_or(|l| {
            !tainted.covers_at(sources, l.span.file, l.span.range.start())
                && (unlikely_argument(d)
                    || !merapi_check::unused::missing_instance(d)
                    || !tainted.dead(l.span.file, l.span.range.start()))
                && (!merapi_check::unused::missing_instance(d)
                    || !tainted.covers_flow_at(sources, l.span.file, l.span.range.start()))
        }))
        && !tainted.flow_suppressed(d)
        && !tainted.body_of_broken_interface(d)
        && !tainted.suppress_lambda_missing(sources, d)
        && !tainted.suppress_lambda_should_return(sources, d)
        && d.primary
            .as_ref()
            .is_none_or(|l| !tainted.syntax_suppressed(l.span.file, l.span.range.start()))
}

fn ecj_flow_shown(
    tainted: &merapi_check::unused::Tainted,
    sources: &merapi_check::Sources,
    d: &Diagnostic,
) -> bool {
    let eff = d.key == merapi_check::messages::CANT_REF_NON_EFFECTIVELY_FINAL_VAR
        || d.key == merapi_check::messages::LOCAL_MUST_BE_EFFECTIVELY_FINAL
        || d.key == merapi_check::messages::RESOURCE_LOCAL_MUST_BE_EFFECTIVELY_FINAL;
    !tainted.flow_suppressed(d)
        && d.primary.as_ref().is_none_or(|l| {
            !tainted.covers_at(sources, l.span.file, l.span.range.start())
                || (eff && tainted.exempt_at(sources, l.span.file, l.span.range.start()))
        })
}

fn unlikely_argument(d: &Diagnostic) -> bool {
    d.key == merapi_check::ecj_messages::UNLIKELY_EQUALS_ARGUMENT
        || d.key == merapi_check::ecj_messages::UNLIKELY_COLLECTION_ARGUMENT
}

fn ecj_bodies_only(unit: &ParsedFile, diagnostics: &[Diagnostic]) -> bool {
    let key = merapi_syntax::messages::INSERT_TO_COMPLETE;
    let mut errors = diagnostics
        .iter()
        .filter(|d| d.severity == merapi_diag::Severity::Error && !ecj_restricted_type_name(d))
        .peekable();
    errors.peek().is_some()
        && errors.all(|d| {
            !(d.key == key && d.args.get(1).is_some_and(|a| a == "MethodBody"))
                && merapi_check::unused::in_method_body(&unit.green, d)
        })
}

fn ecj_flow_error(d: &Diagnostic) -> bool {
    d.key == merapi_check::messages::MISSING_RETURN
        || d.key == merapi_check::messages::CANT_ASSIGN_FINAL_FIELD
        || d.key == merapi_check::messages::RETURN_OUTSIDE_METHOD
        || d.key == merapi_check::messages::ECJ_COMPACT_FINAL_FIELD_ASSIGNMENT
        || d.key == merapi_check::messages::CANT_ASSIGN_FINAL
        || d.key == merapi_check::ecj_messages::PATTERN_VARIABLE_REASSIGNED
        || d.key == merapi_syntax::messages::INVALID_YIELD
        || d.key == merapi_check::messages::FLOWS_THROUGH_TO_PATTERN
        || d.key == merapi_check::messages::BREAK_OUTSIDE_SWITCH_EXPRESSION
        || d.key == merapi_check::messages::CONTINUE_OUTSIDE_SWITCH_EXPRESSION
        || d.key == merapi_check::messages::BREAK_OUTSIDE
        || d.key == merapi_check::messages::CONT_OUTSIDE
        || d.key == merapi_check::messages::UNDEF_LABEL
        || d.key == merapi_check::messages::NOT_LOOP_LABEL
        || d.key == merapi_check::messages::FLOWS_THROUGH_FROM_PATTERN
        || merapi_check::unused::missing_instance(d)
}

fn ecj_mandatory(d: &Diagnostic) -> bool {
    crate::ecj::problem_for_template(d.key.ecj).is_none_or(|p| p.option.is_none())
}

fn hidden_set(options: &Options, name: &str) -> bool {
    let prefix = format!("-XD{name}");
    if options
        .flags
        .iter()
        .any(|flag| flag == &prefix || flag.starts_with(&format!("{prefix}=")))
    {
        return true;
    }
    if let Some(group) = name.strip_prefix("debug.") {
        let mut args = options.flags.iter();
        while let Some(arg) = args.next() {
            if arg == "--debug" {
                let Some(value) = args.next() else {
                    continue;
                };
                for item in value.split(';') {
                    let key = item.trim().split_once('=').map_or(item.trim(), |(k, _)| k);
                    if key == group {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn hidden_bool(options: &Options, name: &str) -> Option<bool> {
    let mut found = None;
    let prefix = format!("-XD{name}");
    for flag in &options.flags {
        if flag == &prefix {
            found = Some(false);
        } else if let Some(value) = flag.strip_prefix(&format!("{prefix}=")) {
            found = Some(value.eq_ignore_ascii_case("true"));
        }
    }
    found
}

fn debug_dump_modifiers(options: &Options) -> Option<&str> {
    let mut found = None;
    let mut args = options.flags.iter();
    while let Some(arg) = args.next() {
        if arg == "--debug" {
            let Some(value) = args.next() else {
                continue;
            };
            for item in value.split(';') {
                let item = item.trim();
                if let Some((key, value)) = item.split_once('=') {
                    if key.trim() == "dumpmodifiers" {
                        found = Some(value);
                    }
                } else if item == "dumpmodifiers" {
                    found = Some("debug.dumpmodifiers");
                }
            }
        } else if let Some(rest) = arg.strip_prefix("-XDdebug.dumpmodifiers") {
            if let Some(value) = rest.strip_prefix('=') {
                found = Some(value);
            } else if rest.is_empty() {
                found = Some("debug.dumpmodifiers");
            }
        }
    }
    found
}

fn compact_diags(options: &Options) -> bool {
    if options.ecj.is_some() {
        return false;
    }
    let mut compact = None;
    for flag in &options.flags {
        match flag.as_str() {
            "-Xdiags:compact" => compact = Some(true),
            "-Xdiags:verbose" => compact = Some(false),
            _ => {}
        }
    }
    compact.unwrap_or_else(|| {
        !options
            .flags
            .iter()
            .any(|f| crate::options::is_raw_diagnostics(f))
    })
}

pub(crate) fn header_dir(options: &Options) -> Option<PathBuf> {
    options
        .flags
        .windows(2)
        .rev()
        .find(|w| w[0] == "-h")
        .map(|w| PathBuf::from(&w[1]))
}

thread_local! {
    static WORKING_DIR: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

pub(crate) struct WorkingDir(Option<PathBuf>);

impl Drop for WorkingDir {
    fn drop(&mut self) {
        let previous = self.0.take();
        WORKING_DIR.with(|dir| *dir.borrow_mut() = previous);
    }
}

pub(crate) fn capture_working_dir() -> WorkingDir {
    let current = std::env::current_dir().ok();
    WorkingDir(WORKING_DIR.with(|dir| std::mem::replace(&mut *dir.borrow_mut(), current)))
}

pub(crate) fn absolute(path: &Path) -> PathBuf {
    let dir = WORKING_DIR.with(|dir| dir.borrow().clone());
    debug_assert!(
        dir.is_some() || cfg!(test),
        "path resolved outside of a compilation"
    );
    match dir.or_else(|| std::env::current_dir().ok()) {
        Some(dir) => dir.join(path),
        None => path.to_path_buf(),
    }
}

fn lexical(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::RootDir) => {}
                _ => out.push(component.as_os_str()),
            },
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[cfg(any(windows, test))]
fn without_verbatim(units: &[u16]) -> Option<Vec<u16>> {
    let wide = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
    if let Some(rest) = units.strip_prefix(wide(r"\\?\UNC\").as_slice()) {
        let mut out = wide(r"\\");
        out.extend_from_slice(rest);
        return Some(out);
    }
    let rest = units.strip_prefix(wide(r"\\?\").as_slice())?;
    let drive = rest.len() >= 2
        && rest[1] == u16::from(b':')
        && char::from_u32(u32::from(rest[0])).is_some_and(|c| c.is_ascii_alphabetic());
    drive.then(|| rest.to_vec())
}

#[cfg(windows)]
fn strip_verbatim(path: PathBuf) -> PathBuf {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    let units: Vec<u16> = path.as_os_str().encode_wide().collect();
    match without_verbatim(&units) {
        Some(stripped) => PathBuf::from(std::ffi::OsString::from_wide(&stripped)),
        None => path,
    }
}

#[cfg(not(windows))]
fn strip_verbatim(path: PathBuf) -> PathBuf {
    path
}

pub(crate) fn canonical(path: &Path) -> PathBuf {
    canonical_absolute(absolute(path))
}

fn canonical_absolute(absolute: PathBuf) -> PathBuf {
    match std::fs::canonicalize(&absolute) {
        Ok(found) => strip_verbatim(found),
        Err(_) => lexical(&absolute),
    }
}

fn is_shown(sources: &merapi_check::Sources, d: &Diagnostic) -> bool {
    d.severity == merapi_diag::Severity::Error
        || d.lint.is_none_or(|category| {
            sources.options.lints & merapi_check::lint::category_bit(category) != 0
        })
}

fn shows_several(sources: &merapi_check::Sources, diagnostics: &[Diagnostic]) -> bool {
    diagnostics.len() > 1
        && diagnostics
            .iter()
            .filter(|d| is_shown(sources, d))
            .nth(1)
            .is_some()
}

enum Step {
    Attribute(usize),
    Flow(usize),
    Desugar(usize),
    Depend(usize),
}

struct Schedule<'a> {
    model: &'a merapi_model::Model,
    sources: &'a merapi_check::Sources,
    classes: Vec<usize>,
    pos: FxHashMap<usize, usize>,
    envs: Vec<usize>,
    positions: Vec<usize>,
    next_env: usize,
    supers_done: Vec<bool>,
    attributed: Vec<bool>,
    begun: Vec<bool>,
    flowed: Vec<bool>,
    steps: Vec<Step>,
    trees: Vec<Vec<usize>>,
}

impl<'a> Schedule<'a> {
    fn policy_steps(
        &mut self,
        options: &Options,
        verbose: bool,
    ) -> Option<std::vec::IntoIter<(usize, CompileState, bool)>> {
        if options.ecj.is_some() {
            return None;
        }
        let policy = options
            .flags
            .iter()
            .rev()
            .find_map(|s| s.strip_prefix("-XDcompilePolicy="));
        let by_file = policy == Some("byfile");
        let simple = policy == Some("simple");
        if !verbose && !by_file && !simple && policy != Some("bytodo") {
            return None;
        }
        let mut groups = Vec::<Vec<usize>>::new();
        let mut files = FxHashMap::default();
        for &k in &self.envs {
            let group = if simple {
                0
            } else if by_file {
                let file = self.sources.classes()[self.classes[k]].file;
                *files.entry(file).or_insert(groups.len())
            } else {
                groups.len()
            };
            if group == groups.len() {
                groups.push(Vec::new());
            }
            groups[group].push(k);
        }
        let mut steps = Vec::new();
        let mut scheduled = FxHashSet::default();
        for mut group in groups {
            group.retain(|&k| scheduled.insert(k));
            for state in [CompileState::Attr, CompileState::Flow, CompileState::Warn] {
                for (i, &k) in group.iter().enumerate() {
                    steps.push((k, state, by_file && i == 0 && state == CompileState::Attr));
                }
            }
            let mut generated = group.clone();
            for k in group {
                let mut pending = vec![(k, false)];
                while let Some((current, finish)) = pending.pop() {
                    if finish {
                        steps.push((current, CompileState::TransTypes, false));
                        continue;
                    }
                    if current != k {
                        if !scheduled.insert(current) {
                            continue;
                        }
                        generated.push(current);
                        for state in [CompileState::Attr, CompileState::Flow, CompileState::Warn] {
                            steps.push((current, state, false));
                        }
                    }
                    pending.push((current, true));
                    pending.extend(
                        self.dependencies(current)
                            .into_iter()
                            .rev()
                            .filter(|dep| !scheduled.contains(dep))
                            .map(|dep| (dep, false)),
                    );
                }
            }
            steps.extend(
                generated
                    .into_iter()
                    .map(|k| (k, CompileState::Generate, false)),
            );
        }
        Some(steps.into_iter())
    }

    fn in_order(
        model: &'a merapi_model::Model,
        sources: &'a merapi_check::Sources,
        count: usize,
    ) -> Schedule<'a> {
        Schedule {
            model,
            sources,
            classes: Vec::new(),
            pos: FxHashMap::default(),
            envs: (0..count).collect(),
            positions: (0..count).collect(),
            next_env: 0,
            supers_done: Vec::new(),
            attributed: vec![false; count],
            begun: vec![false; count],
            flowed: vec![false; count],
            steps: Vec::new(),
            trees: Vec::new(),
        }
    }

    fn new(
        model: &'a merapi_model::Model,
        sources: &'a merapi_check::Sources,
        classes: &[usize],
    ) -> Schedule<'a> {
        let defers_lints = sources.options.javac <= 25;
        let rank: FxHashMap<usize, usize> = merapi_check::javac_todo_order(model, sources)
            .iter()
            .copied()
            .enumerate()
            .map(|(r, i)| (i, r))
            .collect();
        let mut schedule = Schedule::in_order(model, sources, classes.len());
        schedule.envs.sort_by_key(|&k| {
            let i = classes[k];
            let kind = sources.classes().get(i).map(|c| c.node.kind);
            if defers_lints
                && matches!(
                    kind,
                    Some(
                        merapi_syntax::SyntaxKind::PACKAGE_DECL
                            | merapi_syntax::SyntaxKind::MODULE_DECL
                    )
                )
            {
                return (0u8, i);
            }
            let priority = match kind {
                Some(merapi_syntax::SyntaxKind::MODULE_DECL) => 0u8,
                Some(merapi_syntax::SyntaxKind::PACKAGE_DECL) => 1,
                _ => 2,
            };
            (priority, rank.get(&i).copied().unwrap_or(usize::MAX))
        });
        for (position, &k) in schedule.envs.iter().enumerate() {
            schedule.positions[k] = position;
        }
        schedule.pos = classes.iter().enumerate().map(|(k, &i)| (i, k)).collect();
        schedule.classes = classes.to_vec();
        schedule.supers_done = vec![false; sources.classes().len()];
        schedule
    }

    fn next(&mut self, mut stopped: impl FnMut() -> bool) -> Option<(usize, bool)> {
        loop {
            match self.steps.pop() {
                Some(Step::Attribute(k)) => {
                    self.begun[k] = true;
                    return Some((k, true));
                }
                Some(Step::Flow(k)) => {
                    self.flowed[k] = true;
                    return Some((k, false));
                }
                Some(Step::Depend(k)) => {
                    if !self.flowed[k] {
                        self.push_env(k);
                    }
                }
                Some(Step::Desugar(k)) => {
                    if !stopped() {
                        let dependencies = self.dependencies(k);
                        let steps = dependencies.into_iter().rev().map(Step::Depend);
                        self.steps.extend(steps);
                    }
                }
                None => {
                    let k = *self.envs.get(self.next_env)?;
                    self.next_env += 1;
                    if !self.flowed[k] {
                        self.push_env(k);
                    }
                }
            }
        }
    }

    fn push_env(&mut self, k: usize) {
        let mut attributed = Vec::new();
        if let Some(&i) = self.classes.get(k)
            && i < self.supers_done.len()
        {
            attrib_class_order(
                self.model,
                self.sources,
                i,
                &self.pos,
                &mut self.supers_done,
                &mut self.attributed,
                &mut attributed,
            );
            self.steps.push(Step::Desugar(k));
        }
        if !self.attributed[k] {
            self.attributed[k] = true;
            attributed.push(k);
        }
        self.steps.push(Step::Flow(k));
        self.steps
            .extend(attributed.into_iter().rev().map(Step::Attribute));
    }

    fn is_unattributed(&self, class: usize) -> bool {
        let k = self.pos.get(&self.top(class));
        k.is_some_and(|&k| !self.begun[k])
    }

    fn superclass(&self, class: usize) -> Option<usize> {
        let info = self.model.complete(self.sources.classes()[class].id).ok()?;
        self.sources.class_index(info.superclass_id()?)
    }

    fn returns_to(&self, class: usize, k: usize) -> bool {
        let tree = self.pos.get(&self.top(class)).map(|&k| &self.trees[k]);
        tree.into_iter().flatten().any(|&nested| {
            self.superclass(nested).is_some_and(|c| {
                self.pos.get(&self.top(c)) == Some(&k) && self.superclass(c) == Some(class)
            })
        })
    }

    fn awaits_superclass(&mut self, k: usize) -> bool {
        self.fill_trees();
        self.trees[k].iter().any(|&class| {
            self.superclass(class)
                .is_some_and(|superclass| self.is_unattributed(superclass))
        })
    }

    fn pause(&mut self, k: usize, superclass: usize) {
        let mut waiting = Vec::new();
        for step in &self.steps {
            if let Step::Attribute(k) = *step
                && !self.begun[k]
            {
                self.attributed[k] = false;
                self.supers_done[self.classes[k]] = false;
                waiting.push(k);
            }
        }
        let mut attributed = Vec::new();
        attrib_class_order(
            self.model,
            self.sources,
            superclass,
            &self.pos,
            &mut self.supers_done,
            &mut self.attributed,
            &mut attributed,
        );
        if !waiting.is_empty() {
            self.steps.retain(|step| {
                !matches!(step, Step::Attribute(k) if !self.begun[*k] && self.attributed[*k])
            });
            for k in waiting {
                self.attributed[k] = true;
            }
        }
        self.steps.push(Step::Attribute(k));
        self.steps
            .extend(attributed.into_iter().rev().map(Step::Attribute));
    }

    fn top(&self, mut class: usize) -> usize {
        while let Some(outer) = self.sources.classes()[class].outer {
            class = outer;
        }
        class
    }

    fn fill_trees(&mut self) {
        if !self.trees.is_empty() {
            return;
        }
        self.trees = vec![Vec::new(); self.classes.len()];
        for class in 0..self.sources.classes().len() {
            if let Some(&k) = self.pos.get(&self.top(class)) {
                self.trees[k].push(class);
            }
        }
        for tree in &mut self.trees {
            tree.sort_by_key(|&c| self.sources.classes()[c].node.range.start());
        }
    }

    fn dependencies(&mut self, k: usize) -> Vec<usize> {
        self.fill_trees();
        let mut found = Vec::new();
        self.scan_nested(k, k, &mut found);
        found
    }

    fn scan_nested(&self, tree: usize, env: usize, found: &mut Vec<usize>) {
        for &class in &self.trees[tree] {
            let mut current = self.sources.classes()[class].id;
            while let Some(sup) = self
                .model
                .complete(current)
                .ok()
                .and_then(|info| info.superclass_id())
            {
                current = sup;
                let Some(k) = self
                    .sources
                    .class_index(sup)
                    .and_then(|i| self.pos.get(&self.top(i)).copied())
                    .filter(|&k| k != env)
                else {
                    continue;
                };
                if !found.contains(&k) {
                    found.push(k);
                    self.scan_nested(k, env, found);
                }
                break;
            }
        }
    }
}

fn javac_read_units(
    model: &merapi_model::Model,
    sources: &merapi_check::Sources,
    skipped: &[bool],
) -> Vec<u32> {
    let count = sources.classes().len();
    let tops: Vec<usize> = (0..count)
        .filter(|&i| {
            sources.classes()[i].outer.is_none() && !skipped.get(i).copied().unwrap_or(false)
        })
        .collect();
    let mut rank = vec![u32::MAX; count];
    let mut next = 0u32;
    let mut schedule = Schedule::new(model, sources, &tops);
    while let Some((k, attr_part)) = schedule.next(|| true) {
        if attr_part
            && let Some(&i) = tops.get(k)
            && rank[i] == u32::MAX
        {
            rank[i] = next;
            next += 1;
        }
    }
    (0..count)
        .map(|c| {
            let mut top = c;
            while let Some(outer) = sources.classes()[top].outer {
                top = outer;
            }
            match rank[top] {
                u32::MAX => u32::MAX - 1,
                r => 2 * r + u32::from(c != top),
            }
        })
        .collect()
}

fn attrib_class_order(
    model: &merapi_model::Model,
    sources: &merapi_check::Sources,
    class: usize,
    pos: &FxHashMap<usize, usize>,
    supers_done: &mut [bool],
    attributed: &mut [bool],
    schedule: &mut Vec<usize>,
) {
    let entry = &sources.classes()[class];
    if !supers_done[class] {
        supers_done[class] = true;
        let sup = model
            .complete(entry.id)
            .ok()
            .and_then(|info| info.superclass_id())
            .filter(|&s| matches!(model.source(s), merapi_model::ClassSource::Source(_)))
            .and_then(|s| sources.class_index(s));
        if let Some(sup) = sup {
            attrib_class_order(model, sources, sup, pos, supers_done, attributed, schedule);
        }
        if entry.kind == merapi_check::NestKind::Member
            && let Some(outer) = entry.outer
        {
            attrib_class_order(
                model,
                sources,
                outer,
                pos,
                supers_done,
                attributed,
                schedule,
            );
        }
    }
    let mut top = class;
    while let Some(outer) = sources.classes()[top].outer {
        top = outer;
    }
    if let Some(&k) = pos.get(&top)
        && !attributed[k]
    {
        attributed[k] = true;
        schedule.push(k);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_pools_share_the_cores_between_embedded_compilations() {
        assert_eq!(own_pool_threads(None, 16, 1), 16);
        assert_eq!(own_pool_threads(None, 16, 2), 8);
        assert_eq!(own_pool_threads(None, 12, 5), 2);
        assert_eq!(own_pool_threads(None, 16, 16), 1);
        assert_eq!(own_pool_threads(None, 16, 40), 1);
        assert_eq!(own_pool_threads(None, 1, 1), 1);
        assert_eq!(own_pool_threads(Some(4), 16, 8), 4);
        assert_eq!(own_pool_threads(Some(32), 16, 1), 32);
        for jobs in [1, 2, 3] {
            let (threads, sum) = in_own_pool_with(Some(jobs), || {
                (
                    rayon::current_num_threads(),
                    (0..1000u64).into_par_iter().sum::<u64>(),
                )
            });
            assert_eq!((threads, sum), (jobs, 499_500));
        }
    }

    #[test]
    fn deep_trees_are_torn_down() {
        let sum = vec!["a"; 100_000].join(" + ");
        let (green, errors, depth) =
            merapi_syntax::parse(&format!("class C {{ String s = {sum}; }}")).into_parts();
        assert!(errors.is_empty());
        assert!(depth > 99_999);
        tear_down(green).unwrap().join().unwrap();
    }

    #[test]
    fn own_pool_runs_while_the_global_pool_is_busy() {
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        let _ = rayon::ThreadPoolBuilder::new()
            .stack_size(crate::WORKER_STACK_SIZE)
            .build_global();
        let stop = AtomicBool::new(false);
        let busy = AtomicUsize::new(0);
        let threads = rayon::current_num_threads();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                rayon::broadcast(|_| {
                    busy.fetch_add(1, Ordering::SeqCst);
                    while !stop.load(Ordering::SeqCst) {
                        std::thread::sleep(std::time::Duration::from_millis(1));
                    }
                })
            });
            while busy.load(Ordering::SeqCst) < threads {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            let (done, result) = std::sync::mpsc::channel();
            scope.spawn(move || {
                let sum: u64 = in_own_pool(|| (0..1000u64).into_par_iter().sum());
                let _ = done.send(sum);
            });
            let sum = result.recv_timeout(std::time::Duration::from_secs(60));
            stop.store(true, Ordering::SeqCst);
            assert_eq!(sum, Ok(499_500));
        });
    }

    #[test]
    fn canonical_paths_do_not_follow_later_directory_changes() {
        let dir = tempfile::tempdir().unwrap();
        let base = strip_verbatim(std::fs::canonicalize(dir.path()).unwrap());
        std::fs::create_dir_all(base.join("src/p")).unwrap();
        std::fs::write(base.join("src/p/A.java"), "class A {}").unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let canonical_in = |dir: &Path, path: &str| canonical_absolute(dir.join(path));
        assert_eq!(
            canonical_in(&base, "src/p/A.java"),
            base.join("src/p/A.java")
        );
        assert_eq!(
            canonical_in(&base, "src/p/../p/A.java"),
            base.join("src/p/A.java")
        );
        assert_eq!(
            canonical_in(&base, "./src/q/../q/B.java"),
            base.join("src/q/B.java")
        );
        assert_eq!(
            canonical_in(
                elsewhere.path(),
                base.join("src/p/A.java").to_str().unwrap()
            ),
            base.join("src/p/A.java")
        );
    }

    #[cfg(unix)]
    #[test]
    fn parent_of_a_symbolic_link_follows_the_link() {
        let dir = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(base.join("other/link-target")).unwrap();
        std::fs::create_dir_all(base.join("other/q")).unwrap();
        std::fs::write(base.join("other/q/A.java"), "class A {}").unwrap();
        std::os::unix::fs::symlink(base.join("other/link-target"), base.join("link")).unwrap();
        let read = base.join("link/../q/A.java");
        assert_eq!(std::fs::read_to_string(&read).unwrap(), "class A {}");
        assert_eq!(canonical_absolute(read), base.join("other/q/A.java"));
    }

    #[test]
    fn lexical_paths() {
        assert_eq!(
            lexical(Path::new("/w/a/./b/../c.java")),
            PathBuf::from("/w/a/c.java")
        );
        assert_eq!(lexical(Path::new("/../x.java")), PathBuf::from("/x.java"));
        assert_eq!(
            lexical(Path::new("../../x.java")),
            PathBuf::from("../../x.java")
        );
    }

    #[test]
    fn java_file_paths_keep_dot_segments() {
        assert_eq!(java_file_string("./fakehome", false), "./fakehome");
        assert_eq!(java_file_string(".//fakehome", false), "./fakehome");
        assert_eq!(
            java_file_string("sub//../fakehome", false),
            "sub/../fakehome"
        );
        assert_eq!(java_file_string("fakehome//", false), "fakehome");
        assert_eq!(java_file_string("fakehome/", false), "fakehome");
        assert_eq!(java_file_string("fakehome/.", false), "fakehome/.");
        assert_eq!(java_file_string("fakehome/./", false), "fakehome/.");
        assert_eq!(java_file_string("./", false), ".");
        assert_eq!(java_file_string(".", false), ".");
        assert_eq!(java_file_string("../fakehome", false), "../fakehome");
        assert_eq!(java_file_string("/w//fakehome", false), "/w/fakehome");
        assert_eq!(java_file_string("/w/./fakehome/", false), "/w/./fakehome");
        assert_eq!(java_file_string("/", false), "/");
        assert_eq!(java_file_string("", false), "");
        assert_eq!(
            java_file_string(r"C:/w//./fakehome/", true),
            r"C:\w\.\fakehome"
        );
        assert_eq!(
            java_file_string(r"//server/share//fakehome/", true),
            r"\\server\share\fakehome"
        );
        assert_eq!(java_file_string(r"C:fake//home", true), r"C:fake\home");
        assert_eq!(java_file_string(r"\\server\share", true), r"\\server\share");
        assert_eq!(
            java_file_string(r"\\server\share\", true),
            r"\\server\share"
        );
        assert_eq!(
            java_file_string(r"\\server\share\sub", true),
            r"\\server\share\sub"
        );
        assert_eq!(java_file_string(r"\\server", true), r"\\server");
        assert_eq!(java_file_string(r"\\server\", true), r"\\server");
        assert_eq!(java_file_string(r"\\", true), r"\\");
        assert_eq!(java_file_string("//", true), r"\\");
        assert_eq!(java_file_string("///", true), r"\\");
        assert_eq!(java_file_string(r"\", true), r"\");
        assert_eq!(java_file_string("/", true), r"\");
        assert_eq!(java_file_string(r"C:\", true), r"C:\");
        assert_eq!(java_file_string("C:", true), "C:");
        assert_eq!(java_file_string(".", true), ".");
    }

    #[test]
    fn java_absolute_paths_keep_dot_segments() {
        let cwd = Some("/w");
        assert_eq!(
            java_absolute_string("./fakehome/lib/jrt-fs.jar", false, cwd),
            "/w/./fakehome/lib/jrt-fs.jar"
        );
        assert_eq!(
            java_absolute_string(".//fakehome/lib/jrt-fs.jar", false, cwd),
            "/w/./fakehome/lib/jrt-fs.jar"
        );
        assert_eq!(
            java_absolute_string("../fakehome/lib/jrt-fs.jar", false, Some("/w/sub")),
            "/w/sub/../fakehome/lib/jrt-fs.jar"
        );
        assert_eq!(
            java_absolute_string("/w/./fakehome/lib/jrt-fs.jar", false, cwd),
            "/w/./fakehome/lib/jrt-fs.jar"
        );
        assert_eq!(
            java_absolute_string("/w//fakehome/lib/jrt-fs.jar", false, cwd),
            "/w/fakehome/lib/jrt-fs.jar"
        );
        assert_eq!(java_absolute_string(".", false, cwd), "/w/.");
        assert_eq!(java_absolute_string("", false, cwd), "/w");
        assert_eq!(
            java_absolute_string(r"./fakehome/lib/jrt-fs.jar", true, Some(r"C:\w")),
            r"C:\w\.\fakehome\lib\jrt-fs.jar"
        );
        assert_eq!(
            java_absolute_string(
                r"C:\w\.\fakehome\lib\jrt-fs.jar",
                true,
                Some(r"C:\elsewhere")
            ),
            r"C:\w\.\fakehome\lib\jrt-fs.jar"
        );
        assert_eq!(
            java_absolute_string(r"\fakehome\lib\jrt-fs.jar", true, Some(r"C:\w")),
            r"C:\fakehome\lib\jrt-fs.jar"
        );
        assert_eq!(
            java_absolute_string(
                r"\\server\share\.\fakehome\lib\jrt-fs.jar",
                true,
                Some(r"C:\w")
            ),
            r"\\server\share\.\fakehome\lib\jrt-fs.jar"
        );
        assert_eq!(
            java_absolute_string(r"D:fakehome\lib\jrt-fs.jar", true, Some(r"C:\w")),
            r"D:\fakehome\lib\jrt-fs.jar"
        );
        assert_eq!(
            java_absolute_string(r"C:fakehome\lib\jrt-fs.jar", true, Some(r"c:\w")),
            r"c:\w\fakehome\lib\jrt-fs.jar"
        );
        assert_eq!(
            java_absolute_string(r"\\server\share", true, Some(r"C:\w")),
            r"\\server\share"
        );
        assert_eq!(
            java_absolute_string(r"\\server\share\", true, Some(r"C:\w")),
            r"\\server\share"
        );
        assert_eq!(
            java_absolute_string(r"\\server\share\sub", true, Some(r"C:\w")),
            r"\\server\share\sub"
        );
        assert_eq!(java_absolute_string(r"\\", true, Some(r"C:\w")), r"\\");
        assert_eq!(java_absolute_string(r"\", true, Some(r"C:\w")), r"C:\");
        assert_eq!(java_absolute_string(r"C:\", true, Some(r"D:\w")), r"C:\");
        assert_eq!(java_absolute_string("C:", true, Some(r"C:\w")), r"C:\w");
    }

    #[cfg(windows)]
    #[test]
    fn lexical_drive_relative_paths() {
        assert_eq!(
            lexical(Path::new(r"C:..\x\A.java")),
            PathBuf::from(r"C:..\x\A.java")
        );
        assert_eq!(
            lexical(Path::new(r"C:\..\x\A.java")),
            PathBuf::from(r"C:\x\A.java")
        );
    }

    #[test]
    fn verbatim_prefixes() {
        let wide = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
        assert_eq!(
            without_verbatim(&wide(r"\\?\C:\a\B.java")),
            Some(wide(r"C:\a\B.java"))
        );
        assert_eq!(
            without_verbatim(&wide(r"\\?\UNC\server\share\B.java")),
            Some(wide(r"\\server\share\B.java"))
        );
        assert_eq!(without_verbatim(&wide(r"\\?\Volume{x}\B.java")), None);
        assert_eq!(without_verbatim(&wide(r"C:\a\B.java")), None);
    }
}
