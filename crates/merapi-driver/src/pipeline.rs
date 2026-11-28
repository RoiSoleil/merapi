use std::path::{Path, PathBuf};

use merapi_check::{CheckOptions, ParsedFile, Types};
use merapi_codegen::CodegenOptions;
use merapi_diag::{Diagnostic, Emitter, messages};
use merapi_jimage::Platform;
use merapi_model::{Model, ModelOptions};
use merapi_span::{FileId, SourceMap};
use merapi_syntax::ParseOptions;
use rayon::prelude::*;

use crate::options::Options;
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

fn parse_release(value: &str) -> Option<u32> {
    let v = value.strip_prefix("1.").unwrap_or(value);
    v.parse().ok()
}

fn release_supported(value: &str, home: &Path) -> bool {
    let canonical = value.bytes().all(|b| b.is_ascii_digit()) && !value.starts_with('0');
    let Some(release) = value.parse::<u32>().ok().filter(|_| canonical) else {
        return false;
    };
    let jdk = jdk_feature(home).unwrap_or(JAVA_FEATURE).min(JAVA_FEATURE);
    release == jdk
        || Platform::supported_releases(home)
            .map(|r| r.contains(&release))
            .unwrap_or(false)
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

struct Reporter<'e, 'o, 'w> {
    emitter: &'e mut Emitter,
    out: &'o mut Output<'w>,
    sources: &'e SourceMap,
    nowarn: bool,
    reported: std::collections::HashSet<(merapi_span::FileId, u32)>,
}

impl Reporter<'_, '_, '_> {
    fn emit(&mut self, diagnostics: &[Diagnostic]) {
        for d in diagnostics {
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
            let text = self.emitter.emit(d, self.sources);
            let _ = write!(self.out.stderr, "{text}");
        }
    }

    fn finish(&mut self) -> ExitCode {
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
) -> ExitCode {
    let mut reporter = Reporter {
        emitter,
        out,
        sources,
        nowarn: options.flags.iter().any(|f| f == "-nowarn"),
        reported: std::collections::HashSet::new(),
    };
    let java_home = find_java_home();
    if let (Some(value), Some(home)) = (options.release.as_deref(), java_home.as_deref())
        && !release_supported(value, home)
    {
        reporter.emit(&[Diagnostic::error(messages::RELEASE_NOT_SUPPORTED)
            .arg(value)
            .arg(home.display().to_string())]);
        let _ = write!(reporter.out.stderr, "{}", crate::usage_text(options.mode));
        return ExitCode::CommandLine;
    }
    let mut pool = rayon::ThreadPoolBuilder::new().stack_size(crate::WORKER_STACK_SIZE);
    if let Some(jobs) = options.jobs {
        pool = pool.num_threads(jobs);
    }
    let _ = pool.build_global();
    let parsed = {
        let parsed: Vec<_> = files
            .par_iter()
            .map(|&file| {
                let source = sources.get(file);
                let parse =
                    merapi_syntax::parse_with(source.text(), ParseOptions::for_path(source.path()));
                let diagnostics = parse.diagnostics(file);
                let (green, _, _) = parse.into_parts();
                (
                    ParsedFile {
                        file,
                        path: source.path().to_path_buf(),
                        green,
                    },
                    diagnostics,
                )
            })
            .collect::<Vec<_>>();
        parsed
    };
    let mut syntax_errors = false;
    let mut units = Vec::with_capacity(parsed.len());
    for (unit, diagnostics) in parsed {
        syntax_errors |= !diagnostics.is_empty();
        reporter.emit(&diagnostics);
        units.push(unit);
    }
    if syntax_errors {
        return reporter.finish();
    }
    let Some(java_home) = java_home else {
        reporter.emit(&[Diagnostic::error(messages::NO_JDK)]);
        return reporter.finish();
    };
    let jdk = jdk_feature(&java_home)
        .unwrap_or(JAVA_FEATURE)
        .min(JAVA_FEATURE);
    let release = options.release.as_deref().and_then(parse_release);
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
    let target = release
        .or_else(|| options.target.as_deref().and_then(parse_release))
        .unwrap_or(jdk);
    let major_version = (44 + target) as u16;
    let class_path = if options.class_path.is_empty() {
        match std::env::var_os("CLASSPATH") {
            Some(cp) => std::env::split_paths(&cp).collect(),
            None => vec![PathBuf::from(".")],
        }
    } else {
        options.class_path.clone()
    };
    let model = match Model::new(ModelOptions {
        platform: Some(platform),
        class_path,
    }) {
        Ok(m) => m,
        Err(e) => {
            reporter.emit(&[Diagnostic::error(messages::ERROR_READING_FILE)
                .arg(java_home.display().to_string())
                .arg(e.message)]);
            return reporter.finish();
        }
    };
    let entered = merapi_check::enter(&model, units, CheckOptions { major_version });
    reporter.emit(&entered.diagnostics);
    let sources_db = entered.sources.clone();
    let header_diags = sources_db.complete_all(&model);
    reporter.emit(&header_diags);
    let count = sources_db.classes().len();
    let attributed: Vec<_> = (0..count)
        .into_par_iter()
        .map(|i| merapi_check::attribute(&model, &sources_db, i))
        .collect();
    let types = Types::new(&model, &sources_db.syms);
    let mut todo = Vec::new();
    for a in attributed.into_iter().flatten() {
        reporter.emit(&a.diagnostics);
        if reporter.emitter.error_count() == 0 {
            let flow = merapi_check::flow(&a.unit, &types);
            reporter.emit(&flow);
        }
        if reporter.emitter.error_count() == 0 {
            todo.push(a.unit);
        }
    }
    if reporter.emitter.error_count() > 0 {
        return reporter.finish();
    }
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
                Some(dir) => dir.join(format!("{}.class", unit.name)),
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
    reporter.finish()
}
