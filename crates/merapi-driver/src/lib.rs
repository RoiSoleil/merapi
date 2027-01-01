pub mod argfile;
#[cfg(unix)]
pub mod daemon;
mod ecj;
pub mod encoding;
pub mod env;
mod generation;
mod headers;
mod legacy;
mod lints;
mod modules;
pub mod options;
mod pipeline;
mod present;
mod processing;
mod release;
mod report;
mod times;

pub use pipeline::{in_own_pool, in_own_pool_with};

use std::io::{IsTerminal, Write};
use std::path::Path;

use merapi_diag::{Diagnostic, Emitter, Format, Mode, messages};
use merapi_span::SourceMap;

use crate::encoding::Charset;
use crate::options::{Action, DiagnosticsFormat, Options};

pub const MAIN_STACK_SIZE: usize = merapi_syntax::stack::WORKER;
pub const WORKER_STACK_SIZE: usize = MAIN_STACK_SIZE;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const COMMIT: &str = env!("MERAPI_COMMIT");
pub const JAVA_FEATURE: u32 = 28;

static SERVING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn serving() -> bool {
    SERVING.load(std::sync::atomic::Ordering::Relaxed)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ExitCode {
    Ok,
    Error,
    CommandLine,
    System,
    Abnormal,
    Delegate,
}

impl ExitCode {
    pub fn code(self, mode: Mode) -> i32 {
        match (mode, self) {
            (_, ExitCode::Ok) => 0,
            (Mode::Ecj, _) => -1,
            (_, ExitCode::Error) => 1,
            (_, ExitCode::CommandLine) => 2,
            (_, ExitCode::System) => 3,
            (_, ExitCode::Abnormal) => 4,
            (_, ExitCode::Delegate) => DELEGATE_TO_JAVAC,
        }
    }
}

pub fn mode_from_program(program: &str) -> Mode {
    let stem = Path::new(program)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default();
    match stem {
        "javac" => Mode::Javac,
        "ecj" => Mode::Ecj,
        _ => Mode::Merapi,
    }
}

pub struct Output<'a> {
    pub stdout: &'a mut dyn Write,
    pub stderr: &'a mut dyn Write,
    pub stderr_is_terminal: bool,
}

pub struct LineSeparated<W: Write> {
    inner: W,
    separator: &'static str,
}

impl<W: Write> LineSeparated<W> {
    pub fn new(inner: W, separator: &'static str) -> LineSeparated<W> {
        LineSeparated { inner, separator }
    }

    pub fn platform(inner: W) -> LineSeparated<W> {
        LineSeparated::new(inner, merapi_diag::LINE_SEPARATOR)
    }

    pub fn into_inner(self) -> W {
        self.inner
    }
}

impl<W: Write> Write for LineSeparated<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.separator == "\n" {
            return self.inner.write(buf);
        }
        let mut lines = buf.split(|&b| b == b'\n');
        if let Some(first) = lines.next() {
            self.inner.write_all(first)?;
        }
        for line in lines {
            self.inner.write_all(self.separator.as_bytes())?;
            self.inner.write_all(line)?;
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

fn select_format(mode: Mode, requested: DiagnosticsFormat, terminal: bool, raw: bool) -> Format {
    let color = terminal && crate::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty());
    let format = match requested {
        DiagnosticsFormat::Human => Format::Human { color },
        DiagnosticsFormat::Javac => Format::Javac,
        DiagnosticsFormat::Ecj => Format::Ecj,
        DiagnosticsFormat::Auto => match mode {
            Mode::Merapi if !terminal => Format::Javac,
            _ => Format::for_mode(mode, color),
        },
    };
    if raw && mode == Mode::Javac && format == Format::Javac {
        Format::Raw
    } else {
        format
    }
}

fn raw_diagnostics(args: &[String]) -> bool {
    args.iter().any(|arg| options::is_raw_diagnostics(arg))
}

fn jdk_release(key: &str) -> Option<String> {
    pipeline::find_java_home().and_then(|home| pipeline::release_value(&home, key))
}

fn merapi_version_text(commit: &str) -> String {
    if commit.is_empty() {
        format!("merapi {VERSION}\n")
    } else {
        format!("merapi {VERSION} ({commit})\n")
    }
}

fn version_text(mode: Mode) -> String {
    match mode {
        Mode::Merapi => merapi_version_text(COMMIT),
        Mode::Javac => format!(
            "javac {}\n",
            jdk_release("JAVA_VERSION").unwrap_or_else(|| JAVA_FEATURE.to_string())
        ),
        Mode::Ecj => format!("Eclipse Compiler for Java(TM) (Merapi {VERSION})\n"),
    }
}

fn full_version_text(mode: Mode) -> String {
    match mode {
        Mode::Javac => format!(
            "javac full version \"{}\"\n",
            jdk_release("JAVA_RUNTIME_VERSION")
                .or_else(|| jdk_release("JAVA_VERSION"))
                .unwrap_or_else(|| JAVA_FEATURE.to_string())
        ),
        _ => version_text(mode),
    }
}

pub(crate) fn usage_text(mode: Mode) -> String {
    if pipeline::JAVAX_TOOLS_TASK.with(|t| t.get()) {
        return String::new();
    }
    let program = match mode {
        Mode::Merapi => "merapi",
        Mode::Javac => "javac",
        Mode::Ecj => "ecj",
    };
    format!(
        "Usage: {program} <options> <source files>\nuse --help for a list of possible options\n"
    )
}

