use std::path::PathBuf;

use merapi_diag::{Diagnostic, MessageKey, Mode, messages};
use merapi_syntax::unicode::{is_java_identifier_part, is_java_identifier_start};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DiagnosticsFormat {
    Auto,
    Human,
    Javac,
    Ecj,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Compile,
    Version,
    FullVersion,
    Help,
    HelpExtra,
    HelpLint,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CompileState {
    Init,
    Parse,
    Enter,
    Process,
    Attr,
    Flow,
    Warn,
    TransTypes,
    TransPatterns,
    Lower,
    Unlambda,
    Generate,
}

impl CompileState {
    pub(crate) fn name(self) -> &'static str {
        match self {
            CompileState::Init => "INIT",
            CompileState::Parse => "PARSE",
            CompileState::Enter => "ENTER",
            CompileState::Process => "PROCESS",
            CompileState::Attr => "ATTR",
            CompileState::Flow => "FLOW",
            CompileState::Warn => "WARN",
            CompileState::TransTypes => "TRANSTYPES",
            CompileState::TransPatterns => "TRANSPATTERNS",
            CompileState::Lower => "LOWER",
            CompileState::Unlambda => "UNLAMBDA",
            CompileState::Generate => "GENERATE",
        }
    }

    fn parse(name: &str) -> Option<CompileState> {
        Some(match name {
            "INIT" => CompileState::Init,
            "PARSE" => CompileState::Parse,
            "ENTER" => CompileState::Enter,
            "PROCESS" => CompileState::Process,
            "ATTR" => CompileState::Attr,
            "FLOW" => CompileState::Flow,
            "WARN" => CompileState::Warn,
            "TRANSTYPES" => CompileState::TransTypes,
            "TRANSPATTERNS" => CompileState::TransPatterns,
            "LOWER" => CompileState::Lower,
            "UNLAMBDA" => CompileState::Unlambda,
            "GENERATE" => CompileState::Generate,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShouldStop {
    pub if_error: CompileState,
    pub if_no_error: CompileState,
}

impl Default for ShouldStop {
    fn default() -> ShouldStop {
        ShouldStop {
            if_error: CompileState::Init,
            if_no_error: CompileState::Generate,
        }
    }
}

impl ShouldStop {
    pub fn should_stop(&self, state: CompileState, errors: bool) -> bool {
        let policy = if errors {
            self.if_error
        } else {
            self.if_no_error
        };
        state > policy
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PkgInfo {
    Always,
    Legacy,
    NonEmpty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Implicit {
    Class,
    None,
}

#[derive(Clone, Debug)]
pub struct Options {
    pub mode: Mode,
    pub action: Action,
    pub diagnostics: DiagnosticsFormat,
    pub jobs: Option<usize>,
    pub times: bool,
    pub output_dir: Option<PathBuf>,
    pub class_path: Vec<PathBuf>,
    pub release: Option<String>,
    pub source: Option<String>,
    pub target: Option<String>,
    pub encoding: Option<String>,
    pub flags: Vec<String>,
    pub sources: Vec<PathBuf>,
    pub class_names: Vec<String>,
    pub source_path: Option<Vec<PathBuf>>,
    pub source_output: Option<PathBuf>,
    pub module_version: Option<String>,
    pub default_module_for_created_files: Option<String>,
    pub should_stop: ShouldStop,
    pub pkginfo: PkgInfo,
    pub implicit: Option<Implicit>,
    pub modules: ModuleOptions,
    pub boot_class_path: Option<Vec<PathBuf>>,
    pub boot_prepend: Vec<PathBuf>,
    pub boot_append: Vec<PathBuf>,
    pub plugins: Vec<Vec<String>>,
    pub fail_complete: Vec<String>,
    pub show_class: Option<String>,
    pub string_concat_inline: bool,
    pub expect_keys: Option<Vec<String>>,
    pub annotated: bool,
    pub args: Vec<String>,
    pub search_paths: Vec<(SearchPathKind, String)>,
    pub ecj: Option<std::sync::Arc<crate::ecj::Config>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchPathKind {
    Class,
    Source,
    Processor,
    ProcessorModule,
    Module,
    UpgradeModule,
}

impl SearchPathKind {
    fn of(option: &str) -> Option<SearchPathKind> {
        Some(match option {
            "-cp" | "-classpath" | "--class-path" => SearchPathKind::Class,
            "-sourcepath" | "--source-path" => SearchPathKind::Source,
            "-processorpath" | "--processor-path" => SearchPathKind::Processor,
            "--processor-module-path" => SearchPathKind::ProcessorModule,
            "-p" | "--module-path" => SearchPathKind::Module,
            "--upgrade-module-path" => SearchPathKind::UpgradeModule,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct ModuleOptions {
    pub module_path: Option<Vec<PathBuf>>,
    pub module_source_path: Vec<String>,
    pub upgrade_module_path: Option<Vec<PathBuf>>,
    pub system: Option<String>,
    pub add_modules: Vec<String>,
    pub limit_modules: Vec<String>,
    pub add_exports: Vec<String>,
    pub add_opens: Vec<String>,
    pub add_reads: Vec<String>,
    pub patch_module: Vec<String>,
    pub module: Option<String>,
    pub boot_class_path: Vec<&'static str>,
}

const JAVAC_VALUE_OPTIONS: &[&str] = &[
    "-d",
    "-s",
    "-h",
    "-cp",
    "-classpath",
    "--class-path",
    "-sourcepath",
    "--source-path",
    "-p",
    "--module-path",
    "--module-source-path",
    "--upgrade-module-path",
    "--system",
    "--add-modules",
    "--limit-modules",
    "--add-exports",
    "--add-reads",
    "--patch-module",
    "--add-opens",
    "-m",
    "--module",
    "--release",
    "-source",
    "--source",
    "-target",
    "--target",
    "-encoding",
    "-processor",
    "-processorpath",
    "--processor-path",
    "--processor-module-path",
    "-bootclasspath",
    "--boot-class-path",
    "-extdirs",
    "-endorseddirs",
    "--default-module-for-created-files",
    "-Xmaxerrs",
    "-Xmaxwarns",
    "-Xstdout",
    "--module-version",
    "--should-stop",
    "-profile",
    "--debug",
    "--diags",
    "--multi-release",
    "--preview-mode",
];

const JAVAC_FLAGS: &[&str] = &[
    "-g",
    "-g:none",
    "-nowarn",
    "-verbose",
    "-deprecation",
    "-parameters",
    "-Xlint",
    "-Xdoclint",
    "-Werror",
    "--enable-preview",
    "-XDrawDiagnostics",
    "-Xprint",
    "-implicit:none",
    "-implicit:class",
    "-proc:none",
    "-proc:only",
    "-proc:full",
    "-Xpkginfo:always",
    "-Xpkginfo:legacy",
    "-Xpkginfo:nonempty",
    "-Xprefer:source",
    "-Xprefer:newer",
    "-Xdiags:compact",
    "-Xdiags:verbose",
    "-XprintRounds",
    "-XprintProcessorInfo",
    "-XXuserPathsFirst",
    "--disable-line-doc-comments",
    "--inherit-runtime-environment",
    "-moreinfo",
    "-prompt",
    "-doe",
    "-printsource",
    "-warnunchecked",
    "-O",
    "-Xjcov",
];

pub(crate) const PROCESSING_OPTION: &str = "-XDmerapi.processing=";

pub fn is_raw_diagnostics(arg: &str) -> bool {
    arg.strip_prefix("-XDrawDiagnostics")
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('='))
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FormatterOverrides {
    pub simple: Option<bool>,
    pub where_clauses: Option<bool>,
    pub unique_tvars: Option<bool>,
}

pub fn formatter_overrides(options: &Options) -> FormatterOverrides {
    let mut overrides = FormatterOverrides::default();
    let mut i = 0;
    while i < options.flags.len() {
        if options.flags[i] != "--diags" {
            i += 1;
            continue;
        }
        let Some(value) = options.flags.get(i + 1) else {
            break;
        };
        i += 2;
        for item in value.split(';') {
            let Some((key, value)) = item.trim().split_once('=') else {
                continue;
            };
            if key.trim() != "formatterOptions" {
                continue;
            }
            overrides = FormatterOverrides::default();
            for token in value.split(',') {
                match token {
                    "-simpleNames" => overrides.simple = Some(false),
                    "simpleNames" => overrides.simple = Some(true),
                    "-where" => overrides.where_clauses = Some(false),
                    "where" => overrides.where_clauses = Some(true),
                    "-disambiguateTvars" => overrides.unique_tvars = Some(false),
                    "disambiguateTvars" => overrides.unique_tvars = Some(true),
                    _ => {}
                }
            }
        }
    }
    overrides
}

const JAVAC_FLAG_PREFIXES: &[&str] = &[
    "-g:",
    "-Xlint:",
    "-Xdoclint:",
    "-Werror:",
    "-Xdoclint/package:",
    "-Djava.ext.dirs=",
    "-Djava.endorsed.dirs=",
    "-A",
    "-J",
    "-XD",
    "-Xplugin:",
    "-Xbootclasspath:",
    "-Xbootclasspath/a:",
    "-Xbootclasspath/p:",
];

const ECJ_VALUE_OPTIONS: &[&str] = &["-properties", "-log", "-repeat", "-maxProblems"];

const JAVA_KEYWORDS: &[&str] = &[
    "abstract",
    "assert",
    "boolean",
    "break",
    "byte",
    "case",
    "catch",
    "char",
    "class",
    "const",
    "continue",
    "default",
    "do",
    "double",
    "else",
    "enum",
    "extends",
    "final",
    "finally",
    "float",
    "for",
    "goto",
    "if",
    "implements",
    "import",
    "instanceof",
    "int",
    "interface",
    "long",
    "native",
    "new",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "short",
    "static",
    "strictfp",
    "super",
    "switch",
    "synchronized",
    "this",
    "throw",
    "throws",
    "transient",
    "try",
    "void",
    "volatile",
    "while",
    "true",
    "false",
    "null",
    "_",
];

fn is_identifier(part: &str) -> bool {
    let mut chars = part.chars();
    chars.next().is_some_and(is_java_identifier_start)
        && chars.all(is_java_identifier_part)
        && !JAVA_KEYWORDS.contains(&part)
}

fn is_processor_key(key: &str) -> bool {
    key.split('.')
        .all(|part| JAVA_KEYWORDS.contains(&part) || is_identifier(part))
}

pub(crate) fn is_name(text: &str) -> bool {
    text.split('.').all(is_identifier)
}

pub(crate) fn is_name_for_source(text: &str, source: u32) -> bool {
    text.split('.').all(|part| {
        let mut chars = part.chars();
        chars.next().is_some_and(is_java_identifier_start)
            && chars.all(is_java_identifier_part)
            && !(JAVA_KEYWORDS.contains(&part) && !(source < 9 && part == "_"))
    })
}

fn is_class_name(text: &str) -> bool {
    match text.split_once('/') {
        Some((module, class)) => is_name(module) && is_name(class),
        None => is_name(text),
    }
}

const INFORMATION_FLAGS: &[&str] = &[
    "-version",
    "--version",
    "-help",
    "--help",
    "-?",
    "-X",
    "--help-extra",
    "--help-lint",
    "-fullversion",
    "--full-version",
];

const ECJ_FLAG_PREFIXES: &[&str] = &[
    "-warn:",
    "-err:",
    "-info:",
    "-proceedOnError",
    "-properties",
    "-1.",
];

fn valid_choice_flag(arg: &str) -> bool {
    if let Some(list) = arg
        .strip_prefix("-Xlint:")
        .or_else(|| arg.strip_prefix("-Werror:"))
    {
        return crate::lints::valid_choices(list);
    }
    if arg != "-g:none"
        && let Some(list) = arg.strip_prefix("-g:")
    {
        return crate::lints::split_choices(list)
            .into_iter()
            .all(|item| matches!(item, "lines" | "vars" | "source"));
    }
    if let Some(list) = arg.strip_prefix("-Xdoclint:") {
        return crate::lints::split_choices(list)
            .into_iter()
            .all(valid_doclint_choice);
    }
    if let Some(list) = arg.strip_prefix("-Xdoclint/package:") {
        return crate::lints::split_choices(list)
            .into_iter()
            .all(valid_doclint_package);
    }
    true
}

fn valid_doclint_choice(item: &str) -> bool {
    let item = item.trim().to_lowercase();
    if item == "none" || item == "stats" {
        return true;
    }
    let (group, access) = match item.split_once('/') {
        Some((group, access)) => (group, Some(access)),
        None => (item.as_str(), None),
    };
    let known = |group: &str| {
        matches!(
            group,
            "accessibility" | "html" | "missing" | "syntax" | "reference"
        )
    };
    (group == "all" || known(group.strip_prefix('-').unwrap_or(group)))
        && access.is_none_or(|a| matches!(a, "public" | "protected" | "package" | "private"))
}

fn valid_doclint_package(item: &str) -> bool {
    let item = item.strip_prefix('-').unwrap_or(item);
    item.is_empty() || item == "*" || is_name(item.strip_suffix(".*").unwrap_or(item))
}

pub(crate) fn parse_jobs(value: &str) -> Option<usize> {
    value.parse().ok().filter(|jobs| *jobs > 0)
}

fn invalid(key: MessageKey, arg: impl Into<String>) -> Box<Diagnostic> {
    Box::new(Diagnostic::error(key).arg(arg))
}

fn valid_module_version(v: &str) -> bool {
    if !v.starts_with(|c: char| c.is_ascii_digit()) {
        return false;
    }
    let Some(sep) = v.find(['-', '+']) else {
        return true;
    };
    let rest = &v[sep + 1..];
    if rest.is_empty() {
        return false;
    }
    if v.as_bytes()[sep] == b'-'
        && let Some(plus) = rest.find('+')
    {
        return plus + 1 < rest.len();
    }
    true
}

fn plugin_words(value: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut in_space = false;
    for c in value.chars() {
        if c.is_whitespace() {
            if !in_space {
                words.push(std::mem::take(&mut current));
                in_space = true;
            }
        } else {
            in_space = false;
            current.push(c);
        }
    }
    words.push(current);
    while words.len() > 1 && words.last().is_some_and(String::is_empty) {
        words.pop();
    }
    words
}

fn module_list(value: &str) -> bool {
    !value.trim_start_matches(',').is_empty()
}

fn add_reads_form(value: &str) -> bool {
    value
        .split_once('=')
        .is_some_and(|(module, targets)| !module.is_empty() && module_list(targets))
}

fn add_exports_form(value: &str) -> bool {
    value.split_once('/').is_some_and(|(module, rest)| {
        !module.is_empty()
            && rest
                .split_once('=')
                .is_some_and(|(package, targets)| !package.is_empty() && module_list(targets))
    })
}

fn patch_form(value: &str) -> bool {
    value.split_once('=').is_some_and(|(module, paths)| {
        !module.is_empty() && !module.contains('/') && module_list(paths)
    })
}

fn check_value(option: &str, value: &str, ok: bool) -> Result<(), Box<Diagnostic>> {
    if value.is_empty() {
        return Err(invalid(messages::NO_VALUE_FOR_OPTION, option));
    }
    if !ok {
        return Err(Box::new(
            Diagnostic::error(messages::BAD_VALUE_FOR_OPTION)
                .arg(option)
                .arg(value),
        ));
    }
    Ok(())
}

fn specific_module(value: &str) -> Option<&str> {
    let (name, _) = value.split_once('=')?;
    (!name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '$' | '_' | '.')))
    .then_some(name)
}

fn check_module_source_path(
    option: &str,
    value: &str,
    previous: &[String],
) -> Result<(), Box<Diagnostic>> {
    if value.is_empty() {
        return Err(invalid(messages::NO_VALUE_FOR_OPTION, option));
    }
    if previous.is_empty() {
        return Ok(());
    }
    match specific_module(value) {
        Some(module) => {
            if previous.iter().any(|p| specific_module(p) == Some(module)) {
                return Err(invalid(
                    messages::REPEATED_VALUE_FOR_MODULE_SOURCE_PATH,
                    module,
                ));
            }
        }
        None => {
            if previous.iter().any(|p| specific_module(p).is_none()) {
                return Err(Box::new(Diagnostic::error(
                    messages::MULTIPLE_VALUES_FOR_MODULE_SOURCE_PATH,
                )));
            }
        }
    }
    Ok(())
}

#[derive(Default)]
struct StopPolicy {
    at: Option<CompileState>,
    if_error: Option<CompileState>,
    if_no_error: Option<CompileState>,
}

impl StopPolicy {
    fn record(&mut self, item: &str) -> bool {
        let item = item.trim();
        let Some((key, value)) = item.split_once('=') else {
            return true;
        };
        let slot = match key.trim() {
            "at" => &mut self.at,
            "ifError" => &mut self.if_error,
            "ifNoError" => &mut self.if_no_error,
            _ => return true,
        };
        match CompileState::parse(value.trim()) {
            Some(state) => {
                *slot = Some(state);
                true
            }
            None => false,
        }
    }
}

impl Options {
    pub fn processing_requested(&self) -> bool {
        self.flags.iter().any(|flag| {
            flag == "-processor"
                || flag == "-processorpath"
                || flag == "--processor-path"
                || flag == "--processor-module-path"
                || flag == "-proc:only"
                || flag == "-proc:full"
                || self.mode == Mode::Ecj && flag.starts_with("-A")
                || flag == "-Xprint"
        })
    }

    pub fn explicit_processing_requested(&self) -> bool {
        self.flags.iter().any(|flag| {
            matches!(
                flag.as_str(),
                "-processor"
                    | "-processorpath"
                    | "--processor-path"
                    | "--processor-module-path"
                    | "-Xprint"
            )
        }) || self.proc_mode_is("only")
            || self.proc_mode_is("full")
    }

    pub fn processing_only(&self) -> bool {
        self.proc_mode_is("only")
            || !self.proc_mode_is("none") && self.flags.iter().any(|f| f == "-Xprint")
    }

    pub fn class_names_refused(&self) -> bool {
        !self.class_names.is_empty()
            && (!self.explicit_processing_requested() || self.proc_mode_is("none"))
    }

    pub fn has_inputs(&self) -> bool {
        !self.sources.is_empty() || !self.class_names.is_empty() || self.modules.module.is_some()
    }

    pub fn processing_enabled(&self) -> bool {
        self.processing_requested() && !self.proc_mode_is("none")
    }

    pub fn proc_mode_is(&self, mode: &str) -> bool {
        self.flags
            .iter()
            .rev()
            .find_map(|f| f.strip_prefix("-proc:"))
            .is_some_and(|m| m == mode)
    }

    pub fn host_options(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut args = self.args.iter();
        while let Some(arg) = args.next() {
            if arg == "-Xstdout" || (arg == "--should-stop" && self.plugins.is_empty()) {
                args.next();
                continue;
            }
            if self.mode == Mode::Ecj {
                if ECJ_VALUE_OPTIONS.contains(&arg.as_str()) {
                    args.next();
                    continue;
                }
                if let Some(level) = arg.strip_prefix('-').filter(|l| l.starts_with("1.")) {
                    out.extend(["-source", level, "-target", level].map(str::to_string));
                    continue;
                }
                if ECJ_FLAG_PREFIXES.iter().any(|p| arg.starts_with(p)) {
                    continue;
                }
            }
            if JAVAC_VALUE_OPTIONS.contains(&arg.as_str()) {
                if let Some(value) = args.next() {
                    let level = matches!(arg.as_str(), "-source" | "-target" | "--release");
                    let level = value.parse::<u32>().ok().filter(|_| level);
                    out.push(arg.clone());
                    out.push(match level.map(|l| (l, crate::pipeline::host_javac())) {
                        Some((level, host)) if self.mode == Mode::Ecj && level > host => {
                            host.to_string()
                        }
                        _ => value.clone(),
                    });
                }
                continue;
            }
            let merapi_only = [
                "--mode=",
                "--diagnostics=",
                "--jobs=",
                "-J",
                "-proc:",
                "-implicit:",
                PROCESSING_OPTION,
            ]
            .iter()
            .any(|p| arg.starts_with(p))
                || arg == "--times"
                || INFORMATION_FLAGS.contains(&arg.as_str());
            let dropped = merapi_only
                || arg == "-Werror"
                || arg.starts_with("-Werror:")
                || arg == "-verbose"
                || (self.plugins.is_empty()
                    && (arg.starts_with("--should-stop=") || arg.starts_with("-XDshould-stop.")));
            if dropped || self.sources.iter().any(|s| s.as_os_str() == arg.as_str()) {
                continue;
            }
            if self.class_names.contains(arg) {
                continue;
            }
            out.push(arg.clone());
        }
        out
    }

    pub fn fallback_options(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut args = self.args.iter();
        while let Some(arg) = args.next() {
            if arg == "-Xstdout" {
                args.next();
                continue;
            }
            if JAVAC_VALUE_OPTIONS.contains(&arg.as_str()) {
                if let Some(value) = args.next() {
                    out.push(arg.clone());
                    out.push(value.clone());
                }
                continue;
            }
            let merapi_only = ["--mode=", "--diagnostics=", "--jobs=", "-J"]
                .iter()
                .any(|p| arg.starts_with(p))
                || arg == "--times"
                || INFORMATION_FLAGS.contains(&arg.as_str());
            if merapi_only
                || self.sources.iter().any(|s| s.as_os_str() == arg.as_str())
                || self.class_names.contains(arg)
            {
                continue;
            }
            out.push(arg.clone());
        }
        out
    }

    pub fn vm_options(&self) -> Vec<String> {
        const WITH_VALUE: &[&str] = &[
            "--add-modules",
            "--add-exports",
            "--add-opens",
            "--add-reads",
            "--patch-module",
            "--limit-modules",
            "--module-path",
            "--upgrade-module-path",
            "--enable-native-access",
        ];
        let mut out: Vec<String> = Vec::new();
        let mut pending = false;
        for f in self.flags.iter().filter_map(|f| f.strip_prefix("-J")) {
            if pending && let Some(last) = out.last_mut() {
                last.push('=');
                last.push_str(f);
                pending = false;
                continue;
            }
            pending = WITH_VALUE.contains(&f);
            out.push(f.to_string());
        }
        out
    }
}

pub fn parse(mode: Mode, args: Vec<String>) -> Result<Options, Box<Diagnostic>> {
    parse_command_line(mode, args, false)
}

pub(crate) fn parse_command_line(
    mode: Mode,
    args: Vec<String>,
    refuse_launcher_args: bool,
) -> Result<Options, Box<Diagnostic>> {
    let mut options = Options {
        mode,
        action: Action::Compile,
        diagnostics: DiagnosticsFormat::Auto,
        jobs: None,
        times: false,
        output_dir: None,
        class_path: Vec::new(),
        release: None,
        source: None,
        target: None,
        encoding: None,
        flags: Vec::new(),
        sources: Vec::new(),
        class_names: Vec::new(),
        source_path: None,
        source_output: None,
        module_version: None,
        default_module_for_created_files: None,
        should_stop: ShouldStop::default(),
        pkginfo: PkgInfo::Legacy,
        implicit: None,
        modules: ModuleOptions::default(),
        boot_class_path: None,
        boot_prepend: Vec::new(),
        boot_append: Vec::new(),
        plugins: Vec::new(),
        fail_complete: Vec::new(),
        show_class: None,
        string_concat_inline: false,
        expect_keys: None,
        annotated: false,
        args: args.clone(),
        search_paths: Vec::new(),
        ecj: None,
    };
    let mut stop = StopPolicy::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if let Some(name) = arg.strip_prefix("--mode=") {
            Mode::parse(name).ok_or_else(|| invalid(messages::INVALID_MODE, name))?;
            continue;
        }
        if let Some(format) = arg.strip_prefix("--diagnostics=") {
            options.diagnostics = match format {
                "human" => DiagnosticsFormat::Human,
                "javac" => DiagnosticsFormat::Javac,
                "ecj" => DiagnosticsFormat::Ecj,
                _ => return Err(invalid(messages::INVALID_FLAG, arg.clone())),
            };
            continue;
        }
        if let Some(jobs) = arg.strip_prefix("--jobs=") {
            options.jobs =
                Some(parse_jobs(jobs).ok_or_else(|| invalid(messages::INVALID_FLAG, arg.clone()))?);
            continue;
        }
        if arg == "--times" {
            options.times = true;
            continue;
        }
        if refuse_launcher_args && arg.starts_with("-J") {
            return Err(invalid(messages::INVALID_FLAG, arg));
        }
        match arg.as_str() {
            "-version" | "--version" => {
                options.action = Action::Version;
                continue;
            }
            "-help" | "--help" | "-?" => {
                options.action = Action::Help;
                continue;
            }
            "-X" | "--help-extra" => {
                options.action = Action::HelpExtra;
                continue;
            }
            "--help-lint" => {
                options.action = Action::HelpLint;
                continue;
            }
            "-fullversion" | "--full-version" => {
                options.action = Action::FullVersion;
                continue;
            }
            _ => {}
        }
        let (name, value) = match arg.split_once('=') {
            Some((name, value))
                if name.starts_with("--") && JAVAC_VALUE_OPTIONS.contains(&name) =>
            {
                (name.to_string(), Some(value.to_string()))
            }
            _ if JAVAC_VALUE_OPTIONS.contains(&arg.as_str()) => match args.next() {
                Some(value) => (arg.clone(), Some(value)),
                None => {
                    let name = match arg.as_str() {
                        "-target" | "--target" => "--target",
                        "-source" | "--source" => "--source",
                        _ => arg.as_str(),
                    };
                    return Err(invalid(messages::REQUIRES_ARGUMENT, name));
                }
            },
            _ => (arg.clone(), None),
        };
        if let Some(value) = value {
            let arg = name;
            if let Some(kind) = SearchPathKind::of(&arg) {
                match options.search_paths.iter_mut().find(|(k, _)| *k == kind) {
                    Some(slot) => slot.1 = value.clone(),
                    None => options.search_paths.push((kind, value.clone())),
                }
            }
            match arg.as_str() {
                "-d" => options.output_dir = Some(PathBuf::from(value)),
                "-cp" | "-classpath" | "--class-path" => {
                    options.class_path = std::env::split_paths(&value).collect();
                }
                "--release" => options.release = Some(value),
                "-source" | "--source" => options.source = Some(value),
                "-target" | "--target" => options.target = Some(value),
                "-encoding" => options.encoding = Some(value),
                "-sourcepath" | "--source-path" => {
                    options.source_path = Some(
                        std::env::split_paths(&value)
                            .filter(|p| !p.as_os_str().is_empty())
                            .collect(),
                    );
                }
                "-s" => {
                    options.source_output = Some(PathBuf::from(&value));
                    options.flags.push(arg);
                    options.flags.push(value);
                }
                "--default-module-for-created-files" => {
                    if options.default_module_for_created_files.is_some() {
                        return Err(invalid(
                            messages::OPTION_TOO_MANY,
                            "--default-module-for-created-files",
                        ));
                    }
                    if value.is_empty() {
                        return Err(invalid(messages::NO_VALUE_FOR_OPTION, arg));
                    }
                    if value.starts_with(',') {
                        return Err(Box::new(
                            Diagnostic::error(messages::BAD_VALUE_FOR_OPTION)
                                .arg(arg)
                                .arg(value),
                        ));
                    }
                    options.default_module_for_created_files = Some(value);
                }
                "--module-version" => {
                    if value.is_empty() {
                        return Err(invalid(messages::NO_VALUE_FOR_OPTION, arg));
                    }
                    if !valid_module_version(&value) {
                        return Err(Box::new(
                            Diagnostic::error(messages::BAD_VALUE_FOR_OPTION)
                                .arg(arg)
                                .arg(value),
                        ));
                    }
                    options.module_version = Some(value);
                }
                "-p" | "--module-path" => {
                    options.modules.module_path = Some(std::env::split_paths(&value).collect());
                }
                "--upgrade-module-path" => {
                    options.modules.upgrade_module_path =
                        Some(std::env::split_paths(&value).collect());
                }
                "--module-source-path" => {
                    check_module_source_path(&arg, &value, &options.modules.module_source_path)?;
                    options.modules.module_source_path.push(value);
                }
                "--system" => options.modules.system = Some(value),
                "--add-modules" => {
                    check_value(&arg, &value, module_list(&value))?;
                    options.modules.add_modules.push(value);
                }
                "--limit-modules" => {
                    check_value(&arg, &value, module_list(&value))?;
                    options.modules.limit_modules = vec![value];
                }
                "--add-exports" => {
                    check_value(&arg, &value, add_exports_form(&value) || mode == Mode::Ecj)?;
                    options.modules.add_exports.push(value);
                }
                "--add-opens" => options.modules.add_opens.push(value),
                "--add-reads" => {
                    check_value(&arg, &value, add_reads_form(&value) || mode == Mode::Ecj)?;
                    options.modules.add_reads.push(value);
                }
                "--patch-module" => {
                    check_value(&arg, &value, patch_form(&value))?;
                    let module = value.split_once('=').map(|(m, _)| m).unwrap_or_default();
                    if options
                        .modules
                        .patch_module
                        .iter()
                        .any(|p| p.split_once('=').is_some_and(|(m, _)| m == module))
                    {
                        return Err(invalid(messages::REPEATED_VALUE_FOR_PATCH_MODULE, module));
                    }
                    options.modules.patch_module.push(value);
                }
                "-profile" if mode != Mode::Ecj => {
                    if !matches!(value.as_str(), "compact1" | "compact2" | "compact3") {
                        return Err(invalid(messages::INVALID_PROFILE, value));
                    }
                    options.flags.push(arg);
                    options.flags.push(value);
                }
                "-m" | "--module" => options.modules.module = Some(value),
                "-bootclasspath" | "--boot-class-path" => {
                    options.modules.boot_class_path.push("--boot-class-path");
                    options.boot_class_path = Some(
                        std::env::split_paths(&value)
                            .filter(|p| !p.as_os_str().is_empty())
                            .collect(),
                    );
                    options.boot_prepend.clear();
                    options.boot_append.clear();
                }
                "-extdirs" => options.modules.boot_class_path.push("-extdirs"),
                "-endorseddirs" => options.modules.boot_class_path.push("-endorseddirs"),
                "--should-stop" => {
                    for item in value.split(';') {
                        if !stop.record(item) {
                            return Err(invalid(messages::INVALID_FLAG, format!("{arg}={value}")));
                        }
                    }
                }
                _ => {
                    options.flags.push(arg);
                    options.flags.push(value);
                }
            }
            continue;
        }
        if options.mode == Mode::Ecj && ECJ_VALUE_OPTIONS.contains(&arg.as_str()) {
            let Some(value) = args.next() else {
                return Err(invalid(messages::REQUIRES_ARGUMENT, arg));
            };
            options.flags.push(arg);
            options.flags.push(value);
            continue;
        }
        let is_flag = (JAVAC_FLAGS.contains(&arg.as_str())
            || JAVAC_FLAG_PREFIXES.iter().any(|p| arg.starts_with(p)))
            && valid_choice_flag(&arg)
            || (options.mode == Mode::Ecj && ECJ_FLAG_PREFIXES.iter().any(|p| arg.starts_with(p)));
        if is_flag {
            if options.mode != Mode::Ecj
                && let Some(option) = arg.strip_prefix("-A")
            {
                if option.is_empty() {
                    return Err(Box::new(Diagnostic::error(
                        messages::EMPTY_PROCESSOR_OPTION,
                    )));
                }
                if !option.split('=').next().is_some_and(is_processor_key) {
                    return Err(invalid(messages::INVALID_PROCESSOR_OPTION, arg));
                }
            }
            if let Some(kind) = arg.strip_prefix("-Xpkginfo:") {
                options.pkginfo = match kind {
                    "always" => PkgInfo::Always,
                    "nonempty" => PkgInfo::NonEmpty,
                    _ => PkgInfo::Legacy,
                };
            } else if let Some(kind) = arg.strip_prefix("-implicit:") {
                options.implicit = Some(if kind == "none" {
                    Implicit::None
                } else {
                    Implicit::Class
                });
            } else if let Some(item) = arg.strip_prefix("-XDshould-stop.") {
                stop.record(item);
            } else if arg == "-XDshowClass" || arg.starts_with("-XDshowClass=") {
                let name = match arg.split_once('=') {
                    None | Some((_, "showClass")) => "com.sun.tools.javac.Main",
                    Some((_, name)) => name,
                };
                options.show_class = Some(name.to_owned());
            } else if let Some(name) = arg.strip_prefix("-XDfailcomplete=") {
                options.fail_complete.push(name.to_string());
            } else if let Some(mode) = arg.strip_prefix("-XDstringConcat=") {
                options.string_concat_inline = mode == "inline";
            } else if let Some(value) = arg.strip_prefix(PROCESSING_OPTION) {
                options.annotated = value == "annotated";
            } else if let Some(keys) = arg.strip_prefix("-XDexpectKeys=") {
                let mut wanted: Vec<String> = Vec::new();
                for key in keys.split(',').map(str::trim).filter(|k| !k.is_empty()) {
                    if !wanted.iter().any(|k| k == key) {
                        wanted.push(key.to_string());
                    }
                }
                options.expect_keys = Some(wanted);
            } else if let Some(plugin) = arg.strip_prefix("-Xplugin:") {
                let words = plugin_words(plugin);
                if !options.plugins.contains(&words) {
                    options.plugins.push(words);
                }
            } else if arg.starts_with("-Xbootclasspath") {
                let name = if arg.starts_with("-Xbootclasspath/a:") {
                    "-Xbootclasspath/a:"
                } else if arg.starts_with("-Xbootclasspath/p:") {
                    "-Xbootclasspath/p:"
                } else {
                    "-Xbootclasspath:"
                };
                let value = arg.strip_prefix(name).unwrap_or_default();
                let paths: Vec<PathBuf> = std::env::split_paths(value)
                    .filter(|p| !p.as_os_str().is_empty())
                    .collect();
                if name == "-Xbootclasspath/a:" {
                    options.boot_append = paths;
                } else if name == "-Xbootclasspath/p:" {
                    options.boot_prepend = paths;
                } else {
                    options.boot_class_path = Some(paths);
                    options.boot_prepend.clear();
                    options.boot_append.clear();
                }
                options.modules.boot_class_path.push(name);
            } else if arg.starts_with("-Djava.ext.dirs=") {
                options.modules.boot_class_path.push("-extdirs");
            } else if arg.starts_with("-Djava.endorsed.dirs=") {
                options.modules.boot_class_path.push("-endorseddirs");
            }
            options.flags.push(arg);
            continue;
        }
        if arg.starts_with('-') {
            return Err(invalid(messages::INVALID_FLAG, arg));
        }
        if options.mode == Mode::Ecj || arg.ends_with(".java") {
            options.sources.push(PathBuf::from(arg));
        } else if is_class_name(&arg) {
            options.class_names.push(arg);
        } else {
            return Err(invalid(messages::INVALID_FLAG, arg));
        }
    }
    if let Some(state) = stop.at.or(stop.if_error) {
        options.should_stop.if_error = state;
    }
    if let Some(state) = stop.if_no_error {
        options.should_stop.if_no_error = state;
    }
    Ok(options)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn javac_style_options() {
        let options = parse(
            Mode::Merapi,
            args(&[
                "-d",
                "out",
                "--release",
                "21",
                "-Xlint:all",
                "--add-modules=ALL-SYSTEM",
                "A.java",
            ]),
        )
        .unwrap();
        assert_eq!(options.output_dir, Some(PathBuf::from("out")));
        assert_eq!(options.release.as_deref(), Some("21"));
        assert_eq!(options.flags, args(&["-Xlint:all"]));
        assert_eq!(options.modules.add_modules, args(&["ALL-SYSTEM"]));
        assert_eq!(options.sources, vec![PathBuf::from("A.java")]);
    }

    #[test]
    fn mode_and_format_overrides() {
        let options = parse(
            Mode::Ecj,
            args(&["--diagnostics=javac", "-warn:+null", "--mode=ecj"]),
        )
        .unwrap();
        assert_eq!(options.mode, Mode::Ecj);
        assert_eq!(options.diagnostics, DiagnosticsFormat::Javac);
        assert_eq!(options.flags, args(&["-warn:+null"]));
    }

    #[test]
    fn equals_form_is_typed() {
        let options = parse(
            Mode::Merapi,
            args(&[
                "--release=21",
                "--class-path=a.jar",
                "--source=17",
                "A.java",
            ]),
        )
        .unwrap();
        assert_eq!(options.release.as_deref(), Some("21"));
        assert_eq!(options.source.as_deref(), Some("17"));
        assert_eq!(options.class_path, vec![PathBuf::from("a.jar")]);
    }

    #[test]
    fn unknown_x_and_g_flags_are_rejected() {
        for flag in ["-Xbogus", "-gibberish", "-procx"] {
            assert!(parse(Mode::Javac, args(&[flag])).is_err(), "{flag}");
        }
        for flag in [
            "-g:lines,source",
            "-Xlint:-options",
            "-Akey=value",
            "-XDfoo=bar",
        ] {
            assert!(parse(Mode::Javac, args(&[flag])).is_ok(), "{flag}");
        }
    }

    #[test]
    fn fail_complete_names_are_collected() {
        let options = parse(
            Mode::Javac,
            args(&["-XDfailcomplete=java.lang.StringBuilder", "A.java"]),
        )
        .unwrap();
        assert_eq!(options.fail_complete, vec!["java.lang.StringBuilder"]);
    }

    #[test]
    fn expect_keys_are_collected() {
        let options = parse(
            Mode::Javac,
            args(&[
                "-XDexpectKeys=compiler.err.cant.resolve.location, compiler.warn.other",
                "A.java",
            ]),
        )
        .unwrap();
        assert_eq!(
            options.expect_keys,
            Some(vec![
                "compiler.err.cant.resolve.location".to_string(),
                "compiler.warn.other".to_string(),
            ])
        );
    }

    #[test]
    fn unknown_flag() {
        let error = parse(Mode::Javac, args(&["-bogus"])).unwrap_err();
        assert_eq!(error.key, messages::INVALID_FLAG);
        assert_eq!(error.args, args(&["-bogus"]));
    }

    #[test]
    fn should_stop_policies() {
        let options = parse(Mode::Javac, args(&["--should-stop=ifError=FLOW", "A.java"])).unwrap();
        assert_eq!(options.should_stop.if_error, CompileState::Flow);
        assert_eq!(options.should_stop.if_no_error, CompileState::Generate);
        let options = parse(
            Mode::Javac,
            args(&["--should-stop", "at=ATTR;ifNoError=FLOW", "A.java"]),
        )
        .unwrap();
        assert_eq!(options.should_stop.if_error, CompileState::Attr);
        assert_eq!(options.should_stop.if_no_error, CompileState::Flow);
        let options = parse(
            Mode::Javac,
            args(&["-XDshould-stop.ifError=LOWER", "--should-stop=at=FLOW"]),
        )
        .unwrap();
        assert_eq!(options.should_stop.if_error, CompileState::Flow);
        assert!(
            options
                .should_stop
                .should_stop(CompileState::TransTypes, true)
        );
        assert!(!options.should_stop.should_stop(CompileState::Flow, true));
        let options = parse(
            Mode::Javac,
            args(&["--should-stop= ifError=FLOW ;;foo=bar;", "A.java"]),
        )
        .unwrap();
        assert_eq!(options.should_stop.if_error, CompileState::Flow);
        for bad in ["--should-stop=ifError=FOO", "--should-stop:at=FLOW"] {
            assert!(parse(Mode::Javac, args(&[bad])).is_err(), "{bad}");
        }
    }

    #[test]
    fn module_version_and_pkginfo() {
        let options = parse(
            Mode::Javac,
            args(&["--module-version", "1.0-beta+3", "-Xpkginfo:always"]),
        )
        .unwrap();
        assert_eq!(options.module_version.as_deref(), Some("1.0-beta+3"));
        assert_eq!(options.pkginfo, PkgInfo::Always);
        for bad in ["x", "1-", "1+", "1-a+", ""] {
            let error = parse(Mode::Javac, args(&["--module-version", bad])).unwrap_err();
            let key = if bad.is_empty() {
                messages::NO_VALUE_FOR_OPTION
            } else {
                messages::BAD_VALUE_FOR_OPTION
            };
            assert_eq!(error.key, key, "{bad}");
        }
        for bad in ["-Xpkginfo:foo", "-Xpkginfo", "-implicit:foo"] {
            assert!(parse(Mode::Javac, args(&[bad])).is_err(), "{bad}");
        }
        let joined = std::env::join_paths(["a", "b"]).unwrap();
        let joined = joined.to_str().unwrap();
        let options = parse(
            Mode::Javac,
            args(&["-implicit:none", "-sourcepath", joined]),
        )
        .unwrap();
        assert_eq!(options.implicit, Some(Implicit::None));
        assert_eq!(
            options.source_path,
            Some(vec![PathBuf::from("a"), PathBuf::from("b")])
        );
    }

    #[test]
    fn processing_host_options() {
        let options = parse(
            Mode::Merapi,
            args(&[
                "--mode=javac",
                "-J-Xmx1g",
                "-processorpath",
                "procs",
                "-d",
                "A.java",
                "-proc:full",
                "-Werror",
                "--should-stop",
                "at=FLOW",
                "-Xstdout",
                "log",
                "-Akey=v",
                "B.java",
                "p.C",
            ]),
        )
        .unwrap();
        assert!(options.processing_enabled());
        assert_eq!(
            options.host_options(),
            args(&["-processorpath", "procs", "-d", "A.java", "-Akey=v"])
        );
        assert_eq!(options.vm_options(), args(&["-Xmx1g"]));
        let none = parse(
            Mode::Javac,
            args(&["-processorpath", "x", "-proc:none", "A.java"]),
        );
        assert!(!none.unwrap().processing_enabled());
        let plain = parse(Mode::Javac, args(&["-proc:none", "-proc:full", "A.java"])).unwrap();
        assert!(plain.processing_enabled());
        let off = parse(Mode::Javac, args(&["-cp", "x", "A.java"])).unwrap();
        assert!(!off.processing_enabled());
        let keys = parse(Mode::Javac, args(&["-Akey=v", "A.java"])).unwrap();
        assert!(!keys.processing_enabled());
        let ecj = parse(
            Mode::Ecj,
            args(&[
                "-warn:+unused",
                "-1.8",
                "-err:nullAnnot",
                "-log",
                "out.log",
                "-repeat",
                "2",
                "-processorpath",
                "x",
                "-proceedOnError",
                "A.java",
            ]),
        )
        .unwrap();
        assert_eq!(
            ecj.host_options(),
            args(&["-source", "1.8", "-target", "1.8", "-processorpath", "x"])
        );
    }

    #[test]
    fn plugin_options() {
        let options = parse(
            Mode::Javac,
            args(&[
                "-Xplugin:ErrorProne -Xep:X",
                "-Xplugin:ErrorProne  -Xep:X ",
                "-Xplugin:",
                "-Xplugin: a",
            ]),
        )
        .unwrap();
        assert_eq!(
            options.plugins,
            vec![
                args(&["ErrorProne", "-Xep:X"]),
                args(&[""]),
                args(&["", "a"]),
            ]
        );
        assert!(parse(Mode::Javac, args(&["-Xplugin"])).is_err());
    }

    #[test]
    fn module_option_values() {
        for bad in [
            &["--add-exports", "foo"][..],
            &["--add-exports", "a/b="],
            &["--add-reads", "a="],
            &["--patch-module", "a/b=x"],
            &["--patch-module", "a=x", "--patch-module", "a=y"],
            &["--add-modules", ",,"],
            &[
                "--module-source-path",
                "src/*",
                "--module-source-path",
                "gen",
            ],
            &["--module-source-path", "m=a", "--module-source-path", "m=b"],
        ] {
            assert!(parse(Mode::Javac, args(bad)).is_err(), "{bad:?}");
        }
        let options = parse(
            Mode::Javac,
            args(&[
                "--limit-modules",
                "a",
                "--limit-modules",
                "b",
                "--module-source-path",
                "m=a",
                "--module-source-path",
                "src",
            ]),
        )
        .unwrap();
        assert_eq!(options.modules.limit_modules, args(&["b"]));
    }

    #[test]
    fn ecj_flags_only_in_ecj_mode() {
        assert!(parse(Mode::Javac, args(&["-warn:+null"])).is_err());
        assert!(parse(Mode::Ecj, args(&["-warn:+null"])).is_ok());
    }

    #[test]
    fn launcher_options_with_a_separate_value_are_joined() {
        let options = parse(
            Mode::Javac,
            args(&[
                "-J--add-modules",
                "-Jjava.compiler,jdk.compiler",
                "-J-Xmx1g",
                "-J--add-exports=a/b=ALL-UNNAMED",
                "A.java",
            ]),
        )
        .unwrap();
        assert_eq!(
            options.vm_options(),
            args(&[
                "--add-modules=java.compiler,jdk.compiler",
                "-Xmx1g",
                "--add-exports=a/b=ALL-UNNAMED",
            ])
        );
    }
}
