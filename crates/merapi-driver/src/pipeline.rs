use std::path::{Path, PathBuf};

use merapi_check::{CheckOptions, ParsedFile, Types};
use merapi_codegen::CodegenOptions;
use merapi_diag::{Diagnostic, Emitter, messages};
use merapi_jimage::Platform;
use merapi_model::{Model, ModelOptions};
use merapi_span::{FileId, SourceMap};
use merapi_syntax::ParseOptions;
use rayon::prelude::*;

use crate::options::{CompileState, Options};
use crate::{ExitCode, JAVA_FEATURE, Output};

fn is_jdk(home: &Path) -> bool {
    home.join("lib").join("modules").is_file() || home.join("lib").join("ct.sym").is_file()
}

pub fn find_java_home() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("JAVA_HOME") {
        let home = PathBuf::from(home);
        if is_jdk(&home) {
            return Some(home);
        }
    }
    let path = std::env::var_os("PATH")?;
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

fn jdk_feature(home: &Path) -> Option<u32> {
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

fn merge_by_position(syntax: Vec<Diagnostic>, features: Vec<Diagnostic>) -> Vec<Diagnostic> {
    let pos = |d: &Diagnostic| d.primary.as_ref().map(|l| u32::from(l.span.range.start()));
    let mut out = Vec::with_capacity(syntax.len() + features.len());
    let mut features = features.into_iter().peekable();
    for d in syntax {
        while let Some(f) = features.next_if(|f| pos(f) < pos(&d)) {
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
    let mut info = DebugInfo {
        lines: true,
        vars: false,
        source: true,
    };
    for flag in &options.flags {
        if flag == "-g" {
            info = DebugInfo {
                lines: true,
                vars: true,
                source: true,
            };
        } else if flag == "-g:none" {
            info = DebugInfo {
                lines: false,
                vars: false,
                source: false,
            };
        } else if let Some(list) = flag.strip_prefix("-g:") {
            info = DebugInfo {
                lines: false,
                vars: false,
                source: false,
            };
            for item in list.split(',') {
                match item {
                    "lines" => info.lines = true,
                    "vars" => info.vars = true,
                    "source" => info.source = true,
                    _ => {}
                }
            }
        }
    }
    info
}

fn lint_options(options: &Options) -> u8 {
    use merapi_check::lint::category_bit;
    let mut enabled = category_bit("removal")
        | category_bit("options")
        | category_bit("module")
        | category_bit("incubating");
    for flag in &options.flags {
        if flag == "-Xlint" {
            enabled = category_bit("all");
        } else if flag == "-deprecation" {
            enabled |= category_bit("deprecation");
        } else if let Some(list) = flag.strip_prefix("-Xlint:") {
            for item in list.split(',') {
                match item {
                    "none" => enabled = 0,
                    _ => match item.strip_prefix('-') {
                        Some(off) => enabled &= !category_bit(off),
                        None => enabled |= category_bit(item),
                    },
                }
            }
        }
    }
    enabled
}

fn source_level_key(d: &Diagnostic) -> Option<String> {
    use merapi_check::messages as m;
    let code = d.key.code;
    if code == m::CANT_APPLY_DIAMOND_SOURCE.code {
        return Some(String::new());
    }
    [
        m::FEATURE_NOT_SUPPORTED_IN_SOURCE.code,
        m::FEATURE_NOT_SUPPORTED_IN_SOURCE_PLURAL.code,
        m::PREVIEW_FEATURE_DISABLED_PLURAL.code,
    ]
    .contains(&code)
    .then(|| d.args.first().cloned().unwrap_or_default())
}

#[derive(Default)]
struct Aggregator {
    files: Vec<merapi_span::FileId>,
    emitted: bool,
    deferred: bool,
}

struct Reporter<'e, 'o, 'w> {
    emitter: &'e mut Emitter,
    out: &'o mut Output<'w>,
    sources: &'e SourceMap,
    nowarn: bool,
    reported: std::collections::HashSet<(merapi_span::FileId, u32)>,
    source_level: std::collections::HashSet<(merapi_span::FileId, &'static str, String)>,
    lint: u8,
    deprecation: Aggregator,
    unchecked: Aggregator,
    compressed: bool,
    preview: (Vec<merapi_span::FileId>, u32),
    buffer: Option<Vec<Diagnostic>>,
}

impl Reporter<'_, '_, '_> {
    fn flush(&mut self) {
        if let Some(buffered) = self.buffer.take() {
            self.emit(&buffered);
        }
    }

    fn emit(&mut self, diagnostics: &[Diagnostic]) {
        if let Some(buffer) = &mut self.buffer {
            buffer.extend_from_slice(diagnostics);
            return;
        }
        for d in diagnostics {
            if d.severity == merapi_diag::Severity::Warning
                && let Some(category) = d.lint
            {
                let bit = merapi_check::lint::category_bit(category);
                if bit != 0 {
                    let enabled = self.lint & bit != 0;
                    let file = d.primary.as_ref().map(|l| l.span.file);
                    let aggregator = match category {
                        "unchecked" => Some(&mut self.unchecked),
                        "deprecation" => Some(&mut self.deprecation),
                        _ => None,
                    };
                    if let Some(agg) = aggregator {
                        if let Some(file) = file
                            && !agg.files.contains(&file)
                        {
                            agg.files.push(file);
                        }
                        if enabled {
                            agg.emitted = true;
                        } else {
                            agg.deferred = true;
                        }
                    }
                    if !enabled {
                        continue;
                    }
                }
            }
            if self.nowarn && d.severity == merapi_diag::Severity::Warning {
                continue;
            }
            if d.severity == merapi_diag::Severity::Error
                && let Some(label) = &d.primary
                && !self
                    .reported
                    .insert((label.span.file, u32::from(label.span.range.start())))
            {
                continue;
            }
            if let Some(key) = source_level_key(d)
                && let Some(label) = &d.primary
                && !self.source_level.insert((label.span.file, d.key.code, key))
            {
                continue;
            }
            if d.key.code == merapi_check::messages::COMPRESSED_PROB.code {
                self.compressed = true;
            }
            let text = self.emitter.emit(d, self.sources);
            let _ = write!(self.out.stderr, "{text}");
        }
    }

    fn notes(&mut self) {
        let groups = [
            (
                std::mem::take(&mut self.deprecation),
                merapi_check::messages::DEPRECATED_FILENAME,
                merapi_check::messages::DEPRECATED_PLURAL,
                merapi_check::messages::DEPRECATED_RECOMPILE,
            ),
            (
                std::mem::take(&mut self.unchecked),
                merapi_check::messages::UNCHECKED_FILENAME,
                merapi_check::messages::UNCHECKED_PLURAL,
                merapi_check::messages::UNCHECKED_RECOMPILE,
            ),
        ];
        for (agg, single, plural, recompile) in groups {
            if !agg.deferred {
                continue;
            }
            let first = if agg.files.len() == 1 {
                let path = self.sources.get(agg.files[0]).path().display().to_string();
                Diagnostic::new(merapi_diag::Severity::Note, single).arg(path)
            } else {
                Diagnostic::new(merapi_diag::Severity::Note, plural)
            };
            let text = self.emitter.emit(&first, self.sources);
            let _ = write!(self.out.stderr, "{text}");
            if !agg.emitted {
                let d = Diagnostic::new(merapi_diag::Severity::Note, recompile);
                let text = self.emitter.emit(&d, self.sources);
                let _ = write!(self.out.stderr, "{text}");
            }
        }
    }

    fn preview_notes(&mut self) {
        let (files, version) = std::mem::take(&mut self.preview);
        if files.is_empty() {
            return;
        }
        let first = if files.len() == 1 {
            let path = self.sources.get(files[0]).path().display().to_string();
            Diagnostic::new(
                merapi_diag::Severity::Note,
                merapi_check::messages::PREVIEW_FILENAME,
            )
            .arg(path)
            .arg(version.to_string())
        } else {
            Diagnostic::new(
                merapi_diag::Severity::Note,
                merapi_check::messages::PREVIEW_PLURAL,
            )
            .arg(String::new())
            .arg(version.to_string())
        };
        let text = self.emitter.emit(&first, self.sources);
        let _ = write!(self.out.stderr, "{text}");
        let d = Diagnostic::new(
            merapi_diag::Severity::Note,
            merapi_check::messages::PREVIEW_RECOMPILE,
        );
        let text = self.emitter.emit(&d, self.sources);
        let _ = write!(self.out.stderr, "{text}");
    }

    fn finish(&mut self) -> ExitCode {
        self.flush();
        self.notes();
        self.preview_notes();
        if std::mem::take(&mut self.compressed) {
            let d = Diagnostic::new(
                merapi_diag::Severity::Note,
                merapi_check::messages::COMPRESSED_DIAGS,
            );
            let text = self.emitter.emit(&d, self.sources);
            let _ = write!(self.out.stderr, "{text}");
        }
        let _ = write!(self.out.stderr, "{}", self.emitter.summary());
        if self.emitter.error_count() > 0 {
            ExitCode::Error
        } else {
            ExitCode::Ok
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
    let mut reporter = Reporter {
        emitter,
        out,
        sources,
        nowarn: options.flags.iter().any(|f| f == "-nowarn"),
        reported: std::collections::HashSet::new(),
        source_level: std::collections::HashSet::new(),
        lint: lint_options(options),
        deprecation: Aggregator::default(),
        unchecked: Aggregator::default(),
        compressed: false,
        buffer: None,
        preview: (Vec::new(), 0),
    };
    let java_home = find_java_home();
    let jdk = java_home
        .as_deref()
        .and_then(jdk_feature)
        .unwrap_or(JAVA_FEATURE)
        .min(JAVA_FEATURE);
    let (validation, outcome) = crate::release::validate(options, jdk, java_home.as_deref());
    reporter.emit(&validation);
    let levels = match outcome {
        crate::release::Outcome::Ok(levels) => levels,
        crate::release::Outcome::Usage => {
            let _ = write!(reporter.out.stderr, "{}", crate::usage_text(options.mode));
            return ExitCode::CommandLine;
        }
        crate::release::Outcome::Fail => return ExitCode::CommandLine,
    };
    if !options.plugins.is_empty() {
        let missing: Vec<Diagnostic> = options
            .plugins
            .iter()
            .map(|p| Diagnostic::error(messages::PLUGIN_NOT_FOUND).arg(p[0].clone()))
            .collect();
        reporter.emit(&missing);
        return reporter.finish();
    }
    let mut pool = rayon::ThreadPoolBuilder::new().stack_size(crate::WORKER_STACK_SIZE);
    if let Some(jobs) = options.jobs {
        pool = pool.num_threads(jobs);
    }
    let _ = pool.build_global();
    let mut files: Vec<FileId> = files.to_vec();
    let explicit = files.len();
    let mut enter_phase: std::collections::HashSet<FileId> = std::collections::HashSet::new();
    let mut last_all_enter = true;
    let mut known: std::collections::HashMap<PathBuf, Option<FileId>> = files
        .iter()
        .map(|&f| (canonical(sources.get(f).path()), Some(f)))
        .collect();
    let mut parsed_cache: std::collections::HashMap<FileId, (ParsedFile, Vec<Diagnostic>)> =
        std::collections::HashMap::new();
    let mut implicit_diagnostics: Vec<Diagnostic> = Vec::new();
    let mut requested_classes: Vec<(merapi_span::Symbol, FileId)> = Vec::new();
    let mut discovery: Option<std::collections::HashSet<FileId>> = None;
    let source_level = levels.source;
    loop {
        reporter.buffer = Some(Vec::new());
        reporter.emit(&implicit_diagnostics);
        let emitted_implicit = implicit_diagnostics.len();
        let missing: Vec<FileId> = files
            .iter()
            .copied()
            .filter(|f| !parsed_cache.contains_key(f))
            .collect();
        let fresh: Vec<_> = missing
            .par_iter()
            .map(|&file| {
                let source = sources.get(file);
                let parse =
                    merapi_syntax::parse_with(source.text(), ParseOptions::for_path(source.path()));
                let mut diagnostics = parse.diagnostics(file);
                let (green, _, _) = parse.into_parts();
                let root = merapi_syntax::SyntaxNode::new_root(green.clone());
                let features =
                    merapi_check::features::source_diagnostics(file, &root, source_level);
                if !features.is_empty() {
                    diagnostics = merge_by_position(diagnostics, features);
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
            })
            .collect();
        for (file, unit, diagnostics) in fresh {
            parsed_cache.insert(file, (unit, diagnostics));
        }
        let mut syntax_errors = false;
        let mut units = Vec::with_capacity(files.len());
        for file in &files {
            let (unit, diagnostics) = &parsed_cache[file];
            syntax_errors |= !diagnostics.is_empty();
            reporter.emit(diagnostics);
            units.push(ParsedFile {
                file: unit.file,
                path: unit.path.clone(),
                green: unit.green.clone(),
                module: merapi_model::ModuleId::UNNAMED,
            });
        }
        if syntax_errors && options.should_stop.should_stop(CompileState::Enter, true) {
            return reporter.finish();
        }
        let Some(java_home) = java_home.clone() else {
            reporter.emit(&[Diagnostic::error(messages::NO_JDK)]);
            return reporter.finish();
        };
        let release = levels.release;
        let platform = match release {
            Some(r) if r != jdk => Platform::release(&java_home, r),
            _ => Platform::current(&java_home),
        };
        let platform = match platform {
            Ok(p) => p,
            Err(_) => {
                let shown = options.release.clone().unwrap_or_default();
                reporter.emit(&[Diagnostic::error(messages::RELEASE_NOT_SUPPORTED)
                    .arg(shown)
                    .arg(java_home.display().to_string())]);
                return reporter.finish();
            }
        };
        let major_version = (44 + levels.target) as u16;
        let preview = options.flags.iter().any(|f| f == "--enable-preview");
        let source = source_level;
        let class_path = if options.class_path.is_empty() {
            match std::env::var_os("CLASSPATH") {
                Some(cp) => std::env::split_paths(&cp).collect(),
                None => vec![PathBuf::from(".")],
            }
        } else {
            options.class_path.clone()
        };
        let setup = crate::modules::setup(options, &units, explicit);
        let mut model = match Model::new(ModelOptions {
            platform: Some(platform),
            class_path,
            modules: setup.options.clone(),
            multi_release: Some(levels.target),
        }) {
            Ok(m) => m,
            Err(e) => {
                reporter.emit(&[Diagnostic::error(messages::ERROR_READING_FILE)
                    .arg(java_home.display().to_string())
                    .arg(e.message)]);
                return reporter.finish();
            }
        };
        model.set_source_path(
            options.source_path.clone(),
            options.flags.iter().any(|f| f == "-Xprefer:source"),
        );
        let model = model;
        let mut output_modules: std::collections::HashMap<FileId, String> =
            std::collections::HashMap::new();
        for (unit, name) in units.iter_mut().zip(&setup.file_modules) {
            if let Some(name) = name {
                if let Some(id) = model.module(name) {
                    unit.module = id;
                }
                if setup.multi {
                    output_modules.insert(unit.file, name.clone());
                }
            }
        }
        let mut structure = setup.diagnostics.clone();
        structure.extend(crate::modules::graph_diagnostics(options, &model, &units));
        structure.extend(crate::modules::structure_diagnostics(&model, &units));
        reporter.emit(&structure);
        if structure
            .iter()
            .any(|d| d.severity == merapi_diag::Severity::Error)
            && options.should_stop.should_stop(CompileState::Attr, true)
        {
            reporter.flush();
            return reporter.finish();
        }
        for module in &setup.options.source_modules {
            if let Some(id) = model.module(&module.name)
                && model.in_graph(id)
                && !units.iter().any(|u| {
                    u.module == id && u.path.file_name().is_some_and(|n| n == "module-info.java")
                })
                && let Some(path) = module
                    .source_dirs
                    .iter()
                    .map(|d| d.join("module-info.java"))
                    .find(|p| p.is_file())
            {
                model.request_source(merapi_span::Symbol::intern("module-info"), path);
            }
        }
        let file_modules: std::collections::HashMap<FileId, merapi_model::ModuleId> =
            units.iter().map(|u| (u.file, u.module)).collect();
        let entered = merapi_check::enter(
            &model,
            units,
            CheckOptions {
                major_version,
                preview,
                source,
            },
        );
        reporter.emit(&entered.diagnostics);
        let sources_db = entered.sources.clone();
        let header_diags = sources_db.complete_all(&model);
        reporter.emit(&header_diags);
        let header_requests: std::collections::HashSet<PathBuf> = model
            .requested_sources()
            .into_iter()
            .map(|(_, p)| canonical(&p))
            .collect();
        let count = sources_db.classes().len();
        let mtypes = merapi_types::Types::new(&model);
        let implicit: std::collections::HashSet<FileId> =
            files[explicit..].iter().copied().collect();
        let implicit_none = options.implicit == Some(crate::options::Implicit::None);
        let skipped = if implicit_none {
            skipped_implicit(&model, &sources_db, &enter_phase)
        } else {
            vec![false; count]
        };
        let attributed: Vec<_> = (0..count)
            .into_par_iter()
            .map(|i| {
                if skipped[i] {
                    return None;
                }
                if let Some(only) = &discovery {
                    let file = sources_db.files[sources_db.classes()[i].file].file;
                    if !only.contains(&file) {
                        return None;
                    }
                }
                merapi_check::attribute(&model, Some(&mtypes), &sources_db, i)
            })
            .collect();
        let mut added = std::collections::HashSet::new();
        let mut all_enter = true;
        for (name, path) in model.requested_sources() {
            let key = canonical(&path);
            if let Some(entry) = known.get(&key) {
                if let Some(file) = *entry
                    && !requested_classes.contains(&(name, file))
                {
                    requested_classes.push((name, file));
                }
                continue;
            }
            known.insert(key.clone(), None);
            let shown = path.display().to_string();
            let bytes = match std::fs::read(&path) {
                Ok(bytes) => bytes,
                Err(e) => {
                    implicit_diagnostics.push(
                        Diagnostic::error(messages::ERROR_READING_FILE)
                            .arg(shown)
                            .arg(e.to_string()),
                    );
                    continue;
                }
            };
            let file = match charset.decode(&bytes) {
                Ok(text) => sources.add(path.clone(), text),
                Err(unmappable) => {
                    let valid = charset
                        .decode(&bytes[..unmappable.offset])
                        .unwrap_or_default();
                    let offset = merapi_span::TextSize::of(valid.as_str());
                    let file = sources.add(path.clone(), charset.decode_lossy(&bytes));
                    let span = merapi_span::Span::new(file, merapi_span::TextRange::empty(offset));
                    implicit_diagnostics.push(
                        Diagnostic::error(messages::UNMAPPABLE_CHARACTER)
                            .arg(format!("{:X}", unmappable.byte))
                            .arg(charset.name())
                            .arg(shown)
                            .at(span),
                    );
                    file
                }
            };
            files.push(file);
            known.insert(key.clone(), Some(file));
            requested_classes.push((name, file));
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
        if discovery.take().is_some() {
            continue;
        }
        reporter.emit(&implicit_diagnostics[emitted_implicit..]);
        reporter.flush();
        for (name, file) in &requested_classes {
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
                reporter.emit(&[Diagnostic::error(messages::BAD_SOURCE_FILE)
                    .arg(name.as_str().rsplit('/').next().unwrap_or_default())
                    .arg(sources.get(*file).path().display().to_string())
                    .arg(name.as_str().replace('/', "."))]);
            }
        }
        let types = Types::with(&model, &sources_db.syms, Some(&mtypes));
        let mut todo = Vec::new();
        let attributed: Vec<_> = attributed.into_iter().flatten().collect();
        for a in &attributed {
            reporter.emit(&a.annotate_diagnostics);
        }
        for a in &attributed {
            reporter.emit(&a.validate_diagnostics);
        }
        for a in attributed {
            reporter.emit(&a.diagnostics);
            let stop = |state, errors: usize| options.should_stop.should_stop(state, errors > 0);
            if !stop(CompileState::Flow, reporter.emitter.error_count()) {
                let flow = merapi_check::flow_nest(&a.units, &types);
                reporter.emit(&flow);
            }
            if reporter.emitter.error_count() == 0 && !stop(CompileState::TransTypes, 0) {
                for mut unit in a.units {
                    if implicit_none && implicit.contains(&unit.file) {
                        continue;
                    }
                    if unit.name.as_str().ends_with("/package-info")
                        && !needs_package_info(&model, &unit, options.pkginfo)
                    {
                        continue;
                    }
                    merapi_check::translate_class(&types, &mut unit);
                    merapi_check::transpatterns::trans_patterns(&types, &mut unit, major_version);
                    todo.push(unit);
                }
            }
        }
        if reporter.emitter.error_count() > 0 {
            return reporter.finish();
        }
        let mut preview_files: Vec<merapi_span::FileId> = Vec::new();
        for u in todo.iter().filter(|u| u.preview) {
            if !preview_files.contains(&u.file) {
                preview_files.push(u.file);
            }
        }
        for u in todo.iter_mut() {
            u.preview = preview_files.contains(&u.file);
        }
        if !preview_files.is_empty() {
            reporter.preview = (preview_files, jdk);
        }
        let mut nests: Vec<Vec<merapi_check::ir::ClassUnit>> = Vec::new();
        let mut nest_of: std::collections::HashMap<merapi_model::ClassId, usize> =
            std::collections::HashMap::new();
        for unit in todo {
            let key = unit.nest.host.unwrap_or(unit.class);
            let slot = *nest_of.entry(key).or_insert_with(|| {
                nests.push(Vec::new());
                nests.len() - 1
            });
            nests[slot].push(unit);
        }
        nests
            .par_iter_mut()
            .for_each(|units| merapi_check::lower_nest(&model, units, major_version));
        for units in nests.iter_mut() {
            for unit in units.iter_mut() {
                merapi_check::lambda_to_method::lambda_to_method(&types, unit, major_version);
            }
        }
        nests
            .par_iter_mut()
            .for_each(|units| merapi_check::private_access(&model, units, major_version < 55));
        let todo: Vec<merapi_check::ir::ClassUnit> = nests.into_iter().flatten().collect();
        let debug = debug_info(options);
        let opts = CodegenOptions {
            major_version,
            lines: debug.lines,
            vars: debug.vars,
            source: debug.source,
        };
        let output_dir = options.output_dir.clone();
        let results: Vec<_> = todo
            .par_iter()
            .map(|unit| {
                let source = sources.get(unit.file);
                let bytes = merapi_codegen::generate(&model, unit, &source, &opts);
                let path = match &output_dir {
                    Some(dir) => match output_modules.get(&unit.file) {
                        Some(module) => dir.join(module).join(format!("{}.class", unit.name)),
                        None => dir.join(format!("{}.class", unit.name)),
                    },
                    None => source
                        .path()
                        .parent()
                        .unwrap_or(Path::new("."))
                        .join(format!(
                            "{}.class",
                            unit.name.as_str().rsplit('/').next().unwrap_or_default()
                        )),
                };
                let written = bytes.map(|bytes| {
                    if let Some(parent) = path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    std::fs::write(&path, bytes)
                });
                (unit.name, path, written)
            })
            .collect();
        for (name, path, result) in results {
            match result {
                Ok(Ok(())) => {}
                Ok(Err(e)) => reporter.emit(&[Diagnostic::error(messages::CANT_WRITE)
                    .arg(path.display().to_string())
                    .arg(e.to_string())]),
                Err(e) => reporter.emit(&[Diagnostic::error(messages::CODEGEN_FAILED)
                    .arg(name.as_str().replace('/', "."))
                    .arg(e.to_string())]),
            }
        }
        return reporter.finish();
    }
}

fn skipped_implicit(
    model: &Model,
    sources: &merapi_check::Sources,
    enter_phase: &std::collections::HashSet<FileId>,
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

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}