fn last_mode(args: &[String]) -> Option<Mode> {
    args.iter()
        .rev()
        .find_map(|arg| arg.strip_prefix("--mode=").and_then(Mode::parse))
}

pub fn requested_jobs(program: &str, args: &[String]) -> Option<usize> {
    let expanded = argfile::expand(args.to_vec()).ok()?;
    let mut all = Vec::new();
    if last_mode(&expanded).unwrap_or(mode_from_program(program)) != Mode::Ecj
        && let Some(value) = crate::env::var_os("JDK_JAVAC_OPTIONS")
        && let Ok(tokens) = argfile::tokenize_env(&value.to_string_lossy())
        && let Ok(tokens) = argfile::expand(tokens)
    {
        all = tokens;
    }
    all.extend(expanded);
    all.iter()
        .rev()
        .find_map(|arg| arg.strip_prefix("--jobs="))
        .and_then(options::parse_jobs)
}

fn last_format(args: &[String]) -> DiagnosticsFormat {
    args.iter()
        .rev()
        .find_map(|arg| match arg.strip_prefix("--diagnostics=")? {
            "human" => Some(DiagnosticsFormat::Human),
            "javac" => Some(DiagnosticsFormat::Javac),
            "ecj" => Some(DiagnosticsFormat::Ecj),
            _ => None,
        })
        .unwrap_or(DiagnosticsFormat::Auto)
}

fn repeated_source(paths: &[std::path::PathBuf]) -> Option<&std::path::PathBuf> {
    let mut ordered: Vec<_> = paths.iter().collect();
    ordered.sort_by_cached_key(|path| {
        let name = path.as_os_str().to_string_lossy();
        (!name.ends_with("module-info.java"), name.into_owned())
    });
    let mut pairs = ordered.windows(2);
    let repeated = pairs.position(|pair| pair[0].as_os_str() == pair[1].as_os_str())?;
    let mut before = ordered[..=repeated].iter();
    before
        .all(|path| path.exists())
        .then_some(ordered[repeated])
}

fn argfile_diagnostic(error: argfile::ArgfileError) -> Diagnostic {
    if error.error.kind() == std::io::ErrorKind::NotFound {
        Diagnostic::error(messages::FILE_NOT_FOUND).arg(merapi_diag::display_path_str(&error.path))
    } else {
        Diagnostic::error(messages::ERROR_READING_FILE)
            .arg(merapi_diag::display_path_str(&error.path))
            .arg(error.error.to_string())
    }
}

enum Trailer {
    None,
    Usage,
    Summary,
}

struct Early<'o, 'w> {
    out: &'o mut Output<'w>,
    sources: SourceMap,
    raw: bool,
}

impl Early<'_, '_> {
    fn fail(
        &mut self,
        mode: Mode,
        format: DiagnosticsFormat,
        diagnostic: &Diagnostic,
        trailer: Trailer,
        code: ExitCode,
    ) -> (ExitCode, Mode) {
        let format = select_format(mode, format, self.out.stderr_is_terminal, self.raw);
        let mut emitter = Emitter::new(mode, format);
        let _ = write!(
            self.out.stderr,
            "{}",
            emitter.emit(diagnostic, &self.sources)
        );
        match trailer {
            Trailer::None => {}
            Trailer::Usage => {
                let _ = write!(self.out.stderr, "{}", usage_text(mode));
            }
            Trailer::Summary => {
                let _ = write!(self.out.stderr, "{}", emitter.summary());
            }
        }
        (code, mode)
    }
}

