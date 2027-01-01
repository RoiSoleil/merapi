use rustc_hash::{FxHashMap, FxHashSet};

use merapi_check::lint::{self, LintSet};
use merapi_check::lint_messages as lm;
use merapi_check::messages as cm;
use merapi_diag::{Diagnostic, Emitter, MessageKey, Severity, messages};
use merapi_span::{FileId, SourceMap, TextRange, TextSize};

use crate::lints::LintConfig;
use crate::options::Options;
use crate::{ExitCode, Output};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Deferred {
    InFile,
    AdditionalInFile,
    InFiles,
    AdditionalInFiles,
}

struct NoteKeys {
    filename: MessageKey,
    filename_additional: MessageKey,
    plural: MessageKey,
    plural_additional: MessageKey,
    recompile: MessageKey,
}

const DEPRECATION_NOTES: NoteKeys = NoteKeys {
    filename: cm::DEPRECATED_FILENAME,
    filename_additional: lm::DEPRECATED_FILENAME_ADDITIONAL,
    plural: cm::DEPRECATED_PLURAL,
    plural_additional: lm::DEPRECATED_PLURAL_ADDITIONAL,
    recompile: cm::DEPRECATED_RECOMPILE,
};

const REMOVAL_NOTES: NoteKeys = NoteKeys {
    filename: lm::REMOVAL_FILENAME,
    filename_additional: lm::REMOVAL_FILENAME_ADDITIONAL,
    plural: lm::REMOVAL_PLURAL,
    plural_additional: lm::REMOVAL_PLURAL_ADDITIONAL,
    recompile: lm::REMOVAL_RECOMPILE,
};

const PREVIEW_NOTES: NoteKeys = NoteKeys {
    filename: cm::PREVIEW_FILENAME,
    filename_additional: cm::PREVIEW_FILENAME_ADDITIONAL,
    plural: cm::PREVIEW_PLURAL,
    plural_additional: cm::PREVIEW_PLURAL_ADDITIONAL,
    recompile: cm::PREVIEW_RECOMPILE,
};

const UNCHECKED_NOTES: NoteKeys = NoteKeys {
    filename: cm::UNCHECKED_FILENAME,
    filename_additional: lm::UNCHECKED_FILENAME_ADDITIONAL,
    plural: cm::UNCHECKED_PLURAL,
    plural_additional: lm::UNCHECKED_PLURAL_ADDITIONAL,
    recompile: cm::UNCHECKED_RECOMPILE,
};

#[derive(Default)]
struct Aggregator {
    reported: FxHashSet<Option<FileId>>,
    kind: Option<Deferred>,
    source: Option<FileId>,
    single: bool,
    any_emitted: bool,
    verbose: bool,
}

impl Aggregator {
    fn aggregate(&mut self, file: Option<FileId>, verbose: bool, room: bool) -> bool {
        self.verbose = verbose;
        if verbose {
            if room {
                self.reported.insert(file);
                self.any_emitted = true;
                return true;
            }
            match self.kind {
                None => {
                    self.kind = Some(if self.reported.contains(&file) {
                        Deferred::AdditionalInFile
                    } else {
                        Deferred::InFile
                    });
                    self.source = file;
                    self.single = true;
                }
                Some(Deferred::InFile | Deferred::AdditionalInFile) if self.source != file => {
                    self.kind = Some(Deferred::AdditionalInFiles);
                    self.single = false;
                }
                _ => {}
            }
        } else {
            match self.kind {
                None => {
                    self.kind = Some(Deferred::InFile);
                    self.source = file;
                    self.single = true;
                }
                Some(Deferred::InFile) if self.source != file => {
                    self.kind = Some(Deferred::InFiles);
                    self.single = false;
                }
                _ => {}
            }
        }
        false
    }

    fn notes(&self, keys: &NoteKeys, sources: &SourceMap, javac: u32) -> Vec<Diagnostic> {
        let Some(kind) = self.kind else {
            return Vec::new();
        };
        let key = match kind {
            Deferred::InFile => keys.filename,
            Deferred::AdditionalInFile => keys.filename_additional,
            Deferred::InFiles => keys.plural,
            Deferred::AdditionalInFiles => keys.plural_additional,
        };
        let mut note = Diagnostic::new(Severity::Note, key);
        if self.single {
            let path = self
                .source
                .map(|f| merapi_diag::display_path(sources.get(f).path()))
                .unwrap_or_default();
            note = note.arg(path);
        }
        let mut recompile = Diagnostic::new(Severity::Note, keys.recompile);
        if self.single
            && let Some(file) = self.source
        {
            note = note.in_file(file);
            recompile = recompile.in_file(file);
        }
        let mut out = vec![note];
        let complete = if javac <= 25 {
            self.verbose
        } else {
            self.any_emitted
        };
        if !complete {
            out.push(recompile);
        }
        out
    }
}

pub struct Limits {
    pub max_errors: usize,
    pub max_warnings: usize,
}

fn limit(flags: &[String], name: &str) -> usize {
    let mut value = 100;
    let mut iter = flags.iter();
    while let Some(flag) = iter.next() {
        if flag == name
            && let Some(v) = iter.next()
        {
            value = match v.parse::<i32>() {
                Ok(n) if n <= 0 => usize::MAX,
                Ok(n) => n as usize,
                Err(_) => 100,
            };
        }
    }
    value
}

impl Limits {
    pub fn new(flags: &[String]) -> Limits {
        Limits {
            max_errors: limit(flags, "-Xmaxerrs"),
            max_warnings: limit(flags, "-Xmaxwarns"),
        }
    }
}

const REIFIABLE_INSTANCEOF: &str = "reifiable types in instanceof";