pub fn run(program: &str, args: Vec<String>, out: &mut Output<'_>) -> (ExitCode, Mode) {
    times::start();
    let _working_dir = pipeline::capture_working_dir();
    let program_mode = mode_from_program(program);
    let raw_mode = last_mode(&args).unwrap_or(program_mode);
    let raw_format = last_format(&args);
    let mut early = Early {
        out,
        sources: SourceMap::new(),
        raw: false,
    };
    let mut args = args;
    let mut launcher_args = Vec::new();
    if raw_mode != Mode::Ecj {
        if raw_mode == Mode::Javac && args.iter().any(|arg| arg == "-J") {
            let _ = writeln!(
                early.out.stderr,
                "Error: The -J option should not be followed by a space."
            );
            return (ExitCode::Error, raw_mode);
        }
        launcher_args = args.extract_if(.., |arg| arg.starts_with("-J")).collect();
    }
    if raw_mode == Mode::Javac && args.iter().all(|arg| arg.starts_with("--mode=")) {
        let _ = write!(early.out.stdout, "{}", include_str!("help/javac-help.txt"));
        return (ExitCode::CommandLine, Mode::Javac);
    }
    let mut ecj_config = None;
    let expanded = if raw_mode == Mode::Ecj {
        match ecj::prepare(args, early.out) {
            ecj::Prepared::Compile(args, config) => {
                ecj_config = Some(std::sync::Arc::new(*config));
                Ok(args)
            }
            ecj::Prepared::Done(code) => return (code, Mode::Ecj),
        }
    } else {
        argfile::expand(args)
    };
    let expanded = match expanded {
        Ok(expanded) => expanded,
        Err(error) => {
            let diagnostic = argfile_diagnostic(error);
            return early.fail(
                raw_mode,
                raw_format,
                &diagnostic,
                Trailer::None,
                ExitCode::System,
            );
        }
    };
    let expanded =
        if ecj_config.is_none() && last_mode(&expanded).unwrap_or(program_mode) == Mode::Ecj {
            match ecj::prepare(expanded, early.out) {
                ecj::Prepared::Compile(args, config) => {
                    ecj_config = Some(std::sync::Arc::new(*config));
                    args
                }
                ecj::Prepared::Done(code) => return (code, Mode::Ecj),
            }
        } else {
            expanded
        };
    let mut mode = last_mode(&expanded).unwrap_or(program_mode);
    let mut all_args = Vec::new();
    if mode != Mode::Ecj
        && let Some(value) = crate::env::var_os("JDK_JAVAC_OPTIONS")
    {
        let value = value.to_string_lossy();
        let tokens = match argfile::tokenize_env(&value) {
            Ok(tokens) => tokens,
            Err(argfile::UnmatchedQuote) => {
                let diagnostic =
                    Diagnostic::error(messages::UNMATCHED_QUOTE).arg("JDK_JAVAC_OPTIONS");
                return early.fail(
                    mode,
                    last_format(&expanded),
                    &diagnostic,
                    Trailer::Usage,
                    ExitCode::CommandLine,
                );
            }
        };
        all_args = match argfile::expand(tokens) {
            Ok(env_args) => env_args,
            Err(error) => {
                let diagnostic = argfile_diagnostic(error);
                return early.fail(
                    mode,
                    last_format(&expanded),
                    &diagnostic,
                    Trailer::None,
                    ExitCode::System,
                );
            }
        };
        mode = last_mode(&expanded)
            .or_else(|| last_mode(&all_args))
            .unwrap_or(program_mode);
    }
    all_args.extend(expanded);
    early.raw = raw_diagnostics(&all_args);
    let requested_format = last_format(&all_args);
    let mut refuse_launcher_args = false;
    if mode == Mode::Javac && all_args.iter().any(|arg| arg.starts_with("-J")) {
        refuse_launcher_args = pipeline::host_javac() >= 18;
        if !refuse_launcher_args {
            all_args.retain(|arg| !arg.starts_with("-J"));
        }
    }
    let mut options = match options::parse_command_line(mode, all_args, refuse_launcher_args) {
        Ok(options) => options,
        Err(diagnostic) => {
            early.raw = false;
            return early.fail(
                mode,
                requested_format,
                &diagnostic,
                Trailer::Usage,
                ExitCode::CommandLine,
            );
        }
    };
    options.flags.extend(launcher_args);
    options.ecj = ecj_config;
    let mode = options.mode;
    print_information(&options.action, mode, early.out.stdout);
    if mode == Mode::Javac
        && let Some(name) = &options.show_class
    {
        show_class(name, early.out.stderr);
    }
    if options.action != Action::Compile && (mode == Mode::Ecj || !options.has_inputs()) {
        return (ExitCode::Ok, mode);
    }
    if options.class_names_refused() && options.plugins.is_empty() {
        if mode == Mode::Javac && !options.modules.module_source_path.is_empty() {
            let home = pipeline::find_java_home();
            let task = pipeline::JAVAX_TOOLS_TASK.with(|slot| slot.get());
            let (validation, outcome) =
                crate::release::validate(&options, pipeline::host_javac(), home.as_deref(), task);
            if !matches!(outcome, crate::release::Outcome::Ok(_)) {
                let format = select_format(
                    mode,
                    options.diagnostics,
                    early.out.stderr_is_terminal,
                    early.raw,
                );
                let mut emitter = Emitter::new(mode, format);
                for diagnostic in &validation {
                    let _ = write!(
                        early.out.stderr,
                        "{}",
                        emitter.emit(diagnostic, &early.sources)
                    );
                }
                return (ExitCode::CommandLine, mode);
            }
        }
        let diagnostic = processing::class_names_refused(&options);
        return early.fail(
            mode,
            options.diagnostics,
            &diagnostic,
            Trailer::Summary,
            ExitCode::Error,
        );
    }
    let charset = match options.encoding.as_deref() {
        None => Charset::Utf8,
        Some(name) => match Charset::for_java_name(name) {
            Some(charset) => charset,
            None => {
                let diagnostic = Diagnostic::error(messages::UNSUPPORTED_ENCODING).arg(name);
                return early.fail(
                    mode,
                    options.diagnostics,
                    &diagnostic,
                    Trailer::Summary,
                    ExitCode::Error,
                );
            }
        },
    };
    let format = select_format(
        mode,
        options.diagnostics,
        early.out.stderr_is_terminal,
        raw_diagnostics(&options.flags),
    );
    let mut emitter = Emitter::new(mode, format);
    configure_hidden(&options, &mut emitter);
    if let Some(listener) = COLLECTING.with(|c| c.get()) {
        emitter.collect(listener);
    }
    let target = options
        .flags
        .windows(2)
        .rev()
        .find(|w| w[0] == "-Xstdout")
        .map(|w| w[1].clone());
    let code = match target {
        Some(path) => {
            let files = std::fs::File::create(&path).and_then(|f| f.try_clone().map(|g| (f, g)));
            match files {
                Ok((out_file, err_file)) => {
                    let mut out_file = LineSeparated::platform(out_file);
                    let mut err_file = LineSeparated::platform(err_file);
                    let mut redirected = Output {
                        stdout: &mut out_file,
                        stderr: &mut err_file,
                        stderr_is_terminal: false,
                    };
                    compile(
                        &options,
                        charset,
                        &early.sources,
                        &mut emitter,
                        &mut redirected,
                    )
                }
                Err(e) => {
                    let diagnostic = Diagnostic::error(messages::ERROR_WRITING_FILE)
                        .arg(path)
                        .arg(e.to_string());
                    let _ = write!(
                        early.out.stderr,
                        "{}",
                        emitter.emit(&diagnostic, &early.sources)
                    );
                    let _ = write!(early.out.stderr, "{}", usage_text(mode));
                    ExitCode::CommandLine
                }
            }
        }
        None => match options.ecj.clone() {
            Some(config) => {
                let mut code = ExitCode::Ok;
                for index in 0..config.repetitions {
                    ecj::session::repetition(&config, index, early.out);
                    if index > 0 {
                        early.sources = SourceMap::new();
                        emitter = Emitter::new(mode, format);
                    }
                    code = compile(&options, charset, &early.sources, &mut emitter, early.out);
                }
                ecj::session::end(&config, early.out);
                code
            }
            None => compile(&options, charset, &early.sources, &mut emitter, early.out),
        },
    };
    let no_exit = options.ecj.as_ref().is_some_and(|config| config.no_exit);
    let code = if no_exit { ExitCode::Ok } else { code };
    if COLLECTING.with(|c| c.get()).is_some() {
        COLLECTED.with(|c| *c.borrow_mut() = emitter.take_collected());
    }
    (code, mode)
}