pub(crate) fn source_level_key(d: &Diagnostic) -> Option<String> {
    let code = d.key.code;
    if code == cm::CANT_APPLY_DIAMOND_SOURCE.code {
        return Some(String::new());
    }
    [
        cm::FEATURE_NOT_SUPPORTED_IN_SOURCE.code,
        cm::FEATURE_NOT_SUPPORTED_IN_SOURCE_PLURAL.code,
        cm::PREVIEW_FEATURE_DISABLED_PLURAL.code,
        cm::PREVIEW_FEATURE_DISABLED.code,
    ]
    .contains(&code)
    .then(|| d.args.first().cloned().unwrap_or_default())
}

fn lint_position(d: &Diagnostic, label: &merapi_diag::Label) -> TextSize {
    match d.secondary.first() {
        Some(s) if lint::flags(d).secondary_lint => s.span.range.start(),
        _ => label.span.range.start(),
    }
}

struct Declaration {
    range: TextRange,
    reach: TextSize,
    attributed: bool,
    waiting: Vec<(usize, Diagnostic)>,
}

#[derive(Default)]
struct Declarations {
    files: FxHashMap<FileId, Vec<Declaration>>,
    ready: Vec<(usize, Diagnostic)>,
    held: usize,
    waiting_files: FxHashMap<FileId, usize>,
}

impl Declarations {
    fn set(&mut self, decls: Vec<(FileId, TextRange)>) {
        self.attribute_all();
        self.files.clear();
        for (file, range) in decls {
            self.files.entry(file).or_default().push(Declaration {
                range,
                reach: range.end(),
                attributed: false,
                waiting: Vec::new(),
            });
        }
        for decls in self.files.values_mut() {
            decls.sort_unstable_by_key(|decl| (decl.range.start(), decl.range.end()));
            decls.dedup_by_key(|decl| decl.range);
            let mut reach = TextSize::default();
            for decl in decls {
                reach = reach.max(decl.range.end());
                decl.reach = reach;
            }
        }
    }

    fn attribute(&mut self, file: FileId, range: TextRange) {
        if let Some(decls) = self.files.get_mut(&file)
            && let Ok(i) = decls.binary_search_by_key(&(range.start(), range.end()), |decl| {
                (decl.range.start(), decl.range.end())
            })
        {
            decls[i].attributed = true;
            self.ready.append(&mut decls[i].waiting);
        }
    }

    fn attribute_all(&mut self) {
        for decl in self.files.values_mut().flatten() {
            decl.attributed = true;
            self.ready.append(&mut decl.waiting);
        }
    }

    fn unattributed_at(&self, file: FileId, at: TextSize) -> Option<usize> {
        let decls = self.files.get(&file)?;
        let end = decls.partition_point(|decl| decl.range.start() <= at);
        decls[..end]
            .iter()
            .enumerate()
            .rev()
            .take_while(|(_, decl)| decl.range.start() == at || decl.reach > at)
            .find(|(_, decl)| {
                !decl.attributed && (at == decl.range.start() || decl.range.contains(at))
            })
            .map(|(i, _)| i)
    }

    fn hold(&mut self, (file, i): (FileId, usize), order: usize, d: Diagnostic) {
        if let Some(decls) = self.files.get_mut(&file) {
            self.waiting_files.entry(file).or_insert(order);
            decls[i].waiting.push((order, d));
        }
    }

    fn take_ready(&mut self) -> Vec<(usize, Diagnostic)> {
        let mut ready = std::mem::take(&mut self.ready);
        ready.sort_by_cached_key(|(order, d)| {
            let file = d.primary.as_ref().map(|label| label.span.file);
            let first = file.and_then(|file| self.waiting_files.get(&file));
            (first.copied(), *order)
        });
        ready
    }

    fn forget_flushed_files(&mut self) {
        let files = &self.files;
        self.waiting_files.retain(|file, _| {
            let decls = files.get(file);
            decls.is_some_and(|decls| decls.iter().any(|decl| !decl.waiting.is_empty()))
        });
    }
}

pub struct Late {
    pub stdout: String,
    pub output: String,
    pub diagnostics: Vec<Diagnostic>,
    pub exit: Option<ExitCode>,
}

type LateHost<'e> = Box<dyn FnOnce() -> Late + 'e>;

pub struct Reporter<'e, 'o, 'w> {
    pub emitter: &'e mut Emitter,
    pub out: &'o mut Output<'w>,
    sources: &'e SourceMap,
    pub(crate) emit_warnings: bool,
    suppress_notes: bool,
    pub lint: LintConfig,
    limits: Limits,
    suppressed_errors: usize,
    suppressed_warnings: usize,
    lint_warnings: LintSet,
    nonlint_warnings: usize,
    reported: FxHashSet<(FileId, u32)>,
    bad_classes: FxHashSet<String>,
    reread_duplicates: FxHashMap<String, Vec<Diagnostic>>,
    missing_outers: std::collections::HashSet<String>,
    imports_seeded: bool,
    speculative_missing: Vec<String>,
    reifiable_reported: bool,
    source_level: FxHashSet<(FileId, &'static str, String)>,
    deprecation: Aggregator,
    removal: Aggregator,
    unchecked: Aggregator,
    compressed: bool,
    decls: Declarations,
    trees: FxHashMap<FileId, merapi_check::Green>,
    suppressed: FxHashMap<FileId, Vec<(TextRange, LintSet)>>,
    preview: Aggregator,
    preview_version: u32,
    pub preview_files: Vec<FileId>,
    pub buffer: Option<Vec<Diagnostic>>,
    pub rewritten: FxHashMap<FileId, FileId>,
    pub processor_messages: Vec<Diagnostic>,
    pub host_refusals: Vec<Diagnostic>,
    pub late: Option<LateHost<'e>>,
    late_exit: Option<ExitCode>,
    pub times: crate::times::Times,
    ecj: Option<crate::ecj::report::EcjReport>,
    pub session: crate::ecj::session::Session,
    expect_keys: Option<Vec<String>>,
    seen_keys: FxHashSet<String>,
    pub(crate) trial: Option<&'e crate::processing::Trial>,
    pub(crate) unprocessed_implicit: Option<merapi_diag::MessageKey>,
}