fn configure_hidden(options: &Options, emitter: &mut Emitter) {
    if options.mode == Mode::Ecj {
        return;
    }
    let mut layout: Option<String> = None;
    let mut args = options.flags.iter();
    while let Some(arg) = args.next() {
        if arg == "--diags" {
            let Some(value) = args.next() else {
                continue;
            };
            for item in value.split(';') {
                if let Some((key, value)) = item.trim().split_once('=')
                    && key.trim() == "layout"
                {
                    layout = Some(value.to_string());
                }
            }
        }
    }
    let formatter = options::formatter_overrides(options);
    if let Some(simple) = formatter.simple {
        emitter.set_simple_names(simple);
    }
    if let Some(where_clauses) = formatter.where_clauses {
        emitter.set_where_clauses(where_clauses);
    }
    if let Some(unique_tvars) = formatter.unique_tvars {
        emitter.set_unique_tvars(unique_tvars);
    }
    if let Some(value) = layout {
        let (pos, nopos, class) = if value == "OLD" {
            ("%f:%l:%_%t%L%m", "%p%L%m", "%f:%_%t%L%m")
        } else {
            let parts: Vec<&str> = value.split('|').collect();
            let default_pos = "%f:%l:%_%p%L%m";
            let default_nopos = "%p%L%m";
            let default_class = "%f:%_%p%L%m";
            (
                parts.first().copied().unwrap_or(default_pos),
                parts.get(1).copied().unwrap_or(default_nopos),
                parts.get(2).copied().unwrap_or(default_class),
            )
        };
        emitter.set_layout(merapi_diag::Layout {
            pos: pos.to_string(),
            nopos: nopos.to_string(),
            class: class.to_string(),
        });
    }
}

fn show_class(name: &str, out: &mut dyn Write) {
    use sha2::{Digest, Sha256};

    let _ = writeln!(out, "javac: show class: {name}");
    let path = format!("{}.class", name.replace('.', "/"));
    let digest = pipeline::find_java_home().and_then(|home| {
        let image = merapi_jimage::JImage::open(home.join("lib/modules")).ok()?;
        let location = image.find_resource("jdk.compiler", &path).ok()??;
        let bytes = image.read(&location).ok()?;
        Some(Sha256::digest(bytes))
    });
    if let Some(digest) = digest {
        let _ = writeln!(out, "  jrt:/jdk.compiler/{path}");
        let _ = writeln!(out, "  SHA-256 checksum: {digest:x}");
    } else {
        let _ = writeln!(out, "  cannot compute digest: class resource unavailable");
    }
}

fn print_information(action: &Action, mode: Mode, out: &mut dyn Write) {
    match action {
        Action::Version => {
            let _ = write!(out, "{}", version_text(mode));
        }
        Action::FullVersion => {
            let _ = write!(out, "{}", full_version_text(mode));
        }
        Action::Help => {
            let text = match mode {
                Mode::Javac => include_str!("help/javac-help.txt").to_string(),
                _ => usage_text(mode),
            };
            let _ = write!(out, "{text}");
        }
        Action::HelpExtra => {
            let _ = write!(out, "{}", include_str!("help/javac-help-extra.txt"));
        }
        Action::HelpLint => {
            let _ = write!(out, "{}", include_str!("help/javac-help-lint.txt"));
        }
        Action::Compile => {}
    }
}

thread_local! {
    pub(crate) static COLLECTING: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    static COLLECTED: std::cell::RefCell<Vec<merapi_diag::Collected>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub(crate) fn in_process() -> bool {
    COLLECTING.with(|c| c.get().is_some())
}

pub struct ApiResult {
    pub exit: i32,
    pub stdout: String,
    pub stderr: String,
    pub diagnostics: Vec<merapi_diag::Collected>,
}

pub const DELEGATE_TO_JAVAC: i32 = 99;

pub fn check_options(args: Vec<String>) -> Option<String> {
    let expanded = match argfile::expand(args) {
        Ok(expanded) => expanded,
        Err(error) => {
            let mut emitter = Emitter::new(Mode::Javac, Format::Javac);
            return Some(emitter.emit(&argfile_diagnostic(error), &SourceMap::new()));
        }
    };
    options::parse(Mode::Javac, expanded)
        .err()
        .map(|diagnostic| {
            let mut emitter = Emitter::new(Mode::Javac, Format::Javac);
            emitter.emit(&diagnostic, &SourceMap::new())
        })
}

pub fn run_api(
    program: &str,
    args: Vec<String>,
    java_home: Option<std::path::PathBuf>,
    listener: bool,
    task: bool,
) -> ApiResult {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    COLLECTING.with(|c| c.set(Some(listener)));
    COLLECTED.with(|c| c.borrow_mut().clear());
    pipeline::JAVA_HOME_OVERRIDE.with(|h| *h.borrow_mut() = java_home);
    pipeline::JAVAX_TOOLS_TASK.with(|t| t.set(task));
    let (code, mode) = {
        let mut output = Output {
            stdout: &mut stdout,
            stderr: &mut stderr,
            stderr_is_terminal: false,
        };
        run(program, args, &mut output)
    };
    COLLECTING.with(|c| c.set(None));
    pipeline::JAVA_HOME_OVERRIDE.with(|h| *h.borrow_mut() = None);
    pipeline::JAVAX_TOOLS_TASK.with(|t| t.set(false));
    ApiResult {
        exit: code.code(mode),
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
        diagnostics: COLLECTED.with(|c| std::mem::take(&mut *c.borrow_mut())),
    }
}

fn compile(
    options: &Options,
    charset: Charset,
    sources: &SourceMap,
    emitter: &mut Emitter,
    out: &mut Output<'_>,
) -> ExitCode {
    let encoding_name = options
        .encoding
        .clone()
        .unwrap_or_else(|| charset.name().to_string());
    if options.mode == Mode::Javac
        && let Some(flag) = lints::invalid_for_javac(&options.flags, pipeline::host_javac())
    {
        let diagnostic = Diagnostic::error(messages::INVALID_FLAG).arg(flag.clone());
        let _ = write!(out.stderr, "{}", emitter.emit(&diagnostic, sources));
        let _ = write!(out.stderr, "{}", usage_text(options.mode));
        return ExitCode::CommandLine;
    }
    if let Err(reason) = modules::module_source_path(&options.modules.module_source_path) {
        let diagnostic = Diagnostic::error(messages::ILLEGAL_ARGUMENT_FOR_OPTION)
            .arg("--module-source-path")
            .arg(reason);
        let _ = write!(out.stderr, "{}", emitter.emit(&diagnostic, sources));
        return ExitCode::CommandLine;
    }
    if let Some(home) = options.modules.system.as_deref()
        && home != "none"
        && !pipeline::valid_system(std::path::Path::new(home))
    {
        let diagnostic = if options.mode == Mode::Ecj {
            let jrt_fs = std::path::Path::new(home).join("lib").join("jrt-fs.jar");
            let failed_init = !jrt_fs.is_file()
                && options
                    .ecj
                    .as_ref()
                    .is_some_and(|config| config.release.is_some())
                && options
                    .release
                    .as_deref()
                    .and_then(|release| release.parse::<u32>().ok())
                    .is_some_and(|release| release < pipeline::host_javac());
            if failed_init {
                let path = pipeline::java_absolute_path(&jrt_fs);
                Diagnostic::error(messages::HOST_MESSAGE)
                    .arg(format!("Failed to init packages for {path}"))
            } else {
                let shown = pipeline::java_file_path(std::path::Path::new(home));
                Diagnostic::error(messages::HOST_MESSAGE).arg(crate::ecj::bind(
                    "configure.invalidSystem",
                    &[shown.as_str()],
                ))
            }
        } else {
            Diagnostic::error(messages::ILLEGAL_ARGUMENT_FOR_OPTION)
                .arg("--system")
                .arg(merapi_diag::display_path_str(home))
        };
        let _ = write!(out.stderr, "{}", emitter.emit(&diagnostic, sources));
        return ExitCode::CommandLine;
    }
    let unique =
        options.modules.module.is_none() && options.mode != Mode::Ecj && options.sources.len() > 1;
    let paths = if let Some(list) = &options.modules.module {
        match modules::module_sources(options, list) {
            Ok(found) => found,
            Err(diagnostic) => {
                let _ = write!(out.stderr, "{}", emitter.emit(&diagnostic, sources));
                return ExitCode::CommandLine;
            }
        }
    } else if unique {
        let mut seen = std::collections::HashSet::new();
        options
            .sources
            .iter()
            .filter(|path| seen.insert(path.as_os_str()))
            .cloned()
            .collect()
    } else {
        options.sources.clone()
    };
    if paths.is_empty() && options.modules.module.is_some() {
        return ExitCode::Ok;
    }
    if paths.is_empty() && options.class_names.is_empty() {
        let java_home = pipeline::find_java_home();
        let jdk = java_home
            .as_deref()
            .and_then(pipeline::jdk_feature)
            .unwrap_or(JAVA_FEATURE)
            .min(JAVA_FEATURE);
        let task = pipeline::JAVAX_TOOLS_TASK.with(|t| t.get());
        let (validation, outcome) =
            crate::release::validate(options, jdk, java_home.as_deref(), task);
        if outcome == crate::release::Outcome::Usage {
            for diagnostic in &validation {
                let _ = write!(out.stderr, "{}", emitter.emit(diagnostic, sources));
            }
            let _ = write!(out.stderr, "{}", usage_text(options.mode));
            return ExitCode::CommandLine;
        }
        let message = if options.mode != Mode::Ecj && options.explicit_processing_requested() {
            messages::NO_SOURCE_FILES_CLASSES
        } else {
            messages::NO_SOURCE_FILES
        };
        let diagnostic = Diagnostic::error(message);
        let _ = write!(out.stderr, "{}", emitter.emit(&diagnostic, sources));
        if options.mode != Mode::Javac {
            let _ = write!(out.stderr, "{}", usage_text(options.mode));
        }
        return ExitCode::CommandLine;
    }
    if options.mode != Mode::Ecj
        && let Some(path) = paths.iter().find(|path| {
            path.extension().is_some_and(|ext| ext == "java")
                && std::fs::metadata(path).is_ok_and(|metadata| metadata.is_dir())
        })
    {
        let diagnostic =
            Diagnostic::error(messages::NOT_A_FILE).arg(merapi_diag::display_path(path));
        let _ = write!(out.stderr, "{}", emitter.emit_plain(&diagnostic, sources));
        let _ = write!(out.stderr, "{}", usage_text(options.mode));
        return ExitCode::CommandLine;
    }
    pipeline::build_pool(options);
    let ecj = options.mode == Mode::Ecj;
    if ecj
        && options.modules.module.is_none()
        && let Some(path) = repeated_source(&paths)
    {
        let path = path.display().to_string();
        let _ = writeln!(out.stderr, "{}", ecj::bind("unit.more", &[&path]));
        return ExitCode::Error;
    }
    let file_charset = |index: usize| {
        options
            .ecj
            .as_ref()
            .and_then(|config| config.encodings.get(index)?.as_deref())
            .and_then(encoding::Charset::for_java_name)
            .unwrap_or(charset)
    };
    let decode = |read: std::io::Result<Vec<u8>>, charset: encoding::Charset| {
        read.map(|bytes| match ecj {
            true => Ok(charset.decode_ecj(&bytes)),
            false => charset.decode_source(&bytes).map_err(|e| (bytes, e)),
        })
    };
    let loaded: Vec<_> = {
        use rayon::prelude::*;
        let mut loaded: Vec<_> = paths
            .into_par_iter()
            .enumerate()
            .map(|(index, path)| {
                let (read, id) = if unique {
                    read_identified(&path)
                } else {
                    (Some(std::fs::read(&path)), None)
                };
                (path, read.map(|read| decode(read, file_charset(index))), id)
            })
            .collect();
        let mut ids = std::collections::HashSet::new();
        if unique
            && !loaded
                .iter()
                .all(|(_, _, id)| id.is_some_and(|id| ids.insert(id)))
        {
            let mut canonical = std::collections::HashSet::new();
            loaded.retain(|(path, _, _)| canonical.insert(crate::pipeline::canonical(path)));
        }
        loaded
            .into_par_iter()
            .map(|(path, read, _)| {
                let read = read.unwrap_or_else(|| decode(std::fs::read(&path), charset));
                (path, read)
            })
            .collect()
    };
    let mut status = ExitCode::Ok;
    let mut files = Vec::with_capacity(loaded.len());
    for (path, read) in loaded {
        let diagnostic = match read {
            Ok(decoded) => match decoded {
                Ok(text) => {
                    files.push(sources.add(path, text));
                    continue;
                }
                Err((bytes, unmappable)) => {
                    let valid = charset
                        .decode(&bytes[..unmappable.offset])
                        .unwrap_or_default();
                    let offset = merapi_span::TextSize::of(valid.as_str());
                    let lossy = charset.decode_lossy(&bytes);
                    let shown = merapi_diag::display_path(&path);
                    let file = sources.add(path, lossy);
                    let span = merapi_span::Span::new(file, merapi_span::TextRange::empty(offset));
                    let diagnostic = Diagnostic::error(messages::UNMAPPABLE_CHARACTER)
                        .arg(format!("{:X}", unmappable.byte))
                        .arg(encoding_name.as_str())
                        .arg(shown)
                        .at(span);
                    let _ = write!(out.stderr, "{}", emitter.emit(&diagnostic, sources));
                    if status == ExitCode::Ok {
                        status = ExitCode::Error;
                    }
                    continue;
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Diagnostic::error(messages::FILE_NOT_FOUND).arg(merapi_diag::display_path(&path))
            }
            Err(error) => Diagnostic::error(messages::ERROR_READING_FILE)
                .arg(merapi_diag::display_path(&path))
                .arg(error.to_string()),
        };
        let _ = write!(out.stderr, "{}", emitter.emit(&diagnostic, sources));
        status = ExitCode::CommandLine;
    }
    if status == ExitCode::CommandLine {
        if options.mode != Mode::Ecj {
            let _ = write!(out.stderr, "{}", usage_text(options.mode));
        }
        if options.action != Action::Compile
            && options.mode != Mode::Ecj
            && files.is_empty()
            && options.class_names.is_empty()
        {
            return ExitCode::Ok;
        }
        return status;
    }
    if status == ExitCode::Error {
        let _ = write!(out.stderr, "{}", emitter.summary());
        return status;
    }
    pipeline::compile(options, &files, sources, emitter, out, charset)
}

type FileId = (u64, [u8; 16]);

fn read_identified(path: &std::path::Path) -> (Option<std::io::Result<Vec<u8>>>, Option<FileId>) {
    #[cfg(unix)]
    if std::fs::metadata(path).is_ok_and(|metadata| !metadata.is_file()) {
        return (None, None);
    }
    let mut file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) => return (Some(Err(error)), None),
    };
    let id = merapi_jimage::file_id(&file);
    let mut bytes = Vec::new();
    let read = std::io::Read::read_to_end(&mut file, &mut bytes).map(|_| bytes);
    (Some(read), id)
}