impl<'e, 'o, 'w> Reporter<'e, 'o, 'w> {
    pub fn new(
        options: &Options,
        emitter: &'e mut Emitter,
        out: &'o mut Output<'w>,
        sources: &'e SourceMap,
    ) -> Reporter<'e, 'o, 'w> {
        Reporter {
            emitter,
            out,
            sources,
            emit_warnings: !options.flags.iter().any(|f| f == "-nowarn"),
            suppress_notes: options
                .flags
                .iter()
                .any(|f| f == "-XDsuppressNotes" || f.starts_with("-XDsuppressNotes=")),
            lint: LintConfig::new(&options.flags, crate::JAVA_FEATURE, crate::JAVA_FEATURE),
            limits: Limits::new(&options.flags),
            suppressed_errors: 0,
            suppressed_warnings: 0,
            lint_warnings: 0,
            nonlint_warnings: 0,
            reported: FxHashSet::default(),
            bad_classes: FxHashSet::default(),
            reread_duplicates: FxHashMap::default(),
            missing_outers: std::collections::HashSet::new(),
            imports_seeded: false,
            speculative_missing: Vec::new(),
            reifiable_reported: false,
            source_level: FxHashSet::default(),
            deprecation: Aggregator::default(),
            removal: Aggregator::default(),
            unchecked: Aggregator::default(),
            compressed: false,
            decls: Declarations::default(),
            trees: FxHashMap::default(),
            suppressed: FxHashMap::default(),
            preview: Aggregator::default(),
            preview_version: 0,
            preview_files: Vec::new(),
            buffer: None,
            rewritten: FxHashMap::default(),
            processor_messages: Vec::new(),
            host_refusals: Vec::new(),
            late: None,
            late_exit: None,
            times: crate::times::Times::new(options.times),
            ecj: options.ecj.clone().map(crate::ecj::report::EcjReport::new),
            session: crate::ecj::session::Session::default(),
            expect_keys: options.expect_keys.clone(),
            seen_keys: FxHashSet::default(),
            trial: None,
            unprocessed_implicit: None,
        }
    }

    pub fn set_javac(&mut self, options: &Options, source: u32, javac: u32) {
        self.lint = LintConfig::new(&options.flags, source, javac);
        self.preview_version = javac;
        self.emit_warnings = self.lint.emit_warnings(&options.flags, javac);
    }

    pub fn set_decls(&mut self, decls: Vec<(FileId, TextRange)>) {
        self.decls.set(decls);
    }

    fn seed_failed_imports(&mut self) {
        use merapi_syntax::ast::AstNode;
        if std::mem::replace(&mut self.imports_seeded, true) || self.ecj.is_some() {
            return;
        }
        for green in self.trees.values() {
            let Some(root) = merapi_syntax::ast::CompilationUnit::cast(
                merapi_syntax::SyntaxNode::new_root(green.clone()),
            ) else {
                continue;
            };
            for import in root.imports() {
                if import.is_static() || import.is_on_demand() || import.is_module() {
                    continue;
                }
                let Some(name) = import.name() else {
                    continue;
                };
                let parts: Vec<String> = name
                    .syntax()
                    .descendants_with_tokens()
                    .filter_map(|e| e.into_token())
                    .filter(|t| t.kind() == merapi_syntax::SyntaxKind::IDENT)
                    .map(|t| t.text().to_string())
                    .collect();
                self.missing_outers.insert(parts.join("/"));
            }
        }
    }

    pub fn add_tree(&mut self, file: FileId, green: &merapi_check::Green) {
        self.trees.entry(file).or_insert_with(|| green.clone());
    }

    fn suppressed_at(&mut self, d: &Diagnostic) -> bool {
        let (Some(category), Some(label)) = (d.lint, &d.primary) else {
            return false;
        };
        let bit = lint::category_bit(category);
        if bit == 0 || !lint::suppressible(category) || lint::flags(d).root {
            return false;
        }
        let file = label.span.file;
        let Some(tree) = self.trees.get(&file) else {
            return false;
        };
        let shown = lint_position(d, label);
        let positions = match d.declared_at {
            Some(declared) if self.preview_version <= 25 => [declared, declared],
            Some(declared) => [declared, shown],
            None => [shown, shown],
        };
        let ranges = self
            .suppressed
            .entry(file)
            .or_insert_with(|| lint::suppression_ranges(tree));
        let deprecation = bit == lint::category_bit("deprecation");
        let within = if self.preview_version < 27 {
            deprecation
        } else {
            deprecation && d.key == cm::HAS_BEEN_DEPRECATED
        };
        let no_effect = d.key == merapi_check::lint_messages::DEPRECATED_ANNOTATION_HAS_NO_EFFECT;
        let matches = |set: LintSet| {
            set & bit != 0
                || within && set & lint::WITHIN_DEPRECATED != 0
                || no_effect && set & lint::DEPRECATED_RECORD_COMPONENT != 0
        };
        let covered = ranges.iter().any(|(range, set)| {
            matches(*set)
                && positions
                    .iter()
                    .any(|at| range.start() == *at || range.contains(*at))
        });
        if covered || self.preview_version <= 25 || !self.rewritten.contains_key(&file) {
            return covered;
        }
        let source = self.sources.get(file);
        let original = |offset| source.origin(offset).and_then(|origin| origin.from);
        positions.into_iter().filter_map(original).any(|at| {
            ranges
                .iter()
                .filter(|(_, set)| matches(*set))
                .any(|(range, _)| {
                    let last = range.end() - merapi_span::TextSize::from(1);
                    original(range.start()).is_some_and(|start| {
                        start == at || start < at && original(last).is_some_and(|end| at <= end)
                    })
                })
        })
    }

    pub fn attributed(&mut self, file: FileId, range: TextRange) {
        self.flush();
        self.decls.attribute(file, range);
    }

    fn awaited_lint(&self, d: &Diagnostic) -> Option<(FileId, usize)> {
        let (Some(category), Some(label)) = (d.lint, &d.primary) else {
            return None;
        };
        if !lint::suppressible(category) || lint::flags(d).root || self.preview_version <= 25 {
            return None;
        }
        let file = label.span.file;
        self.decls
            .unattributed_at(file, lint_position(d, label))
            .map(|i| (file, i))
    }

    pub fn holds_warnings(&self) -> bool {
        self.decls.held != 0
    }

    fn flush_pending(&mut self) {
        let ready = self.decls.take_ready();
        if ready.is_empty() {
            return;
        }
        for (order, d) in ready {
            match self.awaited_lint(&d) {
                Some(decl) => self.decls.hold(decl, order, d),
                None => self.mapped_warning(&d),
            }
        }
        self.decls.forget_flushed_files();
    }

    pub fn flush(&mut self) {
        if let Some(buffered) = self.buffer.take() {
            self.emit(&buffered);
        }
    }

    fn write(&mut self, d: &Diagnostic) {
        if d.severity == Severity::Note && self.suppress_notes {
            return;
        }
        if d.severity == Severity::Warning {
            match d.lint.map(lint::category_bit).filter(|b| *b != 0) {
                Some(bit) => self.lint_warnings |= bit,
                None => self.nonlint_warnings += 1,
            }
        }
        let legacy = (self.preview_version == 17 && self.ecj.is_none())
            .then(|| crate::legacy::jdk_17(d))
            .flatten();
        let d = legacy.as_ref().unwrap_or(d);
        let text = if self.rewritten.is_empty() {
            self.emitter.emit(d, self.sources)
        } else {
            let mapped = crate::processing::to_original(d, &self.rewritten, self.sources);
            self.emitter.emit(&mapped, self.sources)
        };
        let _ = write!(self.out.stderr, "{text}");
    }

    fn passes_lint(&mut self, d: &Diagnostic) -> bool {
        let Some(category) = d.lint else {
            return true;
        };
        let bit = lint::category_bit(category);
        if bit == 0 {
            return true;
        }
        let flags = lint::flags(d);
        if !flags.default_enabled {
            return self.lint.is_enabled(bit);
        }
        if !lint::suppressible(category) {
            return !self.lint.is_disabled(bit);
        }
        true
    }

    fn repeated(&self, d: &Diagnostic) -> bool {
        let file = |d: &Diagnostic| d.primary.as_ref().map(|l| l.span.file);
        crate::ecj::syntax::repeated(d)
            && self.ecj_buffered_errors().iter().any(|(other, _)| {
                merapi_syntax::breaks_the_syntax(other.key) && file(other) == file(d)
            })
    }

    pub fn emit(&mut self, diagnostics: &[Diagnostic]) {
        if let Some(buffer) = &mut self.buffer {
            buffer.extend_from_slice(diagnostics);
            return;
        }
        for d in diagnostics {
            let relocated = if self.ecj.is_none() {
                cm::without_empty_location(d)
            } else {
                None
            };
            let d = relocated.as_ref().unwrap_or(d);
            if self.expect_keys.is_some() {
                let raw = d.key.raw;
                let code = if raw.is_empty() {
                    d.key.code
                } else {
                    raw.split(':').next().unwrap_or(raw).trim_start_matches('(')
                };
                self.seen_keys.insert(code.to_string());
            }
            if self.ecj.is_some() {
                let disabled = d.severity == Severity::Warning
                    && d.lint
                        .map(lint::category_bit)
                        .is_some_and(|bit| bit != 0 && !self.lint.is_enabled(bit));
                if !disabled && !self.repeated(d) {
                    let tree = d
                        .primary
                        .as_ref()
                        .and_then(|l| self.trees.get(&l.span.file));
                    if let Some(ecj) = &mut self.ecj {
                        ecj.collect(d, tree, |file| self.sources.get(file).path().to_path_buf());
                    }
                }
                continue;
            }
            if d.key == cm::CANT_ACCESS_MISSING_OUTER && d.args.is_empty() {
                self.missing_outers
                    .extend(self.speculative_missing.drain(..));
                continue;
            }
            if d.key == cm::CANT_ACCESS_MISSING_OUTER
                || (d.key == cm::CANT_ACCESS_BAD_SOURCE_FILE && d.args.len() > 6)
            {
                self.seed_failed_imports();
                let alternative = |c: &Diagnostic| {
                    c.key == cm::CANT_ACCESS_MISSING_OUTER && !c.args.is_empty()
                        || c.key == cm::CANT_ACCESS_BAD_SOURCE_FILE && c.args.len() > 6
                };
                let chosen = std::iter::once(d)
                    .chain(d.fallback.iter().filter(|c| !c.region && alternative(c)))
                    .find(|c| {
                        c.args
                            .get(5)
                            .is_some_and(|f| !self.missing_outers.contains(f))
                            && (c.key != cm::CANT_ACCESS_BAD_SOURCE_FILE
                                || c.args.get(1).is_some_and(|p| !self.bad_classes.contains(p)))
                    })
                    .cloned();
                if !d.repeat
                    && let Some(completed) = d.args.get(6)
                {
                    self.missing_outers.insert(completed.clone());
                }
                let Some(mut chosen) = chosen else {
                    let otherwise: Vec<Diagnostic> = d
                        .fallback
                        .iter()
                        .filter(|c| c.region || !alternative(c))
                        .cloned()
                        .collect();
                    self.emit(&otherwise);
                    continue;
                };
                if let Some(flat) = chosen.args.get(5) {
                    if d.repeat {
                        self.speculative_missing.push(flat.clone());
                    } else {
                        self.missing_outers.insert(flat.clone());
                    }
                }
                if chosen.key == cm::CANT_ACCESS_BAD_SOURCE_FILE
                    && let Some(path) = chosen.args.get(1)
                {
                    self.bad_classes.insert(path.clone());
                    self.emit_reread_duplicates(path);
                }
                chosen.fallback.clear();
                self.error(&chosen);
                let recovered: Vec<Diagnostic> =
                    d.fallback.iter().filter(|c| c.recovered).cloned().collect();
                self.emit(&recovered);
                continue;
            }
            if d.key == cm::CANT_ACCESS_BAD_SOURCE_FILE
                && let Some(class) = d.args.get(1)
            {
                if !self.bad_classes.insert(class.clone()) {
                    continue;
                }
                self.emit_reread_duplicates(class);
            }
            if d.key == cm::CANT_ACCESS_BAD_CLASS_FILE
                && d.repeat
                && let Some(class) = d.args.get(1)
                && self.bad_classes.contains(class)
            {
                for fallback in &d.fallback {
                    self.error(fallback);
                }
                continue;
            }
            if d.key == cm::CANT_ACCESS_BAD_CLASS_FILE
                && !d.repeat
                && let Some(class) = d.args.get(1)
                && !self.bad_classes.insert(class.clone())
            {
                for fallback in &d.fallback {
                    self.error(fallback);
                }
                continue;
            }
            if source_level_key(d).is_some_and(|k| k == REIFIABLE_INSTANCEOF) {
                if self.reifiable_reported {
                    for fallback in &d.fallback {
                        self.error(fallback);
                    }
                    continue;
                }
                self.reifiable_reported = true;
            }
            if (d.key == cm::PREVIEW_FEATURE_USE || d.key == cm::PREVIEW_FEATURE_USE_PLURAL)
                && let Some(label) = &d.primary
                && !self.preview_files.contains(&label.span.file)
            {
                self.preview_files.push(label.span.file);
            }
            match d.severity {
                Severity::Warning => self.warning(d),
                Severity::Error => self.error(d),
                Severity::Note => {
                    if self.emit_warnings {
                        self.write(d);
                    }
                }
                Severity::Info => self.write(d),
            }
        }
    }

    pub(crate) fn ecj_reports_error(&mut self, d: &Diagnostic) -> bool {
        let tree = d
            .primary
            .as_ref()
            .and_then(|l| self.trees.get(&l.span.file));
        match &mut self.ecj {
            Some(ecj) => {
                ecj.reports_error(d, tree, |file| self.sources.get(file).path().to_path_buf())
            }
            None => d.severity == Severity::Error,
        }
    }

    pub(crate) fn ecj_error_files(&self) -> FxHashSet<FileId> {
        match &self.ecj {
            Some(ecj) => ecj.error_files(),
            None => FxHashSet::default(),
        }
    }

    pub fn reported_bad_class(&self, path: &str) -> bool {
        self.bad_classes.contains(path)
    }

    pub fn set_reread_duplicates(&mut self, duplicates: FxHashMap<String, Vec<Diagnostic>>) {
        self.reread_duplicates = duplicates;
    }

    pub fn emit_reread_duplicates(&mut self, path: &str) {
        if let Some(duplicates) = self.reread_duplicates.remove(path) {
            for d in &duplicates {
                self.error(d);
            }
        }
    }

    pub fn ecj_mentions_type(
        &self,
        qualified: &str,
        simple: &str,
        in_context: impl Fn(FileId) -> bool,
    ) -> bool {
        self.ecj
            .as_ref()
            .is_some_and(|ecj| ecj.mentions_type(qualified, simple, in_context))
    }

    pub fn ecj_retract(&mut self, d: &Diagnostic) {
        if let Some(ecj) = &mut self.ecj {
            ecj.retract(d);
        }
    }

    pub fn missing_outers(&self) -> &std::collections::HashSet<String> {
        &self.missing_outers
    }

    pub(crate) fn ecj_buffered_errors(&self) -> Vec<(Diagnostic, bool)> {
        match &self.ecj {
            Some(ecj) => ecj.buffered_errors(),
            None => Vec::new(),
        }
    }

    pub fn emit_mandatory(&mut self, d: &Diagnostic) {
        if let Some(ecj) = &mut self.ecj {
            ecj.collect(d, None, |file| self.sources.get(file).path().to_path_buf());
            return;
        }
        self.write(d);
    }

    fn warning(&mut self, d: &Diagnostic) {
        if let Some(bit) = d.lint.map(lint::category_bit)
            && bit != 0
            && !self.lint.is_enabled(bit)
            && !lint::flags(d).default_enabled
        {
            return;
        }
        if let Some(decl) = self.awaited_lint(d) {
            let order = self.decls.held;
            self.decls.held += 1;
            self.decls.hold(decl, order, d.clone());
            return;
        }
        self.mapped_warning(d);
    }

    fn mapped_warning(&mut self, d: &Diagnostic) {
        if !self.passes_lint(d) || self.suppressed_at(d) {
            return;
        }
        let flags = lint::flags(d);
        let file = d.primary.as_ref().map(|l| l.span.file);
        if flags.aggregate {
            let bit = d.lint.map_or(0, lint::category_bit);
            let verbose = self.lint.is_enabled(bit);
            let room = self.emitter.warning_count() < self.limits.max_warnings;
            let aggregator = match d.lint {
                Some("deprecation") => Some(&mut self.deprecation),
                Some("removal") => Some(&mut self.removal),
                Some("unchecked") => Some(&mut self.unchecked),
                Some("preview") => Some(&mut self.preview),
                _ => None,
            };
            if let Some(agg) = aggregator
                && !agg.aggregate(file, verbose, room)
            {
                return;
            }
        }
        if flags.strict {
            self.write(d);
            return;
        }
        if self.emit_warnings || flags.mandatory {
            if self.emitter.warning_count() < self.limits.max_warnings {
                self.write(d);
            } else {
                self.suppressed_warnings += 1;
            }
        }
    }

    fn original_position(&self, span: merapi_span::Span) -> (FileId, u32) {
        let start = span.range.start();
        self.rewritten
            .get(&span.file)
            .and_then(|&original| {
                let from = self.sources.get(span.file).origin(start)?.from?;
                Some((original, from.into()))
            })
            .unwrap_or((span.file, start.into()))
    }

    fn error(&mut self, d: &Diagnostic) {
        if d.key == messages::HOST_MESSAGE {
            if d.compressed || d.key.code == cm::COMPRESSED_PROB.code {
                self.compressed = true;
            }
            if self.emitter.error_count() < self.limits.max_errors {
                self.write(d);
            } else {
                self.suppressed_errors += 1;
            }
            return;
        }
        if let Some(label) = &d.primary {
            let position = self.original_position(label.span);
            if !self.reported.insert(position) {
                return;
            }
        }
        if d.primary.is_none()
            && let Some(file) = d.nopos_file
            && !self.reported.insert((file, u32::MAX))
        {
            return;
        }
        if let Some(key) = source_level_key(d)
            && let Some(label) = &d.primary
            && !self.source_level.insert((label.span.file, d.key.code, key))
        {
            return;
        }
        if d.compressed || d.key.code == cm::COMPRESSED_PROB.code {
            self.compressed = true;
        }
        if self.emitter.error_count() < self.limits.max_errors {
            self.write(d);
        } else {
            self.suppressed_errors += 1;
        }
    }

    fn werror_applies(&self, warnings: usize, nonlint: usize, bits: LintSet) -> bool {
        self.emitter.error_count() == 0
            && warnings > 0
            && ((self.lint.werror_nonlint && nonlint > 0) || self.lint.werror & bits != 0)
    }

    pub fn buffered_werror(&mut self) -> bool {
        if self.ecj.is_some() || (!self.lint.werror_nonlint && self.lint.werror == 0) {
            return false;
        }
        if self
            .buffer
            .iter()
            .flatten()
            .any(|d| d.severity == Severity::Error)
        {
            return false;
        }
        let buffered: Vec<Diagnostic> = self
            .buffer
            .iter()
            .flatten()
            .filter(|d| d.severity == Severity::Warning)
            .cloned()
            .collect();
        let (mut warnings, mut nonlint, mut lint_bits) = (
            self.emitter.warning_count(),
            self.nonlint_warnings,
            self.lint_warnings,
        );
        for d in &buffered {
            let bit = d.lint.map_or(0, lint::category_bit);
            let flags = lint::flags(d);
            if (bit != 0 && !self.lint.is_enabled(bit) && !flags.default_enabled)
                || self.awaited_lint(d).is_some()
                || !self.passes_lint(d)
                || self.suppressed_at(d)
            {
                continue;
            }
            let room = warnings < self.limits.max_warnings;
            let aggregated = matches!(
                d.lint,
                Some("deprecation" | "removal" | "unchecked" | "preview")
            );
            if flags.aggregate && aggregated && !(self.lint.is_enabled(bit) && room) {
                continue;
            }
            if !flags.strict && !((self.emit_warnings || flags.mandatory) && room) {
                continue;
            }
            warnings += 1;
            if bit == 0 {
                nonlint += 1;
            } else {
                lint_bits |= bit;
            }
        }
        self.werror_applies(warnings, nonlint, lint_bits)
    }

    pub fn error_count(&mut self) -> usize {
        self.flush();
        if let Some(ecj) = &self.ecj {
            return ecj.error_count();
        }
        self.flush_pending();
        if self.werror_applies(
            self.emitter.warning_count(),
            self.nonlint_warnings,
            self.lint_warnings,
        ) {
            self.write(&Diagnostic::error(messages::WARNINGS_AND_WERROR));
        }
        self.emitter.error_count()
    }

    fn notes(&mut self) {
        let javac = self.preview_version;
        let mut notes = self
            .deprecation
            .notes(&DEPRECATION_NOTES, self.sources, javac);
        notes.extend(self.removal.notes(&REMOVAL_NOTES, self.sources, javac));
        notes.extend(self.unchecked.notes(&UNCHECKED_NOTES, self.sources, javac));
        for d in &notes {
            self.write(d);
        }
    }

    pub fn uses_preview(&mut self, file: FileId) {
        if !self.preview_files.contains(&file) {
            self.preview_files.push(file);
        }
    }

    fn preview_notes(&mut self) {
        let version = self.preview_version.to_string();
        for mut note in self
            .preview
            .notes(&PREVIEW_NOTES, self.sources, self.preview_version)
        {
            if note.key == cm::PREVIEW_FILENAME || note.key == cm::PREVIEW_FILENAME_ADDITIONAL {
                note = note.arg(version.clone());
            } else if note.key != cm::PREVIEW_RECOMPILE {
                note = note.arg(String::new()).arg(version.clone());
            }
            self.write(&note);
        }
    }

    pub fn late_failed(&self) -> bool {
        self.late_exit.is_some()
    }

    pub fn emitted_errors(&self) -> usize {
        self.emitter.error_count()
    }

    pub fn discard_late(&mut self) {
        if let Some(late) = self.late.take() {
            late();
        }
    }

    pub fn drain_late(&mut self) {
        let Some(late) = self.late.take() else {
            return;
        };
        let late = late();
        if !late.stdout.is_empty() {
            let _ = write!(self.out.stdout, "{}", late.stdout);
        }
        if !late.output.is_empty() {
            let _ = write!(self.out.stderr, "{}", late.output);
        }
        self.emit(&late.diagnostics);
        self.late_exit = late.exit;
    }

    pub fn finish(&mut self) -> ExitCode {
        if self.trial.is_some_and(|trial| trial.unsettled()) {
            return ExitCode::Error;
        }
        self.drain_late();
        if let Some(key) = self.unprocessed_implicit.take()
            && self.late_exit.is_none()
            && self.error_count() == 0
        {
            self.emit(&[Diagnostic::warning(key)]);
        }
        if let Some(exit) = self.late_exit {
            self.flush();
            self.times.report(self.out.stderr, "finish");
            return exit;
        }
        self.flush();
        if self.ecj.is_some() {
            return self.finish_ecj();
        }
        self.decls.attribute_all();
        self.error_count();
        self.notes();
        self.preview_notes();
        if std::mem::take(&mut self.compressed) {
            self.write(&Diagnostic::new(Severity::Note, cm::COMPRESSED_DIAGS));
        }
        let _ = write!(self.out.stderr, "{}", self.emitter.summary());
        for (shown, suppressed, key) in [
            (
                self.emitter.error_count(),
                self.suppressed_errors,
                messages::COUNT_ERROR_RECOMPILE,
            ),
            (
                self.emitter.warning_count(),
                self.suppressed_warnings,
                messages::COUNT_WARN_RECOMPILE,
            ),
        ] {
            if suppressed > 0 && !self.emitter.listener() {
                let text = merapi_diag::format_message(
                    key.template(self.emitter.mode()),
                    &[shown.to_string(), (shown + suppressed).to_string()],
                );
                let _ = writeln!(self.out.stderr, "{text}");
            }
        }
        if let Some(want) = &self.expect_keys {
            let missing: Vec<&String> = want
                .iter()
                .filter(|k| !self.seen_keys.contains(k.as_str()))
                .collect();
            if missing.is_empty() {
                let _ = writeln!(self.out.stderr, "all expected diagnostics found");
                self.times.report(self.out.stderr, "finish");
                return ExitCode::Ok;
            }
            let list = missing
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let _ = writeln!(
                self.out.stderr,
                "expected diagnostic keys not found: [{list}]"
            );
            self.times.report(self.out.stderr, "finish");
            return ExitCode::Error;
        }
        self.times.report(self.out.stderr, "finish");
        if self.emitter.error_count() > 0 {
            ExitCode::Error
        } else {
            ExitCode::Ok
        }
    }
}

impl Reporter<'_, '_, '_> {
    fn finish_session(
        &mut self,
        config: &crate::ecj::Config,
        mut shown: String,
        problems: &[crate::ecj::session::Problem],
        extra: &[crate::ecj::session::Problem],
    ) {
        if config.logs_xml() && shown.ends_with('\n') {
            shown.pop();
        }
        let _ = write!(self.out.stderr, "{shown}");
        crate::ecj::session::log_text(config, &shown);
        if !config.reports_session() {
            return;
        }
        let mut files: Vec<FileId> = self.trees.keys().copied().collect();
        files.sort();
        let files: Vec<_> = files
            .into_iter()
            .map(|file| {
                let root = merapi_syntax::SyntaxNode::new_root(self.trees[&file].clone());
                let output = self.session.outputs.get(&file).cloned();
                let output = output.unwrap_or_else(|| config.destination.clone());
                let output = output.filter(|output| output != "none");
                (file, crate::ecj::session::package(&root), output)
            })
            .collect();
        self.session
            .finish(config, self.sources, problems, extra, &files, self.out);
    }

    fn finish_ecj(&mut self) -> ExitCode {
        let Some(mut ecj) = self.ecj.take() else {
            return ExitCode::Ok;
        };
        for (file, tree) in &self.trees {
            ecj.load_suppressions(*file, tree);
        }
        let module_info_files: FxHashSet<FileId> = self
            .trees
            .keys()
            .copied()
            .filter(|file| {
                self.sources
                    .get(*file)
                    .path()
                    .file_name()
                    .is_some_and(|name| name == "module-info.java")
            })
            .collect();
        ecj.set_module_info_files(module_info_files);
        ecj.set_originals(self.rewritten.clone());
        let mut shown = String::new();
        let logged = ecj.config().log.is_some();
        let mut problems = Vec::new();
        for d in ecj.drain(&self.trees, |file| {
            self.sources.get(file).path().to_path_buf()
        }) {
            if d.key == merapi_check::ecj_messages::TASK {
                self.emitter.count_task(d.severity);
            }
            shown += &self.emitter.emit(&d, self.sources);
            if logged {
                let message = self.emitter.message(&d);
                problems.push((d, message));
            }
        }
        let messages = std::mem::take(&mut self.processor_messages);
        if self.emitter.error_count() == 0
            && !messages.iter().any(|d| d.severity == Severity::Error)
        {
            for d in std::mem::take(&mut self.host_refusals) {
                shown += &self.emitter.emit(&d, self.sources);
            }
        }
        let mut extra = Vec::new();
        let mut first = true;
        for d in messages {
            if ecj.ignores_message(&d) {
                continue;
            }
            let file = d.primary.as_ref().map(|l| self.sources.get(l.span.file));
            if d.severity != Severity::Error
                && file.is_some_and(|f| ecj.config().ignores_optional_problems(f.path()))
            {
                continue;
            }
            let d = crate::processing::placed_like_ecj(d, self.sources);
            shown += &self.emitter.emit_extra(&d, self.sources, first);
            if logged {
                let message = self.emitter.message(&d);
                extra.push((d, message));
            }
            first = false;
        }
        shown += &self.emitter.summary();
        let fail_on_warning =
            ecj.config().fail_on_warning && self.emitter.problem_warning_count() > 0;
        if fail_on_warning {
            shown += &crate::ecj::bind("compile.failOnWarning", &[]);
            shown.push('\n');
        }
        self.finish_session(ecj.config(), shown, &problems, &extra);
        self.times.report(self.out.stderr, "finish");
        if self.emitter.error_count() > 0 || fail_on_warning {
            ExitCode::Error
        } else {
            ExitCode::Ok
        }
    }
}