pub fn main_with_std(program: &str, args: Vec<String>) -> i32 {
    let _teardown = pipeline::SkipTeardown::enable();
    let separator = args
        .iter()
        .rev()
        .find_map(|arg| arg.strip_prefix("-J-Dline.separator="))
        .map(str::to_string);
    let stdout = std::io::stdout();
    let stderr = std::io::stderr();
    let stderr_is_terminal = stderr.is_terminal();
    let mut stdout = match &separator {
        Some(separator) => {
            LineSeparated::new(stdout, Box::leak(separator.clone().into_boxed_str()))
        }
        None => LineSeparated::platform(stdout),
    };
    let mut stderr = match &separator {
        Some(separator) => {
            LineSeparated::new(stderr, Box::leak(separator.clone().into_boxed_str()))
        }
        None => LineSeparated::platform(stderr),
    };
    let mut output = Output {
        stdout: &mut stdout,
        stderr: &mut stderr,
        stderr_is_terminal,
    };
    let (code, mode) = run(program, args, &mut output);
    code.code(mode)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_capture(program: &str, args: &[&str]) -> (ExitCode, Mode, String) {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let mut output = Output {
            stdout: &mut stdout,
            stderr: &mut stderr,
            stderr_is_terminal: false,
        };
        let (code, mode) = run(
            program,
            args.iter().map(|s| s.to_string()).collect(),
            &mut output,
        );
        (code, mode, String::from_utf8(stderr).unwrap())
    }

    #[test]
    fn line_separated_output_translates_every_newline() {
        let mut out = LineSeparated::new(Vec::new(), "\r\n");
        out.write_all(b"p\\H.java:3: error: x\nclass A {}\n^\n")
            .unwrap();
        out.write_all(b"1 error\n").unwrap();
        assert_eq!(
            out.into_inner(),
            b"p\\H.java:3: error: x\r\nclass A {}\r\n^\r\n1 error\r\n"
        );
        let mut out = LineSeparated::new(Vec::new(), "\n");
        out.write_all(b"a\nb\n").unwrap();
        assert_eq!(out.into_inner(), b"a\nb\n");
    }

    #[test]
    fn merapi_version_shows_the_commit() {
        assert_eq!(merapi_version_text(""), format!("merapi {VERSION}\n"));
        assert_eq!(
            merapi_version_text("8639389 2026-11-30"),
            format!("merapi {VERSION} (8639389 2026-11-30)\n")
        );
        assert_eq!(version_text(Mode::Merapi), merapi_version_text(COMMIT));
        let javac = version_text(Mode::Javac);
        assert!(javac.starts_with("javac "), "{javac}");
        assert!(!javac.contains('('), "{javac}");
        assert_eq!(javac.split_whitespace().count(), 2, "{javac}");
    }

    #[test]
    fn parse_errors_use_the_requested_mode() {
        let (code, mode, stderr) = run_capture("merapi", &["--mode=ecj", "-bogus"]);
        assert_eq!(code, ExitCode::Error);
        assert_eq!(mode, Mode::Ecj);
        assert!(
            stderr.starts_with("Unrecognized option : -bogus"),
            "{stderr}"
        );
        assert_eq!(code.code(mode), -1);
    }

    #[test]
    fn requested_jobs_follow_the_last_flag_and_argfiles() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("args");
        std::fs::write(&file, "--jobs=3\nA.java\n").unwrap();
        let argfile = format!("@{}", file.display());
        let args = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(requested_jobs("javac", &args(&["A.java"])), None);
        assert_eq!(
            requested_jobs("javac", &args(&["--jobs=2", "A.java"])),
            Some(2)
        );
        assert_eq!(
            requested_jobs("javac", &args(&["--jobs=2", &argfile])),
            Some(3)
        );
        assert_eq!(
            requested_jobs("javac", &args(&[&argfile, "--jobs=5"])),
            Some(5)
        );
        assert_eq!(requested_jobs("javac", &args(&["--jobs=0"])), None);
        assert_eq!(
            requested_jobs("javac", &args(&["--mode=ecj", "--jobs=4"])),
            Some(4)
        );
    }

    #[test]
    fn mode_from_argfile() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("args");
        std::fs::write(&file, "--mode=ecj\n-bogus\n").unwrap();
        let argfile = format!("@{}", file.display());
        let (_, mode, _) = run_capture("merapi", &[&argfile]);
        assert_eq!(mode, Mode::Ecj);
    }

    #[test]
    fn times_are_reported_on_success_and_on_syntax_errors() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("Good.java");
        std::fs::write(&good, "class Good {}\n").unwrap();
        let bad = dir.path().join("Bad.java");
        std::fs::write(&bad, "class Bad {\n").unwrap();
        let out = dir.path().join("out");
        for (file, code) in [(&good, ExitCode::Ok), (&bad, ExitCode::Error)] {
            let (got, _, stderr) = run_capture(
                "javac",
                &[
                    "--times",
                    "-d",
                    out.to_str().unwrap(),
                    file.to_str().unwrap(),
                ],
            );
            assert_eq!(got, code, "{stderr}");
            assert_eq!(stderr.matches("[merapi times]").count(), 1, "{stderr}");
        }
        let (_, _, stderr) = run_capture(
            "javac",
            &["-d", out.to_str().unwrap(), good.to_str().unwrap()],
        );
        assert!(!stderr.contains("[merapi times]"), "{stderr}");
    }

    #[test]
    fn missing_and_unreadable_files() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("Missing.java");
        let (code, _, stderr) = run_capture("javac", &[missing.to_str().unwrap()]);
        assert_eq!(code, ExitCode::CommandLine);
        assert!(stderr.starts_with("error: file not found: "), "{stderr}");
        assert!(stderr.contains("Usage: javac"), "{stderr}");
        let (_, _, stderr) = run_capture("javac", &[dir.path().to_str().unwrap()]);
        assert!(stderr.starts_with("error: invalid flag: "), "{stderr}");
        let (code, _, stderr) = run_capture("javac", &["Foo"]);
        assert_eq!(code, ExitCode::Error);
        assert!(stderr.ends_with("1 error\n"), "{stderr}");
        assert!(
            stderr.starts_with("error: Class names, 'Foo', are only accepted if annotation processing is explicitly requested"),
            "{stderr}"
        );
    }

    #[test]
    fn latin1_source_is_decoded() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("L.java");
        std::fs::write(&file, b"class L { String s = \"\xe9\"; }").unwrap();
        let (_, _, stderr) = run_capture(
            "javac",
            &["-encoding", "ISO-8859-1", file.to_str().unwrap()],
        );
        assert!(!stderr.contains("error reading"), "{stderr}");
        assert!(!stderr.contains("unmappable"), "{stderr}");
        let (_, _, stderr) = run_capture("javac", &[file.to_str().unwrap()]);
        assert!(
            stderr.contains("unmappable character (0xE9) for encoding UTF-8"),
            "{stderr}"
        );
    }

    #[test]
    fn ecj_flags_before_mode() {
        let (_, mode, stderr) = run_capture("merapi", &["-warn:+null", "--mode=ecj", "Nope.java"]);
        assert_eq!(mode, Mode::Ecj);
        assert!(!stderr.contains("Unrecognized option"), "{stderr}");
    }

    #[test]
    fn unsupported_encoding_once() {
        let (code, _, stderr) = run_capture("javac", &["-encoding", "FOO", "A.java", "B.java"]);
        assert_eq!(code, ExitCode::Error);
        assert_eq!(stderr, "error: unsupported encoding: FOO\n1 error\n");
    }

    #[test]
    fn xstdout_redirects_diagnostics() {
        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join("missing/out.txt");
        let (code, _, stderr) =
            run_capture("javac", &["-Xstdout", bad.to_str().unwrap(), "A.java"]);
        assert_eq!(code, ExitCode::CommandLine);
        assert!(stderr.starts_with("error: error writing "), "{stderr}");
        assert!(stderr.contains("Usage: javac"), "{stderr}");
        let good = dir.path().join("out.txt");
        let (code, _, stderr) = run_capture(
            "javac",
            &["-Xstdout", good.to_str().unwrap(), "Missing-Nope.java"],
        );
        assert_eq!(code, ExitCode::CommandLine);
        assert_eq!(stderr, "");
        let text = std::fs::read_to_string(&good).unwrap();
        assert!(text.starts_with("error: file not found"), "{text}");
    }

    #[test]
    fn missing_argfile() {
        let (code, _, stderr) = run_capture("javac", &["@missing-argfile.txt"]);
        assert_eq!(code, ExitCode::System);
        assert_eq!(stderr, "error: file not found: missing-argfile.txt\n");
    }

    #[test]
    fn missing_option_value() {
        let (_, _, stderr) = run_capture("javac", &["A.java", "-d"]);
        assert!(
            stderr.starts_with("error: -d requires an argument"),
            "{stderr}"
        );
    }
}