#[cfg(test)]
mod tests {
    use merapi_span::Span;

    use super::*;

    #[test]
    fn limits_like_get_int_option() {
        let flags = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(limit(&flags(&[]), "-Xmaxwarns"), 100);
        assert_eq!(
            limit(&flags(&["-Xmaxwarns", "0"]), "-Xmaxwarns"),
            usize::MAX
        );
        assert_eq!(limit(&flags(&["-Xmaxwarns", "7"]), "-Xmaxwarns"), 7);
        assert_eq!(
            limit(&flags(&["-Xmaxwarns", "99999999999"]), "-Xmaxwarns"),
            100
        );
        assert_eq!(
            limit(
                &flags(&["-Xmaxwarns", "5", "-Xmaxwarns", "x"]),
                "-Xmaxwarns"
            ),
            100
        );
    }

    fn declaration_scenario(seed: u64) -> (Vec<String>, Vec<String>) {
        let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        let mut next = |bound: u32| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 33) as u32 % bound
        };
        let sources = SourceMap::new();
        let files: Vec<FileId> = (0..3)
            .map(|i| sources.add(format!("F{i}.java"), String::new()))
            .collect();
        let mut ranges = Vec::new();
        for _ in 0..12 {
            let file = files[next(3) as usize];
            let start = next(40);
            let end = start + next(16);
            let decl = (file, TextRange::new(start.into(), end.into()));
            ranges.push(decl);
            if next(4) == 0 {
                ranges.push(decl);
            }
        }
        let mut decls = Declarations::default();
        decls.set(ranges.clone());
        let mut model: Vec<(FileId, TextRange, bool)> =
            ranges.iter().map(|&(f, r)| (f, r, false)).collect();
        let mut pending: Vec<(FileId, Vec<(TextSize, String)>)> = Vec::new();
        let (mut expected, mut actual) = (Vec::new(), Vec::new());
        for step in 0..200 {
            if step == 199 {
                model.iter_mut().for_each(|decl| decl.2 = true);
                decls.attribute_all();
            }
            let waits = |model: &[(FileId, TextRange, bool)], file: FileId, at: TextSize| {
                model.iter().any(|(f, range, done)| {
                    !done && *f == file && (at == range.start() || range.contains(at))
                })
            };
            if step < 199 && next(10) == 0 {
                let (file, range) = ranges[next(ranges.len() as u32) as usize];
                for decl in &mut model {
                    if decl.0 == file && decl.1 == range {
                        decl.2 = true;
                    }
                }
                decls.attribute(file, range);
            } else if step < 199 && next(4) != 0 {
                let (file, at) = (files[next(3) as usize], TextSize::from(next(60)));
                let id = step.to_string();
                if waits(&model, file, at) {
                    match pending.iter_mut().find(|(f, _)| *f == file) {
                        Some((_, waiting)) => waiting.push((at, id.clone())),
                        None => pending.push((file, vec![(at, id.clone())])),
                    }
                } else {
                    expected.push(id.clone());
                }
                match decls.unattributed_at(file, at) {
                    Some(i) => {
                        let order = decls.held;
                        decls.held += 1;
                        let d = Diagnostic::new(Severity::Warning, cm::DEPRECATED_RECOMPILE)
                            .arg(id)
                            .at(Span::new(file, TextRange::empty(at)));
                        decls.hold((file, i), order, d);
                    }
                    None => actual.push(id),
                }
            } else {
                for (file, waiting) in &mut pending {
                    waiting.retain(|(at, id)| {
                        let kept = waits(&model, *file, *at);
                        if !kept {
                            expected.push(id.clone());
                        }
                        kept
                    });
                }
                pending.retain(|(_, waiting)| !waiting.is_empty());
                for (order, d) in decls.take_ready() {
                    let span = d.primary.as_ref().unwrap().span;
                    match decls.unattributed_at(span.file, span.range.start()) {
                        Some(i) => decls.hold((span.file, i), order, d),
                        None => actual.push(d.args[0].clone()),
                    }
                }
                decls.forget_flushed_files();
            }
        }
        (expected, actual)
    }

    #[test]
    fn declarations_release_warnings_like_a_replay_by_file() {
        for seed in 1..=500 {
            let (expected, actual) = declaration_scenario(seed);
            assert_eq!(expected, actual, "seed {seed}");
        }
    }
}
