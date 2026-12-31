use merapi_model::{AccessKind, AccessRules, SearchKind};
use std::path::{Path, PathBuf};

use super::{
    DISABLED, ENABLED, ERROR, IGNORE, INFO, Settings, WARNING, bind, default_settings, tables,
};

const P: &str = "org.eclipse.jdt.core.compiler.problem.";
const C: &str = "org.eclipse.jdt.core.compiler.";
const NONE: &str = "none";
const VALUE_OPTIONS: &[&str] = &[
    "-log",
    "-repeat",
    "-maxProblems",
    "--release",
    "-source",
    "-target",
    "-encoding",
    "-d",
    "-classpath",
    "-cp",
    "-bootclasspath",
    "--system",
    "--module-path",
    "-p",
    "--module-source-path",
    "--add-exports",
    "--add-reads",
    "--add-modules",
    "--limit-modules",
    "--patch-module",
    "--module-version",
    "-sourcepath",
    "-extdirs",
    "-endorseddirs",
    "-processorpath",
    "-processor",
    "--processor-module-path",
    "-s",
    "-classNames",
    "-properties",
    "-annotationpath",
];
const LONG_VALUE_OPTIONS: &[&str] = &[
    "--add-exports",
    "--add-modules",
    "--add-reads",
    "--limit-modules",
    "--module-path",
    "--module-source-path",
    "--module-version",
    "--patch-module",
    "--processor-module-path",
    "--release",
    "--system",
    "--upgrade-module-path",
];
pub const ENCODING: &str = "org.eclipse.jdt.core.encoding";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Compile,
    Usage(&'static str),
    Version,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathKind {
    Boot,
    Class,
    Source,
    Extension,
    Endorsed,
}

impl PathKind {
    pub fn option(self) -> &'static str {
        match self {
            PathKind::Boot => "-bootclasspath",
            PathKind::Class => "-classpath",
            PathKind::Source => "-sourcepath",
            PathKind::Extension => "-extdirs",
            PathKind::Endorsed => "-endorseddirs",
        }
    }
}

#[derive(Clone, Debug)]
pub struct PathEntry {
    pub path: String,
    pub kind: PathKind,
    pub linked: bool,
    pub rules: Option<AccessRules>,
    pub destination: Option<String>,
}

impl PathEntry {
    fn new(path: String, kind: PathKind) -> PathEntry {
        PathEntry {
            path,
            kind,
            linked: false,
            rules: None,
            destination: None,
        }
    }

    pub fn is_platform(&self) -> bool {
        self.path.ends_with("jrt-fs.jar") && Path::new(&self.path).is_file()
    }

    pub fn absolute(&self) -> PathBuf {
        let mut out = PathBuf::new();
        let path = std::path::absolute(&self.path).unwrap_or_else(|_| PathBuf::from(&self.path));
        for part in path.components() {
            match part {
                std::path::Component::CurDir => {}
                std::path::Component::ParentDir => {
                    out.pop();
                }
                part => out.push(part),
            }
        }
        out
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub settings: Settings,
    pub action: Action,
    pub files: Vec<String>,
    pub encodings: Vec<Option<String>>,
    pub destination: Option<String>,
    pub classpaths: Vec<String>,
    pub search_path: Vec<PathEntry>,
    pub destinations: Vec<Option<String>>,
    pub sourcepath: Option<String>,
    pub annotation_paths: Vec<String>,
    pub annotations_from_classpath: bool,
    pub module_path: Option<String>,
    pub module_source_path: Option<String>,
    pub extdirs: Option<Vec<String>>,
    pub endorseddirs: Option<Vec<String>>,
    pub release: Option<String>,
    pub system: Option<String>,
    pub add_exports: Vec<String>,
    pub add_reads: Vec<String>,
    pub add_modules: Vec<String>,
    pub limit_modules: Vec<String>,
    pub patch_modules: Vec<(String, String)>,
    pub module_version: Option<String>,
    pub enable_preview: bool,
    pub proceed_on_error: bool,
    pub fail_on_warning: bool,
    pub verbose: bool,
    pub show_progress: bool,
    pub timing: bool,
    pub show_version: bool,
    pub log: Option<String>,
    pub arguments: Vec<String>,
    pub max_problems: Option<usize>,
    pub repetitions: usize,
    pub class_names: Vec<String>,
    pub ignore_optional_folders: Vec<PathBuf>,
    pub pending_errors: Vec<String>,
    pub warnings: Vec<String>,
    pub multiple_encodings: Option<String>,
    pub emacs: bool,
    pub no_exit: bool,
    pub processing: Vec<String>,
    pub processor_path: Vec<String>,
    pub process_annotations: bool,
    pub processors_requested: bool,
}

impl Config {
    fn new() -> Config {
        Config {
            settings: default_settings(),
            action: Action::Compile,
            files: Vec::new(),
            encodings: Vec::new(),
            destination: None,
            classpaths: Vec::new(),
            search_path: Vec::new(),
            destinations: Vec::new(),
            sourcepath: None,
            annotation_paths: Vec::new(),
            annotations_from_classpath: false,
            module_path: None,
            module_source_path: None,
            extdirs: None,
            endorseddirs: None,
            release: None,
            system: None,
            add_exports: Vec::new(),
            add_reads: Vec::new(),
            add_modules: Vec::new(),
            limit_modules: Vec::new(),
            patch_modules: Vec::new(),
            module_version: None,
            enable_preview: false,
            proceed_on_error: false,
            fail_on_warning: false,
            verbose: false,
            show_progress: false,
            timing: false,
            show_version: false,
            log: None,
            arguments: Vec::new(),
            max_problems: None,
            repetitions: 1,
            class_names: Vec::new(),
            ignore_optional_folders: Vec::new(),
            pending_errors: Vec::new(),
            warnings: Vec::new(),
            multiple_encodings: None,
            emacs: false,
            no_exit: false,
            processing: Vec::new(),
            processor_path: Vec::new(),
            process_annotations: true,
            processors_requested: false,
        }
    }

    fn settle_null_severity(&mut self) {
        let key = format!("{P}nullSpecViolation");
        if self.get(&key) == super::IGNORE {
            self.put(&key, ERROR);
        }
    }

    pub fn get(&self, key: &str) -> &str {
        self.settings.get(key).map_or("", String::as_str)
    }

    pub fn preview_not_allowed(&self, source: u32) -> Option<merapi_diag::Diagnostic> {
        let key = "org.eclipse.jdt.core.compiler.problem.enablePreviewFeatures";
        (self.get(key) == super::ENABLED && source != LATEST).then(|| {
            merapi_diag::Diagnostic::error(merapi_check::messages::ECJ_PREVIEW_NOT_ALLOWED)
                .arg(source.to_string())
                .arg(LATEST.to_string())
        })
    }

    pub fn enabled(&self, key: &str) -> bool {
        !matches!(self.get(key), "" | super::IGNORE)
    }

    pub fn ignores_optional_problems(&self, file: &Path) -> bool {
        let folders = &self.ignore_optional_folders;
        !folders.is_empty()
            && std::fs::canonicalize(file)
                .is_ok_and(|file| folders.iter().any(|folder| file.starts_with(folder)))
    }

    pub fn no_output(&self) -> bool {
        self.destination.as_deref() == Some(NONE)
    }

    pub fn search_entries(&self) -> Vec<merapi_model::SearchEntry> {
        let entries = self.search_path.iter().map(|entry| {
            let kind = match entry.kind {
                PathKind::Source => SearchKind::Sources,
                _ if entry.path.is_empty() || entry.is_platform() => SearchKind::Platform,
                _ if entry.linked => SearchKind::LinkedClasses,
                _ => SearchKind::Classes,
            };
            merapi_model::SearchEntry {
                path: PathBuf::from(&entry.path),
                kind,
                rules: entry.rules.clone(),
            }
        });
        entries.collect()
    }

    pub fn external_annotations(&self) -> merapi_model::AnnotationFiles {
        let entries = self.search_path.iter().filter(|entry| {
            self.annotations_from_classpath && !entry.path.is_empty() && !entry.is_platform()
        });
        let entries = entries.map(|entry| Path::new(&entry.path));
        let paths = self.annotation_paths.iter().map(Path::new).chain(entries);
        merapi_model::AnnotationFiles::open(paths, self.annotations_from_classpath)
    }

    pub fn has_destinations(&self) -> bool {
        let mut entries = self.search_path.iter().map(|entry| &entry.destination);
        !self.has_module_source_path()
            && (entries.any(Option::is_some) || self.destinations.iter().any(Option::is_some))
    }

    pub fn platform_home(&self) -> Option<Option<PathBuf>> {
        let mut boot = self.search_path.iter().filter(|e| e.kind == PathKind::Boot);
        if boot.clone().any(|entry| entry.path.is_empty()) {
            return None;
        }
        let jar = boot.find(|entry| entry.is_platform());
        Some(jar.and_then(|jar| Some(Path::new(&jar.path).parent()?.parent()?.to_path_buf())))
    }

    pub fn has_module_source_path(&self) -> bool {
        let separator = if cfg!(windows) { ';' } else { ':' };
        self.module_source_path
            .as_deref()
            .is_some_and(|path| path.split(separator).any(|entry| !entry.is_empty()))
    }

    pub fn source(&self) -> &str {
        self.get("org.eclipse.jdt.core.compiler.source")
    }

    pub fn target(&self) -> &str {
        self.get("org.eclipse.jdt.core.compiler.codegen.targetPlatform")
    }

    pub fn compliance(&self) -> &str {
        self.get("org.eclipse.jdt.core.compiler.compliance")
    }

    pub fn compliance_level(&self) -> u32 {
        version_to_level(self.compliance()).unwrap_or(8)
    }

    fn put(&mut self, key: &str, value: &str) {
        self.settings.insert(key.to_string(), value.to_string());
    }

    fn put_problem(&mut self, key: &str, value: &str) {
        self.put(&format!("{P}{key}"), value);
    }
}

pub fn version_to_level(version: &str) -> Option<u32> {
    match version {
        "1.1" => Some(1),
        "1.2" => Some(2),
        "1.3" => Some(3),
        "1.4" => Some(4),
        "1.5" => Some(5),
        "1.6" => Some(6),
        "1.7" => Some(7),
        "1.8" => Some(8),
        _ if version.starts_with("1.") => None,
        _ => version
            .split(['.', '-'])
            .next()
            .and_then(|v| v.parse::<u32>().ok())
            .filter(|&v| v >= 1)
            .map(|v| v.min(LATEST)),
    }
}

pub const LATEST: u32 = 27;

fn option_string_to_version(arg: &str) -> Option<String> {
    let arg = arg.strip_suffix(".0").unwrap_or(arg);
    match arg {
        "1.8" | "8" => Some("1.8".to_string()),
        "1.9" | "9" => Some("9".to_string()),
        _ => {
            let v = arg.parse::<u32>().ok()?;
            (10..=LATEST)
                .contains(&v)
                .then(|| v.to_string())
                .filter(|_| !arg.starts_with('0') && !arg.starts_with('+'))
        }
    }
}

fn is_unsupported(version: &str) -> bool {
    matches!(
        version,
        "1.1" | "1.2" | "1.3" | "1.4" | "1.5" | "1.6" | "1.7"
    )
}

fn invalid(key: &str, args: &[&str]) -> String {
    bind(key, args)
}

fn addon_token(value: &str, index: &mut usize, delimiters: &[u8]) -> Option<String> {
    let bytes = value.as_bytes();
    while *index < bytes.len() && delimiters.contains(&bytes[*index]) {
        *index += 1;
    }
    let start = *index;
    while *index < bytes.len() && !delimiters.contains(&bytes[*index]) {
        *index += 1;
    }
    (start < *index).then(|| value[start..*index].to_string())
}

fn extract_addon_export(value: &str) -> Option<(String, String)> {
    let mut index = 0;
    let module = addon_token(value, &mut index, b"/")?;
    let package = addon_token(value, &mut index, b"/=")?;
    Some((module, package))
}

fn extract_addon_read(value: &str) -> Option<(String, String)> {
    let mut index = 0;
    let module = addon_token(value, &mut index, b"=")?;
    let target = addon_token(value, &mut index, b"=")?;
    Some((module, target))
}

fn release_system_modules(config: &Config) -> Vec<String> {
    let home = match &config.system {
        Some(system) => PathBuf::from(system),
        None => crate::pipeline::find_java_home().unwrap_or_default(),
    };
    if home.as_os_str().is_empty() {
        return Vec::new();
    }
    if config.compliance_level() <= 8 {
        return merapi_jimage::Platform::current(&home)
            .and_then(|platform| platform.modules())
            .unwrap_or_default();
    }
    if let Ok(platform) = merapi_jimage::Platform::release(&home, config.compliance_level())
        && let Ok(modules) = platform.modules()
        && !modules.is_empty()
    {
        return modules;
    }
    merapi_jimage::Platform::current(&home)
        .and_then(|platform| platform.modules())
        .unwrap_or_default()
}

fn sorted_encodings(encodings: &[String]) -> String {
    let mut sorted = encodings.to_vec();
    sorted.sort();
    sorted.join(", ")
}

fn tokenize(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut has = false;
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                has = true;
            }
            c if c.is_whitespace() && !quoted => {
                if has {
                    out.push(std::mem::take(&mut current));
                    has = false;
                }
            }
            c => {
                current.push(c);
                has = true;
            }
        }
    }
    if has {
        out.push(current);
    }
    out
}

fn expand(args: Vec<String>) -> Result<Vec<String>, String> {
    if !args.iter().any(|a| a.starts_with('@')) {
        return Ok(args.into_iter().map(|a| a.trim().to_string()).collect());
    }
    let mut out = Vec::new();
    for arg in args {
        let arg = arg.trim().to_string();
        if let Some(file) = arg.strip_prefix('@') {
            let bytes = std::fs::read(file)
                .map_err(|_| invalid("configure.invalidexpansionargumentname", &[&arg]))?;
            let text = crate::encoding::Charset::Utf8.decode_ecj(&bytes);
            let mut buffer = String::new();
            for line in text.lines() {
                let line = line.trim();
                if !line.starts_with('#') {
                    buffer.push_str(line);
                    buffer.push(' ');
                }
            }
            out.extend(tokenize(&buffer));
        } else {
            out.push(arg);
        }
    }
    Ok(out)
}

fn bracket_balance(text: &str) -> i32 {
    text.chars().fold(0, |n, c| match c {
        '[' => n + 1,
        ']' => n - 1,
        _ => n,
    })
}

fn process_paths(args: &[String], index: &mut usize, current: &str) -> Result<String, String> {
    let mut count = bracket_balance(current);
    if count == 0 {
        return Ok(current.to_string());
    }
    if count > 1 {
        return Err(invalid("configure.unexpectedBracket", &[current]));
    }
    let mut path = current.to_string();
    loop {
        *index += 1;
        let Some(next) = args.get(*index) else {
            return Err(invalid("configure.unexpectedBracket", &[current]));
        };
        for c in next.chars() {
            match c {
                '[' => {
                    if count > 1 {
                        return Err(invalid("configure.unexpectedBracket", &[next]));
                    }
                    count += 1;
                }
                ']' => count -= 1,
                _ => {}
            }
        }
        path.push(' ');
        path.push_str(next);
        if count == 0 {
            return Ok(path);
        }
        if count < 0 {
            return Err(invalid("configure.unexpectedBracket", &[next]));
        }
    }
}

fn ruled_entries(
    path: &str,
    kind: PathKind,
    pending: &mut Vec<String>,
) -> Result<Vec<PathEntry>, String> {
    #[derive(Clone, Copy, PartialEq)]
    enum State {
        Start,
        ReadyToClose,
        EndingWithRules,
        OtherEntry,
        NeedAnotherRule,
        RulesStart,
        RulesReadyToClose,
        DestinationReadyToClose,
        EndingWithDestination,
        DestinationStart,
        BracketOpened,
        BracketClosed,
        Error,
    }
    use State::*;
    let separator = if cfg!(windows) { ";" } else { ":" };
    let delimiter = |c: char| c == '[' || c == ']' || separator.starts_with(c);
    let mut tokens: Vec<&str> = Vec::new();
    for part in path.split_inclusive(delimiter) {
        let word = part.trim_end_matches(delimiter);
        tokens.extend([word, &part[word.len()..]].iter().filter(|t| !t.is_empty()));
    }
    let mut out = Vec::new();
    let mut rejected: Option<String> = None;
    let mut add = |name: &str, rules: &mut Vec<&str>, destination: &Option<String>| {
        let rules = std::mem::take(rules);
        if destination.is_some() && kind != PathKind::Source && is_archive_name(name) {
            rejected.get_or_insert(name.to_string());
        }
        let parsed = rules.iter().map(|rule| {
            let mut chars = rule.chars();
            let kind = match chars.next()? {
                '+' => AccessKind::Accessible,
                '~' => AccessKind::Discouraged,
                '-' => AccessKind::Forbidden,
                '?' => AccessKind::ForbiddenUnlessBetter,
                _ => return None,
            };
            let pattern = chars.as_str().to_string();
            (!pattern.is_empty()).then_some((kind, pattern))
        });
        match parsed.collect::<Option<Vec<_>>>() {
            Some(rules) if classpath_entry_accepted(name) => {
                let entry = merapi_span::Symbol::intern(name);
                out.push(PathEntry {
                    rules: (!rules.is_empty()).then_some(AccessRules { entry, rules }),
                    destination: destination.clone(),
                    ..PathEntry::new(name.to_string(), kind)
                });
            }
            _ if name.is_empty() => {}
            _ => pending.push(bind("configure.incorrectClasspath", &[name])),
        }
    };
    let mut state = Start;
    let mut name = String::new();
    let mut destination: Option<String> = None;
    let mut rules: Vec<&str> = Vec::new();
    let (mut cursor, mut bracket) = (0, 0);
    while cursor < tokens.len() && state != Error {
        let token = tokens[cursor];
        cursor += 1;
        state = match (token, state) {
            (t, Start | OtherEntry | BracketOpened) if t == separator => state,
            (t, ReadyToClose | EndingWithRules | EndingWithDestination) if t == separator => {
                add(&name, &mut rules, &destination);
                OtherEntry
            }
            (t, RulesReadyToClose) if t == separator => NeedAnotherRule,
            (t, DestinationReadyToClose) if t == separator => {
                return Err(invalid("configure.incorrectDestinationPathEntry", &[path]));
            }
            (t, BracketClosed) if t == separator => {
                cursor = bracket + 1;
                RulesStart
            }
            (t, _) if t == separator => Error,
            ("[", Start) => {
                name.clear();
                bracket = cursor - 1;
                BracketOpened
            }
            ("[", ReadyToClose) => {
                bracket = cursor - 1;
                BracketOpened
            }
            ("[", BracketClosed) => BracketOpened,
            ("[", EndingWithRules) => DestinationStart,
            ("[", EndingWithDestination) => RulesStart,
            ("]", RulesReadyToClose) => EndingWithRules,
            ("]", DestinationReadyToClose) => EndingWithDestination,
            ("]", BracketOpened) => BracketClosed,
            ("[" | "]", _) => Error,
            (word, Start | OtherEntry) => {
                name = word.to_string();
                ReadyToClose
            }
            (word, RulesStart | DestinationStart) if word.starts_with("-d ") => {
                if state == RulesStart && destination.is_some() {
                    return Err(invalid("configure.duplicateDestinationPathEntry", &[path]));
                }
                destination = Some(word[3..].trim().to_string());
                DestinationReadyToClose
            }
            (word, RulesStart | NeedAnotherRule) => {
                if destination.is_some() {
                    return Err(invalid("configure.accessRuleAfterDestinationPath", &[path]));
                }
                rules.push(word);
                RulesReadyToClose
            }
            (_, BracketClosed) => {
                name.extend(tokens[bracket..cursor].iter().copied());
                ReadyToClose
            }
            (_, BracketOpened) => BracketOpened,
            _ => Error,
        };
        if state == BracketClosed && cursor == tokens.len() {
            cursor = bracket + 1;
            state = RulesStart;
        }
    }
    match state {
        OtherEntry => {}
        ReadyToClose | EndingWithRules | EndingWithDestination => {
            add(&name, &mut rules, &destination)
        }
        _ if path.is_empty() => {}
        _ => pending.push(bind("configure.incorrectClasspath", &[path])),
    }
    if let Some(name) = rejected {
        return Err(invalid(
            "configure.unexpectedDestinationPathEntryFile",
            &[&name],
        ));
    }
    Ok(out)
}

pub fn path_entries(path: &str) -> Vec<String> {
    let separator = if cfg!(windows) { ';' } else { ':' };
    let mut entries = Vec::new();
    let mut current = String::new();
    let mut depth = 0;
    for c in path.chars() {
        match c {
            '[' => {
                depth += 1;
                current.push(c);
            }
            ']' => {
                depth -= 1;
                current.push(c);
            }
            c if c == separator && depth == 0 => entries.push(std::mem::take(&mut current)),
            c => current.push(c),
        }
    }
    entries.push(current);
    entries
        .into_iter()
        .map(|e| match e.find('[') {
            Some(at) => e[..at].to_string(),
            None => e,
        })
        .filter(|e| !e.is_empty())
        .collect()
}

fn check_module_version(version: &str) -> Result<(), String> {
    if version.is_empty() {
        return Err("Empty version string".to_string());
    }
    if !version.starts_with(|c: char| c.is_ascii_digit()) {
        return Err(format!(
            "{version}: Version string does not start with a number"
        ));
    }
    let empty = version.split_once(['-', '+']).is_some_and(|(_, rest)| {
        rest.is_empty() || rest.split_once('+').is_some_and(|(_, end)| end.is_empty())
    });
    match empty {
        true => Err(format!("{version}: Empty pre-release")),
        false => Ok(()),
    }
}

fn optional_folders(folders: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for folder in std::env::split_paths(folders).filter(|f| !f.as_os_str().is_empty()) {
        if !folder.exists() {
            out.push(folder);
            continue;
        }
        out.extend(std::path::absolute(&folder));
        out.extend(std::fs::canonicalize(&folder));
    }
    out
}

fn java_class_path() -> Option<String> {
    crate::env::var_os("CLASSPATH").map(|value| value.to_string_lossy().into_owned())
}

fn classpath_entry_accepted(entry: &str) -> bool {
    Path::new(entry).is_dir() || is_archive_name(entry)
}

fn is_archive_name(entry: &str) -> bool {
    let Some(dot) = entry.rfind('.') else {
        return false;
    };
    let separator = if cfg!(windows) { '\\' } else { '/' };
    if entry.rfind(separator).is_some_and(|sep| sep > dot) {
        return false;
    }
    let extension = entry[dot + 1..].to_ascii_lowercase();
    !matches!(
        extension.as_str(),
        "so" | "dll" | "dylib" | "java" | "class"
    )
}

fn default_classpaths(property: Option<&str>, pending: &mut Vec<String>) -> Vec<String> {
    let separator = if cfg!(windows) { ';' } else { ':' };
    match property {
        Some(property) if !property.is_empty() => {
            let mut out = Vec::new();
            for token in property.split(separator).filter(|token| !token.is_empty()) {
                if classpath_entry_accepted(token) {
                    out.push(token.to_string());
                } else {
                    pending.push(bind("configure.incorrectClasspath", &[token]));
                }
            }
            out
        }
        _ => {
            pending.push(bind("configure.noClasspath", &[]));
            match std::env::current_dir() {
                Ok(dir) => vec![dir.to_string_lossy().into_owned()],
                Err(_) => vec![".".to_string()],
            }
        }
    }
}

fn library_entries(
    dirs: Option<&[String]>,
    kind: PathKind,
    message: &str,
    pending: &mut Vec<String>,
) -> Vec<PathEntry> {
    let mut out = Vec::new();
    for dir in dirs.unwrap_or_default() {
        if let Ok(files) = std::fs::read_dir(dir) {
            let paths = files
                .flatten()
                .map(|file| file.path().display().to_string());
            let mut paths: Vec<String> = paths.filter(|path| is_archive_name(path)).collect();
            paths.sort();
            out.extend(paths.into_iter().map(|path| PathEntry::new(path, kind)));
        } else if Path::new(dir).is_file() {
            let shown = std::path::absolute(dir).unwrap_or_else(|_| PathBuf::from(dir));
            pending.push(bind(message, &[&shown.display().to_string()]));
        }
    }
    out
}

fn with_linked_jars(entries: Vec<PathEntry>, pending: &mut Vec<String>) -> Vec<PathEntry> {
    let mut initial = entries;
    initial.reverse();
    let mut known = rustc_hash::FxHashSet::default();
    let mut out = Vec::new();
    while let Some(entry) = initial.pop() {
        let path = entry.absolute();
        if !known.insert(path.clone()) {
            continue;
        }
        let manifest = match path.is_file() && !entry.is_platform() {
            true => super::manifest::read(&path),
            false => None,
        };
        if let Some(manifest) = manifest {
            let shown = path.display().to_string();
            if !manifest.valid || manifest.sections == 1 && manifest.files.is_empty() {
                pending.push(bind("configure.invalidClasspathSection", &[&shown]));
            } else if manifest.sections > 1 {
                pending.push(bind("configure.multipleClasspathSections", &[&shown]));
            }
            let parent = path.parent().unwrap_or(Path::new(""));
            let linked = manifest.files.iter().map(|name| {
                let separator = std::path::MAIN_SEPARATOR;
                format!("{}{separator}{name}", parent.display())
            });
            let linked = linked.filter(|path| Path::new(path).is_file());
            let linked = linked.map(|path| PathEntry {
                path,
                linked: true,
                ..entry.clone()
            });
            let linked: Vec<PathEntry> = linked.collect();
            initial.extend(linked.into_iter().rev());
        }
        out.push(entry);
    }
    out
}

fn normalized(entries: Vec<PathEntry>) -> Vec<PathEntry> {
    let mut known = rustc_hash::FxHashSet::default();
    let mut entries = entries;
    entries.retain(|entry| {
        let sources = entry.kind == PathKind::Source;
        entry.path.is_empty() || known.insert((entry.absolute(), sources))
    });
    entries
}

pub fn configure(args: Vec<String>) -> Result<Config, String> {
    configure_with(args, java_class_path())
}

fn configure_with(
    args: Vec<String>,
    class_path_property: Option<String>,
) -> Result<Config, String> {
    let mut args = expand(args)?;
    let mut config = Config::new();
    let mut did_specify_compliance = false;
    let mut did_specify_source = false;
    let mut did_specify_target = false;
    let mut did_specify_deprecation = false;
    let mut disable_annotation_processing = false;
    let mut discovery_path: Option<String> = None;
    let mut print_usage: Option<&'static str> = None;
    let mut enable_javadoc = false;
    let mut warn_javadoc = false;
    let mut warn_all_javadoc = false;
    let mut primary_null_annotations_seen = false;
    let mut specified_encodings: Vec<String> = Vec::new();
    let mut custom_encoding: Option<String> = None;
    let mut classpaths: Vec<String> = Vec::new();
    let mut bootclasspaths: Vec<String> = Vec::new();
    let mut index = 0usize;
    while index < args.len() {
        if let Some(encoding) = &custom_encoding {
            let previous = if index > 0 { &args[index - 1] } else { "" };
            return Err(invalid(
                "configure.unexpectedCustomEncoding",
                &[previous, encoding],
            ));
        }
        if let Some((option, value)) = args[index].split_once('=')
            && LONG_VALUE_OPTIONS.contains(&option)
        {
            let split = [option.to_string(), value.to_string()];
            args.splice(index..=index, split);
        }
        let mut arg = args[index].clone();
        let value = |index: &mut usize| -> Option<String> {
            *index += 1;
            args.get(*index).cloned()
        };
        if arg.starts_with("-nowarn") {
            match arg.len() {
                7 => disable_all(&mut config, Severity::Warning),
                8 => return Err(invalid("configure.invalidNowarnOption", &[&arg])),
                _ => {
                    let start = arg.find('[').map_or(0, |i| i + 1);
                    let end = arg.rfind(']');
                    match end {
                        Some(end) if start > 8 && start <= end && end == arg.len() - 1 => {
                            let folders = &arg[start..end];
                            if folders.is_empty() {
                                return Err(invalid("configure.invalidNowarnOption", &[&arg]));
                            }
                            config
                                .ignore_optional_folders
                                .extend(optional_folders(folders));
                        }
                        _ => return Err(invalid("configure.invalidNowarnOption", &[&arg])),
                    }
                }
            }
            index += 1;
            continue;
        }
        if arg.starts_with('[') {
            return Err(invalid("configure.unexpectedBracket", &[&arg]));
        }
        if arg.ends_with(']') {
            let start = arg.find('[').map_or(0, |i| i + 1);
            if start <= 1 {
                return Err(invalid("configure.unexpectedBracket", &[&arg]));
            }
            let end = arg.len() - 1;
            if start < end {
                let encoding = arg[start..end].to_string();
                if crate::encoding::Charset::for_java_name(&encoding).is_none() {
                    return Err(invalid("configure.unsupportedEncoding", &[&encoding]));
                }
                custom_encoding = Some(encoding);
            }
            arg = arg[..start - 1].to_string();
        }
        if arg.ends_with(".java") {
            config.files.push(arg);
            config.encodings.push(custom_encoding.take());
            config.destinations.push(None);
            index += 1;
            continue;
        }
        if VALUE_OPTIONS.contains(&arg.as_str()) && index + 1 >= args.len() {
            break;
        }
        let next = |index: &mut usize, what: &str| -> Result<String, String> {
            value(index).ok_or_else(|| what.to_string())
        };
        match arg.as_str() {
            "-log" => {
                if config.log.is_some() {
                    return Err(invalid("configure.duplicateLog", &[&arg]));
                }
                config.log = Some(next(&mut index, "")?);
            }
            "-repeat" => {
                let v = next(&mut index, "")?;
                match v.parse::<i64>() {
                    Ok(n) if n > 0 => config.repetitions = n as usize,
                    _ => return Err(invalid("configure.repetition", &[&v])),
                }
            }
            "-maxProblems" => {
                if config.max_problems.is_some() {
                    return Err(invalid("configure.duplicateMaxProblems", &[&arg]));
                }
                let v = next(&mut index, "")?;
                match v.parse::<i64>() {
                    Ok(n) if n > 0 => {
                        config.max_problems = Some(n as usize);
                        config.put(&format!("{C}maxProblemPerUnit"), &v);
                    }
                    _ => return Err(invalid("configure.maxProblems", &[&v])),
                }
            }
            "--release" => {
                let v = next(&mut index, "")?;
                let v = v.trim().to_string();
                if v.is_empty() {
                    return Err(invalid("configure.unsupportedReleaseVersion", &[&v]));
                }
                let Ok(release) = v.parse::<i32>() else {
                    return Err(format!("For input string: \"{v}\""));
                };
                if release < 8 {
                    return Err(format!("release {v} is not found in the system"));
                }
                if !(8..=LATEST as i32).contains(&release) {
                    return Err(invalid("configure.unsupportedReleaseVersion", &[&v]));
                }
                let level = if release == 8 {
                    "1.8".to_string()
                } else {
                    release.to_string()
                };
                config.release = Some(v);
                config.put(&format!("{C}compliance"), &level);
                config.put(&format!("{C}source"), &level);
                config.put(&format!("{C}codegen.targetPlatform"), &level);
            }
            "-source" => {
                let v = next(&mut index, "")?;
                if did_specify_source {
                    return Err(invalid("configure.duplicateSource", &[&v]));
                }
                if config.release.is_some() {
                    return Err(invalid("configure.unsupportedWithRelease", &["-source"]));
                }
                did_specify_source = true;
                match option_string_to_version(&v) {
                    Some(version) => config.put(&format!("{C}source"), &version),
                    None => return Err(invalid("configure.source", &[&v])),
                }
            }
            "-target" => {
                let v = next(&mut index, "")?;
                if did_specify_target {
                    return Err(invalid("configure.duplicateTarget", &[&v]));
                }
                if config.release.is_some() {
                    return Err(invalid("configure.unsupportedWithRelease", &["-target"]));
                }
                did_specify_target = true;
                match option_string_to_version(&v) {
                    Some(version) => config.put(&format!("{C}codegen.targetPlatform"), &version),
                    None => return Err(invalid("configure.targetJDK", &[&v])),
                }
            }
            "-encoding" => {
                let v = next(&mut index, "")?;
                if !specified_encodings.is_empty() && !specified_encodings.contains(&v) {
                    let all = sorted_encodings(&specified_encodings);
                    let key = if specified_encodings.len() > 1 {
                        "configure.differentencodings"
                    } else {
                        "configure.differentencoding"
                    };
                    config.warnings.push(bind(key, &[&v, &all]));
                }
                if crate::encoding::Charset::for_java_name(&v).is_none() {
                    return Err(invalid("configure.unsupportedEncoding", &[&v]));
                }
                if !specified_encodings.contains(&v) {
                    specified_encodings.push(v.clone());
                }
                config.put(ENCODING, &v);
            }
            "-d" => {
                if config.destination.is_some() {
                    let mut message = arg.clone();
                    if let Some(v) = args.get(index + 1) {
                        message.push(' ');
                        message.push_str(v);
                    }
                    return Err(invalid("configure.duplicateOutputPath", &[&message]));
                }
                config.destination = Some(next(&mut index, "")?);
            }
            "-classpath" | "-cp" => {
                let v = next(&mut index, "")?;
                classpaths.push(process_paths(&args, &mut index, &v)?);
                discovery_path = classpaths.last().cloned();
            }
            "-bootclasspath" => {
                if !bootclasspaths.is_empty() {
                    let mut message = arg.clone();
                    if let Some(v) = args.get(index + 1) {
                        message.push(' ');
                        message.push_str(v);
                    }
                    return Err(invalid("configure.duplicateBootClasspath", &[&message]));
                }
                let v = next(&mut index, "")?;
                bootclasspaths.push(process_paths(&args, &mut index, &v)?);
            }
            "--enable-preview" => config.enable_preview = true,
            "--system" => {
                let value = next(&mut index, "")?;
                if !Path::new(&value).join("release").is_file() {
                    return Err(invalid("configure.invalidSystem", &[&value]));
                }
                config.system = Some(value);
            }
            "--module-path" | "-p" => {
                let v = next(&mut index, "")?;
                config.module_path = Some(process_paths(&args, &mut index, &v)?);
                discovery_path = config.module_path.clone();
            }
            "--module-source-path" => {
                if config.sourcepath.is_some() {
                    return Err(invalid("configure.OneOfModuleOrSourcePath", &[]));
                }
                let v = next(&mut index, "")?;
                config.module_source_path = Some(process_paths(&args, &mut index, &v)?);
            }
            "--add-exports" => config.add_exports.push(next(&mut index, "")?),
            "--add-reads" => config.add_reads.push(next(&mut index, "")?),
            "--add-modules" => {
                let v = next(&mut index, "")?;
                config
                    .add_modules
                    .extend(v.split(',').map(|m| m.trim().to_string()));
            }
            "--limit-modules" => {
                let v = next(&mut index, "")?;
                config
                    .limit_modules
                    .extend(v.split(',').map(|m| m.trim().to_string()));
            }
            "--patch-module" => {
                let v = next(&mut index, "")?;
                let parts: Vec<&str> = v.split('=').collect();
                if parts.len() != 2 {
                    return Err(invalid("configure.invalidSyntaxPatchModule", &[&v]));
                }
                let module = parts[0].trim().to_string();
                if config.patch_modules.iter().any(|(m, _)| *m == module) {
                    return Err(invalid("configure.duplicatePatchModule", &[&module]));
                }
                config
                    .patch_modules
                    .push((module, parts[1].trim().to_string()));
            }
            "--module-version" => {
                let version = next(&mut index, "")?;
                check_module_version(&version)?;
                config.module_version = Some(version);
            }
            "-sourcepath" => {
                if config.sourcepath.is_some() {
                    let mut message = arg.clone();
                    if let Some(v) = args.get(index + 1) {
                        message.push(' ');
                        message.push_str(v);
                    }
                    return Err(invalid("configure.duplicateSourcepath", &[&message]));
                }
                if config.module_source_path.is_some() {
                    return Err(invalid("configure.OneOfModuleOrSourcePath", &[]));
                }
                let v = next(&mut index, "")?;
                config.sourcepath = Some(process_paths(&args, &mut index, &v)?);
            }
            "-extdirs" | "-endorseddirs" => {
                let extdirs = arg == "-extdirs";
                let existing = if extdirs {
                    &config.extdirs
                } else {
                    &config.endorseddirs
                };
                if existing.is_some() {
                    let mut message = arg.clone();
                    if let Some(v) = args.get(index + 1) {
                        message.push(' ');
                        message.push_str(v);
                    }
                    let key = if extdirs {
                        "configure.duplicateExtDirs"
                    } else {
                        "configure.duplicateEndorsedDirs"
                    };
                    return Err(invalid(key, &[&message]));
                }
                let v = next(&mut index, "")?;
                if v.contains("[-d") {
                    let name = if extdirs { "-extdir" } else { "-endorseddirs" };
                    return Err(invalid("configure.unexpectedDestinationPathEntry", &[name]));
                }
                let separator = if cfg!(windows) { ';' } else { ':' };
                let dirs = v
                    .split(separator)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
                if extdirs {
                    config.extdirs = Some(dirs);
                } else {
                    config.endorseddirs = Some(dirs);
                }
            }
            "-progress" => config.show_progress = true,
            "-proceedOnError" => {
                config.put_problem("fatalOptionalError", DISABLED);
                config.proceed_on_error = true;
            }
            "-proceedOnError:Fatal" => {
                config.put_problem("fatalOptionalError", ENABLED);
                config.proceed_on_error = true;
            }
            "-failOnWarning" => config.fail_on_warning = true,
            "-time" | "-time:detail" => config.timing = true,
            "-version" | "-v" => {
                config.action = Action::Version;
                return Ok(config);
            }
            "-showversion" => config.show_version = true,
            "-deprecation" => {
                did_specify_deprecation = true;
                config.put_problem("deprecation", WARNING);
            }
            "-help" | "-?" => print_usage = Some("misc.usage"),
            "-help:warn" | "-?:warn" => print_usage = Some("misc.usage.warn"),
            "-noExit" => config.no_exit = true,
            "-inlineJSR" | "-O" => {}
            "-XprintProcessorInfo" | "-XprintRounds" => config.processing.push(arg.clone()),
            "-verbose" => config.verbose = true,
            "-referenceInfo" => {}
            "-parameters" => config.put(&format!("{C}codegen.methodParameters"), "generate"),
            "-genericsignature" => {
                config.put(&format!("{C}codegen.lambda.genericSignature"), "generate")
            }
            "-preserveAllLocals" => config.put(&format!("{C}codegen.unusedLocal"), "preserve"),
            "-enableJavadoc" => enable_javadoc = true,
            "-Xemacs" => config.emacs = true,
            "-processorpath" | "-processor" | "--processor-module-path" | "-s" => {
                let v = next(&mut index, "")?;
                config.processing.extend([arg.clone(), v]);
            }
            "-proc:only" => {
                config.processing.push(arg.clone());
                disable_annotation_processing = false;
                config.put(&format!("{C}generateClassFiles"), DISABLED);
            }
            "-proc:none" => {
                config.processing.push(arg.clone());
                disable_annotation_processing = true;
                config.put(&format!("{C}processAnnotations"), DISABLED);
            }
            "-proc:full" => {
                config.processing.push(arg.clone());
                disable_annotation_processing = false;
                config.put(&format!("{C}generateClassFiles"), ENABLED);
            }
            "-classNames" => {
                let v = next(&mut index, "")?;
                config
                    .class_names
                    .extend(v.split(',').filter(|s| !s.is_empty()).map(str::to_string));
            }
            "-properties" => {
                let v = next(&mut index, "")?;
                initialize_warnings(&mut config, &v)?;
            }
            "-missingNullDefault" => config.put(
                &format!("{C}annotation.missingNonNullByDefaultAnnotation"),
                WARNING,
            ),
            "-annotationpath" => {
                let v = next(&mut index, "")?;
                if v.is_empty() || v.starts_with('-') {
                    return Err(invalid("configure.missingAnnotationPath", &[&v]));
                }
                if v == "CLASSPATH" {
                    config.annotations_from_classpath = true;
                    index += 1;
                    continue;
                }
                config.annotation_paths.extend(
                    v.split(if cfg!(windows) { ';' } else { ':' })
                        .filter(|p| !p.is_empty())
                        .map(str::to_string),
                );
            }
            _ => {
                if let Some(version) = arg.strip_prefix('-').and_then(option_string_to_version) {
                    if did_specify_compliance {
                        return Err(invalid("configure.duplicateCompliance", &[&arg]));
                    }
                    did_specify_compliance = true;
                    config.put(&format!("{C}compliance"), &version);
                } else if arg.starts_with("-g") {
                    debug_option(&mut config, &arg)?;
                } else if arg.starts_with("-info") {
                    severity_option(
                        &mut config,
                        &arg,
                        Severity::Info,
                        &mut SeverityState {
                            did_specify_deprecation,
                            warn_javadoc: &mut warn_javadoc,
                            warn_all_javadoc: &mut warn_all_javadoc,
                            primary_null_annotations_seen: &mut primary_null_annotations_seen,
                        },
                    )?;
                } else if arg.starts_with("-warn") {
                    severity_option(
                        &mut config,
                        &arg,
                        Severity::Warning,
                        &mut SeverityState {
                            did_specify_deprecation,
                            warn_javadoc: &mut warn_javadoc,
                            warn_all_javadoc: &mut warn_all_javadoc,
                            primary_null_annotations_seen: &mut primary_null_annotations_seen,
                        },
                    )?;
                } else if arg.starts_with("-err") {
                    severity_option(
                        &mut config,
                        &arg,
                        Severity::Error,
                        &mut SeverityState {
                            did_specify_deprecation,
                            warn_javadoc: &mut warn_javadoc,
                            warn_all_javadoc: &mut warn_all_javadoc,
                            primary_null_annotations_seen: &mut primary_null_annotations_seen,
                        },
                    )?;
                } else if arg.starts_with("-A") {
                    config.processing.push(arg.clone());
                } else if arg.starts_with("-X") || arg.starts_with("-J") {
                } else {
                    let directory = arg.strip_suffix("[-d").unwrap_or(&arg).to_string();
                    if directory.len() != arg.len() && index + 1 >= args.len() {
                        break;
                    }
                    let destination = if directory.len() != arg.len() {
                        let v = next(&mut index, "")?;
                        match v.strip_suffix(']') {
                            Some(d) => Some(d.to_string()),
                            None => {
                                return Err(invalid(
                                    "configure.incorrectDestinationPathEntry",
                                    &[&format!("[-d {v}")],
                                ));
                            }
                        }
                    } else {
                        None
                    };
                    if !Path::new(&directory).is_dir() {
                        return Err(invalid("configure.unrecognizedOption", &[&directory]));
                    }
                    let mut found = Vec::new();
                    let root = std::env::current_dir().unwrap_or_default();
                    find_java_files(&root.join(&directory), &mut found);
                    for file in found {
                        config.files.push(file);
                        config.encodings.push(custom_encoding.clone());
                        config.destinations.push(destination.clone());
                    }
                    custom_encoding = None;
                }
            }
        }
        index += 1;
    }
    if config.enable_preview {
        config.put_problem("enablePreviewFeatures", ENABLED);
    }
    if enable_javadoc {
        config.put(&format!("{C}doc.comment.support"), ENABLED);
    } else if warn_javadoc || warn_all_javadoc {
        config.put(&format!("{C}doc.comment.support"), ENABLED);
        config.put_problem("unusedParameterIncludeDocCommentReference", DISABLED);
        config.put_problem(
            "unusedDeclaredThrownExceptionIncludeDocCommentReference",
            DISABLED,
        );
    }
    if warn_javadoc {
        config.put_problem("invalidJavadocTags", ENABLED);
        config.put_problem("invalidJavadocTagsDeprecatedRef", ENABLED);
        config.put_problem("invalidJavadocTagsNotVisibleRef", ENABLED);
        config.put_problem("missingJavadocTagsVisibility", "private");
    }
    if let Some(section) = print_usage {
        config.action = Action::Usage(section);
        return Ok(config);
    }
    if config.files.is_empty() && config.class_names.is_empty() {
        config.action = Action::Usage("misc.usage");
        return Ok(config);
    }
    config.arguments = args;
    validate_options(
        &mut config,
        did_specify_compliance,
        did_specify_source,
        did_specify_target,
    )?;
    if version_to_level(config.compliance()).unwrap_or(8) > 8 {
        for (name, given) in [
            ("-bootclasspath", !bootclasspaths.is_empty()),
            (
                "-extdirs",
                config.extdirs.as_ref().is_some_and(|d| !d.is_empty()),
            ),
            (
                "-endorseddirs",
                config.endorseddirs.as_ref().is_some_and(|d| !d.is_empty()),
            ),
        ] {
            if given {
                return Err(invalid("configure.unsupportedOption", &[name]));
            }
        }
    }
    let mut seen_exports: Vec<(String, String)> = Vec::new();
    let mut system_modules: Option<Vec<String>> = None;
    for value in &config.add_exports {
        let Some((module, package)) = extract_addon_export(value) else {
            return Err(invalid(
                "configure.invalidModuleOption",
                &[&format!("--add-exports {value}")],
            ));
        };
        if config.release.is_some()
            && system_modules
                .get_or_insert_with(|| release_system_modules(&config))
                .contains(&module)
        {
            return Err(invalid(
                "configure.illegalExportFromSystemModule",
                &[&module],
            ));
        }
        if seen_exports.contains(&(module.clone(), package.clone())) {
            return Err(invalid("configure.duplicateExport", &[]));
        }
        seen_exports.push((module, package));
    }
    for value in &config.add_reads {
        if extract_addon_read(value).is_none() {
            return Err(invalid(
                "configure.invalidModuleOption",
                &[&format!("--add-reads {value}")],
            ));
        }
    }
    if !disable_annotation_processing {
        config.put(&format!("{C}processAnnotations"), ENABLED);
    }
    let mut pending = std::mem::take(&mut config.pending_errors);
    let mut boot = Vec::new();
    let older_release = config.release.is_some()
        && crate::pipeline::find_java_home()
            .and_then(|home| crate::pipeline::jdk_feature(&home))
            .is_some_and(|feature| config.compliance_level() < feature);
    if bootclasspaths.is_empty() || older_release {
        boot.push(PathEntry::new(String::new(), PathKind::Boot));
    } else {
        for path in &bootclasspaths {
            boot.extend(ruled_entries(path, PathKind::Boot, &mut pending)?);
        }
    }
    let mut classes = Vec::new();
    if classpaths.is_empty() {
        let entries = default_classpaths(class_path_property.as_deref(), &mut pending);
        let entries = entries.into_iter();
        classes.extend(entries.map(|path| PathEntry::new(path, PathKind::Class)));
    } else {
        for path in &classpaths {
            classes.extend(ruled_entries(path, PathKind::Class, &mut pending)?);
        }
    }
    let classes = with_linked_jars(classes, &mut pending);
    let sources = match &config.sourcepath {
        Some(path) => ruled_entries(path, PathKind::Source, &mut pending)?,
        None => Vec::new(),
    };
    let extensions = library_entries(
        config.extdirs.as_deref(),
        PathKind::Extension,
        "configure.incorrectExtDirsEntry",
        &mut pending,
    );
    let endorsed = library_entries(
        config.endorseddirs.as_deref(),
        PathKind::Endorsed,
        "configure.incorrectEndorsedDirsEntry",
        &mut pending,
    );
    config.pending_errors = pending;
    config.classpaths = classes.iter().map(|entry| entry.path.clone()).collect();
    let entries = [endorsed, boot, extensions, sources, classes];
    config.search_path = normalized(entries.into_iter().flatten().collect());
    if config.has_module_source_path() {
        let entries = path_entries(config.module_source_path.as_deref().unwrap_or_default());
        if config.destination.is_none() {
            config
                .pending_errors
                .push(bind("configure.missingDestinationPath", &[]));
        }
        let modules = module_dirs_on_source_path(&entries, config.compliance_level() >= 9)?
            .into_iter()
            .map(|(dir, _)| dir)
            .collect::<Vec<_>>();
        for file in &config.files {
            if !belongs_to_module(file, &modules) {
                return Err(invalid("configure.notOnModuleSourcePath", &[file]));
            }
        }
    }
    if let Some(log) = &config.log
        && !can_open_log(Path::new(log))
    {
        return Err(invalid("configure.cannotOpenLog", &[log]));
    }
    config.process_annotations = !disable_annotation_processing;
    config.processors_requested = config.processing.iter().any(|flag| {
        matches!(
            flag.as_str(),
            "-processor" | "-processorpath" | "--processor-module-path" | "-proc:only"
        )
    });
    if !disable_annotation_processing {
        let named = |flag: &str| {
            let mut pairs = config.processing.windows(2).rev();
            pairs.find(|w| w[0] == flag).map(|w| w[1].clone())
        };
        let path = named("--processor-module-path")
            .or_else(|| named("-processorpath"))
            .or(discovery_path)
            .or(class_path_property)
            .unwrap_or_default();
        config.processor_path = ruled_entries(&path, PathKind::Class, &mut Vec::new())?
            .into_iter()
            .map(|entry| entry.path)
            .filter(|entry| Path::new(entry).exists())
            .collect();
        let source_output = config
            .processing
            .windows(2)
            .rev()
            .find(|w| w[0] == "-s")
            .map(|w| &w[1]);
        let destination = config.destination.as_ref().filter(|d| *d != "none");
        for directory in destination.into_iter().chain(source_output) {
            let path = Path::new(directory);
            if path.exists() && !path.is_dir() {
                let shown = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
                return Err(format!("file : {} is not a directory", shown.display()));
            }
        }
    }
    let mut patched: Vec<String> = Vec::new();
    for (_, paths) in &config.patch_modules {
        for location in path_entries(paths) {
            if patched.contains(&location) {
                return Err(invalid(
                    "configure.duplicateLocationPatchModule",
                    &[&location],
                ));
            }
            patched.push(location);
        }
    }
    if specified_encodings.len() > 1 {
        let all = sorted_encodings(&specified_encodings);
        let current = config.get(ENCODING).to_string();
        config.multiple_encodings = Some(bind("configure.multipleencodings", &[&current, &all]));
    }
    config.settle_null_severity();
    Ok(config)
}

fn can_open_log(path: &Path) -> bool {
    if path.exists() {
        return std::fs::OpenOptions::new().write(true).open(path).is_ok();
    }
    path.parent()
        .is_none_or(|parent| parent.as_os_str().is_empty() || parent.is_dir())
}

pub(crate) fn module_dirs_on_source_path(
    entries: &[String],
    java_modules: bool,
) -> Result<Vec<(PathBuf, String)>, String> {
    let mut modules = Vec::new();
    let mut seen: Vec<PathBuf> = Vec::new();
    let mut stack: Vec<PathBuf> = entries.iter().rev().map(PathBuf::from).collect();
    while let Some(dir) = stack.pop() {
        let key = canonical_path(&dir);
        let already_seen = seen.contains(&key);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut java_info = None;
        let mut class_info = None;
        let mut subdirs = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name == "module-info.java" {
                java_info = Some(entry.path());
            } else if name == "module-info.class" {
                class_info = Some(entry.path());
            }
            if entry.path().is_dir() {
                subdirs.push(entry.path());
            }
        }
        let declared = if let Some(path) = &java_info {
            let declared = if java_modules {
                crate::modules::parse_module_info(path).map(|info| info.name.as_str().to_string())
            } else {
                None
            };
            if let Some(name) = &declared
                && let Some(leaf) = dir.file_name().and_then(|n| n.to_str())
                && name != leaf
            {
                return Err(format!(
                    "module name {name} does not match expected name {leaf}"
                ));
            }
            declared
        } else if let Some(path) = &class_info {
            std::fs::read(path)
                .ok()
                .and_then(|bytes| {
                    merapi_model::read_module_info_with(&bytes, true, false, false)
                        .0
                        .ok()
                })
                .map(|info| info.name.as_str().to_string())
        } else {
            None
        };
        if let Some(name) = declared {
            if !already_seen {
                seen.push(key.clone());
                modules.push((key, name));
            }
        } else if !already_seen {
            seen.push(key);
            stack.extend(subdirs.into_iter().rev());
        }
    }
    Ok(modules)
}

fn belongs_to_module(file: &str, modules: &[PathBuf]) -> bool {
    let path = canonical_path(Path::new(file));
    modules.iter().any(|module| path.starts_with(module))
}

fn canonical_path(path: &Path) -> PathBuf {
    if let Ok(canonical) = std::fs::canonicalize(path) {
        return canonical;
    }
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut out = PathBuf::new();
    for component in absolute.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

fn find_java_files(dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            find_java_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "java") {
            out.push(path.to_string_lossy().into_owned());
        }
    }
}

fn recognized<'v>(key: &str, value: &'v str) -> &'v str {
    let Ok(index) = tables::DEFAULT_OPTIONS.binary_search_by(|(k, _)| k.cmp(&key)) else {
        return value;
    };
    let default = tables::DEFAULT_OPTIONS[index].1;
    let accepted: &[&str] = match default {
        ENABLED | DISABLED => &[ENABLED, DISABLED],
        ERROR | WARNING | INFO | IGNORE => &[ERROR, WARNING, INFO, IGNORE],
        _ => return value,
    };
    match accepted.contains(&value) {
        true => value,
        false => default,
    }
}

fn initialize_warnings(config: &mut Config, file: &str) -> Result<(), String> {
    let path = Path::new(file);
    if !path.exists() {
        return Err(invalid("configure.missingwarningspropertiesfile", &[file]));
    }
    let bytes = std::fs::read(path)
        .map_err(|_| invalid("configure.ioexceptionwarningspropertiesfile", &[file]))?;
    let properties = parse_properties(&String::from_utf8_lossy(&bytes));
    for (key, value) in &properties {
        if key.starts_with(C) {
            config.put(key, recognized(key, value));
        }
    }
    let has = |key: &str| properties.iter().any(|(k, _)| k == key);
    if !has(&format!("{C}codegen.unusedLocal")) {
        config.put(&format!("{C}codegen.unusedLocal"), "preserve");
    }
    if !has(&format!("{C}debug.localVariable")) {
        config.put(&format!("{C}debug.localVariable"), "generate");
    }
    if !has(&format!("{C}doc.comment.support")) {
        config.put(&format!("{C}doc.comment.support"), ENABLED);
    }
    if !has(&format!("{P}forbiddenReference")) {
        config.put_problem("forbiddenReference", ERROR);
    }
    Ok(())
}

pub fn parse_properties(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut logical = String::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let trimmed = line.trim_start();
        if logical.is_empty()
            && (trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!'))
        {
            continue;
        }
        let mut backslashes = 0;
        for c in trimmed.chars().rev() {
            if c == '\\' {
                backslashes += 1;
            } else {
                break;
            }
        }
        if backslashes % 2 == 1 {
            logical.push_str(&trimmed[..trimmed.len() - 1]);
            continue;
        }
        logical.push_str(trimmed);
        let entry = std::mem::take(&mut logical);
        out.push(split_property(&entry));
        let _ = &mut lines;
    }
    if !logical.is_empty() {
        out.push(split_property(&logical));
    }
    out
}

fn split_property(entry: &str) -> (String, String) {
    let mut key = String::new();
    let mut chars = entry.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(n) = chars.next() {
                    key.push(unescape(n, &mut chars));
                }
            }
            '=' | ':' => break,
            c if c.is_whitespace() => {
                while chars.peek().is_some_and(|c| c.is_whitespace()) {
                    chars.next();
                }
                if matches!(chars.peek(), Some('=' | ':')) {
                    chars.next();
                }
                break;
            }
            c => key.push(c),
        }
    }
    while chars.peek().is_some_and(|c| c.is_whitespace()) {
        chars.next();
    }
    let mut value = String::new();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(n) = chars.next() {
                value.push(unescape(n, &mut chars));
            }
        } else {
            value.push(c);
        }
    }
    (key, value)
}

fn unescape(c: char, chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> char {
    match c {
        't' => '\t',
        'n' => '\n',
        'r' => '\r',
        'f' => '\u{c}',
        'u' => {
            let hex: String = (0..4).filter_map(|_| chars.next()).collect();
            u32::from_str_radix(&hex, 16)
                .ok()
                .and_then(char::from_u32)
                .unwrap_or('?')
        }
        c => c,
    }
}

fn debug_option(config: &mut Config, arg: &str) -> Result<(), String> {
    let vars = format!("{C}debug.localVariable");
    let lines = format!("{C}debug.lineNumber");
    let source = format!("{C}debug.sourceFile");
    if arg == "-g" {
        for key in [&vars, &lines, &source] {
            config.put(key, "generate");
        }
        return Ok(());
    }
    if arg.len() > 3 && arg.starts_with("-g:") {
        for key in [&vars, &lines, &source] {
            config.put(key, "do not generate");
        }
        if arg == "-g:none" {
            return Ok(());
        }
        for token in arg[3..].split(',').filter(|t| !t.is_empty()) {
            match token {
                "vars" => config.put(&vars, "generate"),
                "lines" => config.put(&lines, "generate"),
                "source" => config.put(&source, "generate"),
                _ => return Err(invalid("configure.invalidDebugOption", &[arg])),
            }
        }
        return Ok(());
    }
    Err(invalid("configure.invalidDebugOption", &[arg]))
}

struct SeverityState<'a> {
    did_specify_deprecation: bool,
    warn_javadoc: &'a mut bool,
    warn_all_javadoc: &'a mut bool,
    primary_null_annotations_seen: &'a mut bool,
}

fn severity_option(
    config: &mut Config,
    arg: &str,
    severity: Severity,
    state: &mut SeverityState<'_>,
) -> Result<(), String> {
    let (prefix, configuration, option) = match severity {
        Severity::Info => (
            "-info",
            "configure.invalidInfoConfiguration",
            "configure.invalidInfoOption",
        ),
        Severity::Warning => (
            "-warn",
            "configure.invalidWarningConfiguration",
            "configure.invalidWarningOption",
        ),
        Severity::Error => (
            "-err",
            "configure.invalidErrorConfiguration",
            "configure.invalidErrorOption",
        ),
    };
    if severity != Severity::Error && arg == format!("{prefix}:none") {
        disable_all(config, severity);
        return Ok(());
    }
    let colon = prefix.len();
    if arg.len() <= colon + 1 {
        return Err(invalid(configuration, &[arg]));
    }
    let rest = &arg[colon + 1..];
    let (tokens, mut enabling) = match rest.chars().next() {
        Some('+') => (&rest[1..], true),
        Some('-') => (&rest[1..], false),
        _ => {
            disable_all(config, severity);
            (rest, true)
        }
    };
    if severity == Severity::Warning && state.did_specify_deprecation {
        config.put_problem("deprecation", WARNING);
    }
    let mut count = 0;
    for token in tokens.split(',').filter(|t| !t.is_empty()) {
        count += 1;
        let token = match token.chars().next() {
            Some('+') => {
                enabling = true;
                &token[1..]
            }
            Some('-') => {
                enabling = false;
                &token[1..]
            }
            _ => token,
        };
        handle_token(config, token, enabling, severity, state)?;
    }
    if count == 0 {
        return Err(invalid(option, &[arg]));
    }
    Ok(())
}

fn severity_value(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => ERROR,
        Severity::Warning => WARNING,
        Severity::Info => INFO,
    }
}

fn set_severity(config: &mut Config, key: &str, severity: Option<Severity>, enabling: bool) {
    let key = format!("{P}{key}");
    match (enabling, severity) {
        (true, Some(s)) => config.put(&key, severity_value(s)),
        (false, Some(s)) => {
            if config.get(&key) == severity_value(s) {
                config.put(&key, IGNORE);
            }
        }
        (_, None) => config.put(&key, IGNORE),
    }
}

fn flag(config: &mut Config, key: &str, enabling: bool) {
    config.put_problem(key, if enabling { ENABLED } else { DISABLED });
}

fn enable_all(config: &mut Config, severity: Severity) {
    let value = severity_value(severity);
    for v in config.settings.values_mut() {
        if v == IGNORE {
            *v = value.to_string();
        }
    }
    config.put(&format!("{C}taskTags"), "");
    config.settings.remove(value);
}

fn disable_all(config: &mut Config, severity: Severity) {
    let value = severity_value(severity);
    for v in config.settings.values_mut() {
        if v == value {
            *v = IGNORE.to_string();
        }
    }
    config.put(value, IGNORE);
    if severity == Severity::Warning {
        disable_all(config, Severity::Info);
    }
}

fn visibility(token: &str, enabling: bool) -> Option<String> {
    let start = token.find('(')?;
    let end = token.find(')')?;
    if !enabling || start >= end {
        return None;
    }
    let v = token[start + 1..end].trim();
    matches!(v, "public" | "private" | "protected" | "default").then(|| v.to_string())
}

fn handle_token(
    config: &mut Config,
    token: &str,
    enabling: bool,
    severity: Severity,
    state: &mut SeverityState<'_>,
) -> Result<(), String> {
    let s = Some(severity);
    let sev = |config: &mut Config, keys: &[&str]| {
        for key in keys {
            set_severity(config, key, s, enabling);
        }
    };
    match token {
        "" => {}
        "allDeprecation" => {
            sev(config, &["deprecation", "terminalDeprecation"]);
            flag(config, "deprecationInDeprecatedCode", enabling);
            flag(
                config,
                "deprecationWhenOverridingDeprecatedMethod",
                enabling,
            );
        }
        "allJavadoc" => {
            *state.warn_all_javadoc = enabling;
            *state.warn_javadoc = enabling;
            sev(
                config,
                &[
                    "invalidJavadoc",
                    "missingJavadocTags",
                    "missingJavadocComments",
                ],
            );
        }
        "assertIdentifier" | "enumIdentifier" => {}
        "allDeadCode" => {
            sev(config, &["deadCode"]);
            flag(config, "deadCodeInTrivialIfStatement", enabling);
        }
        "allOver-ann" => {
            sev(config, &["missingOverrideAnnotation"]);
            flag(
                config,
                "missingOverrideAnnotationForInterfaceMethodImplementation",
                enabling,
            );
        }
        "all-static-method" => sev(
            config,
            &[
                "reportMethodCanBeStatic",
                "reportMethodCanBePotentiallyStatic",
            ],
        ),
        "all" => {
            if enabling {
                enable_all(config, severity);
            } else {
                disable_all(config, severity);
            }
        }
        "boxing" => sev(config, &["autoboxing"]),
        "constructorName" => sev(config, &["methodWithConstructorName"]),
        "conditionAssign" => sev(config, &["possibleAccidentalBooleanAssignment"]),
        "compareIdentical" => sev(config, &["comparingIdentical"]),
        "charConcat" | "noImplicitStringConversion" => sev(config, &["noImplicitStringConversion"]),
        "deprecation" => {
            sev(config, &["deprecation"]);
            config.put_problem("deprecationInDeprecatedCode", DISABLED);
            config.put_problem("deprecationWhenOverridingDeprecatedMethod", DISABLED);
        }
        "dep-ann" => sev(config, &["missingDeprecatedAnnotation"]),
        "discouraged" => sev(config, &["discouragedReference"]),
        "deadCode" => {
            sev(config, &["deadCode"]);
            config.put_problem("deadCodeInTrivialIfStatement", DISABLED);
        }
        "enumSwitch" => sev(config, &["incompleteEnumSwitch"]),
        "enumSwitchPedantic" => {
            if enabling {
                match severity {
                    Severity::Error => sev(config, &["incompleteEnumSwitch"]),
                    Severity::Warning => {
                        if config.get(&format!("{P}incompleteEnumSwitch")) == IGNORE {
                            sev(config, &["incompleteEnumSwitch"]);
                        }
                    }
                    Severity::Info => {}
                }
            }
            flag(config, "missingEnumCaseDespiteDefault", enabling);
        }
        "emptyBlock" => sev(config, &["undocumentedEmptyBlock"]),
        "exports" => sev(config, &["APILeak"]),
        "fieldHiding" => sev(config, &["fieldHiding"]),
        "finalBound" => sev(config, &["finalParameterBound"]),
        "finally" => sev(config, &["finallyBlockNotCompletingNormally"]),
        "forbidden" => sev(config, &["forbiddenReference"]),
        "fallthrough" => sev(config, &["fallthroughCase"]),
        "hiding" => sev(
            config,
            &[
                "hiddenCatchBlock",
                "localVariableHiding",
                "fieldHiding",
                "typeParameterHiding",
            ],
        ),
        "hashCode" => sev(config, &["missingHashCodeMethod"]),
        "indirectStatic" => sev(config, &["indirectStaticAccess"]),
        "inheritNullAnnot" => config.put(
            &format!("{C}annotation.inheritNullAnnotations"),
            if enabling { ENABLED } else { DISABLED },
        ),
        "intfNonInherited" | "interfaceNonInherited" => {
            sev(config, &["incompatibleNonInheritedInterfaceMethod"])
        }
        "intfAnnotation" => sev(config, &["annotationSuperInterface"]),
        "intfRedundant" | "redundantSuperinterface" => sev(config, &["redundantSuperinterface"]),
        "includeAssertNull" => flag(config, "includeNullInfoFromAsserts", enabling),
        "invalidJavadoc" => {
            sev(config, &["invalidJavadoc"]);
            flag(config, "invalidJavadocTags", enabling);
            flag(config, "invalidJavadocTagsDeprecatedRef", enabling);
            flag(config, "invalidJavadocTagsNotVisibleRef", enabling);
            if enabling {
                config.put(&format!("{C}doc.comment.support"), ENABLED);
                config.put_problem("invalidJavadocTagsVisibility", "private");
            }
        }
        "invalidJavadocTag" => flag(config, "invalidJavadocTags", enabling),
        "invalidJavadocTagDep" => flag(config, "invalidJavadocTagsDeprecatedRef", enabling),
        "invalidJavadocTagNotVisible" => flag(config, "invalidJavadocTagsNotVisibleRef", enabling),
        t if t.starts_with("invalidJavadocTagVisibility") => match visibility(t, enabling) {
            Some(v) => config.put_problem("invalidJavadocTagsVisibility", &v),
            None => return Err(invalid("configure.invalidJavadocTagVisibility", &[t])),
        },
        "javadoc" => {
            *state.warn_javadoc = enabling;
            sev(config, &["invalidJavadoc", "missingJavadocTags"]);
        }
        "localHiding" => sev(config, &["localVariableHiding"]),
        "maskedCatchBlock" | "maskedCatchBlocks" => sev(config, &["hiddenCatchBlock"]),
        "missingJavadocTags" => {
            sev(config, &["missingJavadocTags"]);
            flag(config, "missingJavadocTagsOverriding", enabling);
            flag(config, "missingJavadocTagsMethodTypeParameters", enabling);
            if enabling {
                config.put(&format!("{C}doc.comment.support"), ENABLED);
                config.put_problem("missingJavadocTagsVisibility", "private");
            }
        }
        "missingJavadocTagsOverriding" => flag(config, "missingJavadocTagsOverriding", enabling),
        "missingJavadocTagsMethod" => {
            flag(config, "missingJavadocTagsMethodTypeParameters", enabling)
        }
        t if t.starts_with("missingJavadocTagsVisibility") => match visibility(t, enabling) {
            Some(v) => config.put_problem("missingJavadocTagsVisibility", &v),
            None => return Err(invalid("configure.missingJavadocTagsVisibility", &[t])),
        },
        "missingJavadocComments" => {
            sev(config, &["missingJavadocComments"]);
            flag(config, "missingJavadocCommentsOverriding", enabling);
            if enabling {
                config.put(&format!("{C}doc.comment.support"), ENABLED);
                config.put_problem("missingJavadocCommentsVisibility", "private");
            }
        }
        "missingJavadocCommentsOverriding" => {
            sev(config, &["missingJavadocComments"]);
            flag(config, "missingJavadocCommentsOverriding", enabling);
        }
        t if t.starts_with("missingJavadocCommentsVisibility") => match visibility(t, enabling) {
            Some(v) => config.put_problem("missingJavadocCommentsVisibility", &v),
            None => return Err(invalid("configure.missingJavadocCommentsVisibility", &[t])),
        },
        "module" => sev(config, &["unstableAutoModuleName"]),
        "nls" => sev(config, &["nonExternalizedStringLiteral"]),
        "noEffectAssign" => sev(config, &["noEffectAssignment"]),
        "null" => sev(
            config,
            &[
                "nullReference",
                "potentialNullReference",
                "redundantNullCheck",
            ],
        ),
        "nullDereference" => {
            sev(config, &["nullReference"]);
            if !enabling {
                set_severity(config, "potentialNullReference", None, enabling);
                set_severity(config, "redundantNullCheck", None, enabling);
            }
        }
        "nullAnnotConflict" => sev(config, &["nullAnnotationInferenceConflict"]),
        "nullAnnotRedundant" => sev(config, &["redundantNullAnnotation"]),
        t if t.starts_with("nullAnnot") => {
            let (start, end) = (t.find('('), t.find(')'));
            if enabling
                && let (Some(start), Some(end)) = (start, end)
                && start < end
            {
                let primary = !*state.primary_null_annotations_seen;
                let names = t[start + 1..end].trim();
                let bad = || invalid("configure.invalidNullAnnot", &[t]);
                let parts: Vec<&str> = names.splitn(3, '|').map(str::trim).collect();
                if parts.len() < 3 {
                    return Err(bad());
                }
                let (nullable, nonnull, default) = (parts[0], parts[1], parts[2]);
                if primary && (nullable.is_empty() || nonnull.is_empty() || default.is_empty()) {
                    return Err(bad());
                }
                if primary {
                    *state.primary_null_annotations_seen = true;
                    config.put(&format!("{C}annotation.nullable"), nullable);
                    config.put(&format!("{C}annotation.nonnull"), nonnull);
                    config.put(&format!("{C}annotation.nonnullbydefault"), default);
                } else {
                    for (key, name) in [
                        ("nullable.secondary", nullable),
                        ("nonnull.secondary", nonnull),
                        ("nonnullbydefault.secondary", default),
                    ] {
                        if !name.is_empty() {
                            let current = config.get(&format!("{C}annotation.{key}")).to_string();
                            let list = if current.is_empty() {
                                name.to_string()
                            } else {
                                format!("{current},{name}")
                            };
                            config.put(&format!("{C}annotation.{key}"), &list);
                        }
                    }
                }
            }
            config.put(
                &format!("{C}annotation.nullanalysis"),
                if enabling { ENABLED } else { DISABLED },
            );
            sev(
                config,
                &[
                    "nullSpecViolation",
                    "nullAnnotationInferenceConflict",
                    "nullUncheckedConversion",
                    "redundantNullAnnotation",
                ],
            );
        }
        "nullUncheckedConversion" => sev(config, &["nullUncheckedConversion"]),
        "nonnullNotRepeated" => sev(config, &["nonnullParameterAnnotationDropped"]),
        "over-sync" | "syncOverride" => sev(config, &["missingSynchronizedOnInheritedMethod"]),
        "over-ann" => {
            sev(config, &["missingOverrideAnnotation"]);
            config.put_problem(
                "missingOverrideAnnotationForInterfaceMethodImplementation",
                DISABLED,
            );
        }
        "pkgDefaultMethod" | "packageDefaultMethod" => {
            sev(config, &["overridingPackageDefaultMethod"])
        }
        "paramAssign" => sev(config, &["parameterAssignment"]),
        "raw" => sev(config, &["rawTypeReference"]),
        "resource" => sev(
            config,
            &[
                "unclosedCloseable",
                "potentiallyUnclosedCloseable",
                "explicitlyClosedAutoCloseable",
            ],
        ),
        "removal" => {
            sev(config, &["terminalDeprecation"]);
            config.put_problem("deprecationInDeprecatedCode", DISABLED);
            config.put_problem("deprecationWhenOverridingDeprecatedMethod", DISABLED);
        }
        "specialParamHiding" => flag(config, "specialParameterHidingField", enabling),
        "syntheticAccess" | "synthetic-access" => sev(config, &["syntheticAccessEmulation"]),
        "staticReceiver" => sev(config, &["staticAccessReceiver"]),
        "semicolon" => sev(config, &["emptyStatement"]),
        "serial" => sev(config, &["missingSerialVersion"]),
        "suppress" => match severity {
            Severity::Warning => {
                flag(config, "suppressWarnings", enabling);
                config.put_problem("suppressOptionalErrors", DISABLED);
            }
            Severity::Error => {
                flag(config, "suppressWarnings", enabling);
                flag(config, "suppressOptionalErrors", enabling);
            }
            Severity::Info => {}
        },
        "static-access" => sev(config, &["staticAccessReceiver", "indirectStaticAccess"]),
        "super" => sev(config, &["overridingMethodWithoutSuperInvocation"]),
        "static-method" => sev(config, &["reportMethodCanBeStatic"]),
        "switchDefault" => sev(config, &["missingDefaultCase"]),
        "syntacticAnalysis" => flag(config, "syntacticNullAnalysisForFields", enabling),
        t if t.starts_with("tasks") => {
            let tags = match (t.find('('), t.find(')')) {
                (Some(start), Some(end)) if start < end => {
                    t[start + 1..end].trim().replace('|', ",")
                }
                _ => String::new(),
            };
            if tags.is_empty() {
                return Err(invalid("configure.invalidTaskTag", &[t]));
            }
            config.put(&format!("{C}taskTags"), if enabling { &tags } else { "" });
            sev(config, &["tasks"]);
        }
        "typeHiding" => sev(config, &["typeParameterHiding"]),
        "unusedLocal" | "unusedLocals" => sev(config, &["unusedLocal"]),
        "unusedArgument" | "unusedArguments" | "unusedParam" => sev(config, &["unusedParameter"]),
        "unusedExceptionParam" => sev(config, &["unusedExceptionParameter"]),
        "unusedImport" | "unusedImports" => sev(config, &["unusedImport"]),
        "unusedAllocation" => sev(config, &["unusedObjectAllocation"]),
        "unusedPrivate" => sev(config, &["unusedPrivateMember"]),
        "unusedLabel" => sev(config, &["unusedLabel"]),
        "uselessTypeCheck" => sev(config, &["unnecessaryTypeCheck"]),
        "unchecked" | "unsafe" => sev(config, &["uncheckedTypeOperation"]),
        "unlikelyCollectionMethodArgumentType" => {
            sev(config, &["unlikelyCollectionMethodArgumentType"])
        }
        "unlikelyEqualsArgumentType" => sev(config, &["unlikelyEqualsArgumentType"]),
        "unnecessaryElse" => sev(config, &["unnecessaryElse"]),
        "unusedThrown" => sev(config, &["unusedDeclaredThrownException"]),
        "unusedThrownWhenOverriding" => flag(
            config,
            "unusedDeclaredThrownExceptionWhenOverriding",
            enabling,
        ),
        "unusedThrownIncludeDocComment" => flag(
            config,
            "unusedDeclaredThrownExceptionIncludeDocCommentReference",
            enabling,
        ),
        "unusedThrownExemptExceptionThrowable" => flag(
            config,
            "unusedDeclaredThrownExceptionExemptExceptionAndThrowable",
            enabling,
        ),
        "unqualifiedField" | "unqualified-field-access" => sev(config, &["unqualifiedFieldAccess"]),
        "unused" => sev(
            config,
            &[
                "deadCode",
                "redundantSuperinterface",
                "redundantSpecificationOfTypeArguments",
                "unusedDeclaredThrownException",
                "unusedExceptionParameter",
                "unusedImport",
                "unusedLabel",
                "unusedLocal",
                "unusedObjectAllocation",
                "unusedParameter",
                "unusedPrivateMember",
                "unusedTypeArgumentsForMethodInvocation",
                "unusedTypeParameter",
            ],
        ),
        "unusedTypeParameter" => sev(config, &["unusedTypeParameter"]),
        "unusedParamIncludeDoc" => flag(
            config,
            "unusedParameterIncludeDocCommentReference",
            enabling,
        ),
        "unusedParamOverriding" => flag(config, "unusedParameterWhenOverridingConcrete", enabling),
        "unusedParamImplementing" => {
            flag(config, "unusedParameterWhenImplementingAbstract", enabling)
        }
        "unusedTypeArgs" => sev(
            config,
            &[
                "unusedTypeArgumentsForMethodInvocation",
                "redundantSpecificationOfTypeArguments",
            ],
        ),
        "unavoidableGenericProblems" => flag(config, "unavoidableGenericTypeProblems", enabling),
        "varargsCast" => sev(config, &["varargsArgumentNeedCast"]),
        "warningToken" => sev(config, &["unhandledWarningToken", "unusedWarningToken"]),
        _ => {
            let key = match severity {
                Severity::Info => "configure.invalidInfo",
                Severity::Warning => "configure.invalidWarning",
                Severity::Error => "configure.invalidError",
            };
            config.pending_errors.push(bind(key, &[token]));
        }
    }
    Ok(())
}

fn validate_options(
    config: &mut Config,
    did_specify_compliance: bool,
    did_specify_source: bool,
    did_specify_target: bool,
) -> Result<(), String> {
    let compliance_key = format!("{C}compliance");
    let source_key = format!("{C}source");
    let target_key = format!("{C}codegen.targetPlatform");
    if did_specify_compliance {
        let version = config.get(&compliance_key).to_string();
        if config.release.is_some() {
            return Err(invalid("configure.unsupportedWithRelease", &[&version]));
        }
        if is_unsupported(&version) {
            return Err(invalid(
                "configure.unsupportedComplianceVersion",
                &[&version, "1.8"],
            ));
        }
        let level = version_to_level(&version).unwrap_or(8);
        if level <= 10 {
            if did_specify_source {
                let source = config.get(&source_key).to_string();
                let source_level = version_to_level(&source).unwrap_or(0);
                if source_level <= level && source_level >= 8 && !did_specify_target {
                    config.put(&target_key, &source);
                }
            } else {
                config.put(&source_key, &version);
                if !did_specify_target {
                    config.put(&target_key, &version);
                }
            }
        } else if !did_specify_target {
            if did_specify_source {
                let source = config.get(&source_key).to_string();
                if version_to_level(&source).unwrap_or(0) >= 8 {
                    config.put(&target_key, &source);
                }
            } else {
                config.put(&source_key, &version);
                config.put(&target_key, &version);
            }
        }
    } else if did_specify_source {
        let version = config.get(&source_key).to_string();
        if is_unsupported(&version) {
            return Err(invalid(
                "configure.unsupportedSourceVersion",
                &[&version, "1.8"],
            ));
        }
        config.put(&compliance_key, &version);
        if !did_specify_target {
            config.put(&target_key, &version);
        }
    }
    let source = config.get(&source_key).to_string();
    let compliance = config.get(&compliance_key).to_string();
    let compliance_level = version_to_level(&compliance).unwrap_or(8);
    if version_to_level(&source).unwrap_or(8) > compliance_level {
        return Err(invalid(
            "configure.incompatibleComplianceForSource",
            &[&compliance, &source],
        ));
    }
    if config.enable_preview && compliance_level != LATEST {
        return Err(invalid("configure.unsupportedPreview", &[]));
    }
    if did_specify_target {
        let target = config.get(&target_key).to_string();
        if is_unsupported(&target) {
            return Err(invalid(
                "configure.unsupportedTargetVersion",
                &[&target, "1.8"],
            ));
        }
        let target_level = version_to_level(&target).unwrap_or(8);
        if version_to_level(&source).unwrap_or(8) >= 8 && target_level < 8 {
            return Err(invalid(
                "configure.incompatibleTargetForSource",
                &[&target, "1.8"],
            ));
        }
        if compliance_level < target_level {
            return Err(invalid(
                "configure.incompatibleComplianceForTarget",
                &[&compliance, &target],
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn configure(args: Vec<String>) -> Result<Config, String> {
        super::configure_with(args, Some(".".to_string()))
    }

    #[test]
    fn warn_tokens_follow_main() {
        let config = configure(args(&["-warn:+unusedLocal,-deprecation", "X.java"])).unwrap();
        assert_eq!(config.get(&format!("{P}unusedLocal")), WARNING);
        assert_eq!(config.get(&format!("{P}deprecation")), IGNORE);
        let config = configure(args(&["-warn:unusedPrivate", "X.java"])).unwrap();
        assert_eq!(config.get(&format!("{P}unusedPrivateMember")), WARNING);
        assert_eq!(config.get(&format!("{P}unusedLocal")), IGNORE);
        let config = configure(args(&["-err:unusedLocal", "X.java"])).unwrap();
        assert_eq!(config.get(&format!("{P}unusedLocal")), ERROR);
        let config = configure(args(&["-warn:bogus", "X.java"])).unwrap();
        assert_eq!(
            config.pending_errors,
            vec!["invalid warning token: 'bogus'. Ignoring warning and compiling".to_string()]
        );
    }

    #[test]
    fn compliance_drives_source_and_target() {
        let config = configure(args(&["-11", "X.java"])).unwrap();
        assert_eq!((config.source(), config.target()), ("11", "11"));
        let config = configure(args(&["-source", "17", "X.java"])).unwrap();
        assert_eq!(config.compliance(), "17");
        let config = configure(args(&["X.java"])).unwrap();
        assert_eq!(config.compliance(), "1.8");
        assert_eq!(config.compliance_level(), 8);
        assert_eq!(version_to_level("17.0.2"), Some(17));
        assert_eq!(version_to_level("99"), Some(LATEST));
        assert_eq!(version_to_level("1.9"), None);
        assert_eq!(
            configure(args(&["-1.5", "X.java"])).unwrap_err(),
            "Unrecognized option : -1.5"
        );
        assert_eq!(
            configure(args(&["-bogus"])).unwrap_err(),
            "Unrecognized option : -bogus"
        );
        assert_eq!(
            configure(args(&["X.java", "-d"])).unwrap().destination,
            None
        );
        assert_eq!(
            configure(args(&["-11", "-bootclasspath", ".", "X.java"])).unwrap_err(),
            "option -bootclasspath not supported at compliance level 9 and above"
        );
    }

    #[test]
    fn release_values_follow_ecj_parse_int() {
        assert_eq!(
            configure(args(&["--release", "7", "X.java"])).unwrap_err(),
            "release 7 is not found in the system"
        );
        assert_eq!(
            configure(args(&["--release", "abc", "X.java"])).unwrap_err(),
            "For input string: \"abc\""
        );
        assert_eq!(
            configure(args(&["--release", "8.0", "X.java"])).unwrap_err(),
            "For input string: \"8.0\""
        );
        for value in ["08", "+8", "8"] {
            let config = configure(args(&["--release", value, "X.java"])).unwrap();
            assert_eq!(config.compliance(), "1.8");
            assert_eq!(config.compliance_level(), 8);
        }
        for value in ["28", "99"] {
            assert_eq!(
                configure(args(&["--release", value, "X.java"])).unwrap_err(),
                format!("release version {value} is not supported")
            );
        }
    }

    #[test]
    fn system_location_checked_at_parse_time() {
        assert_eq!(
            configure(args(&["--system", "none", "X.java"])).unwrap_err(),
            "invalid location for system libraries: none"
        );
        assert_eq!(
            configure(args(&["--system", "missing-merapi-home", "X.java"])).unwrap_err(),
            "invalid location for system libraries: missing-merapi-home"
        );
        if let Some(home) = crate::pipeline::find_java_home() {
            let value = home.display().to_string();
            let config = configure(args(&["--system", &value, "X.java"])).unwrap();
            assert_eq!(config.system.as_deref(), Some(value.as_str()));
        }
    }

    #[test]
    fn default_classpath_taken_from_the_property() {
        let separator = if cfg!(windows) { ';' } else { ':' };
        let property = format!(".{separator}{separator}missing-merapi-entry{separator}missing.jar");
        let mut pending = Vec::new();
        let classpaths = default_classpaths(Some(&property), &mut pending);
        assert_eq!(classpaths, vec![".".to_string(), "missing.jar".to_string()]);
        assert_eq!(
            pending,
            vec![bind(
                "configure.incorrectClasspath",
                &["missing-merapi-entry"]
            )]
        );
        for property in [None, Some("")] {
            let mut pending = Vec::new();
            let classpaths = default_classpaths(property, &mut pending);
            assert_eq!(pending, vec![bind("configure.noClasspath", &[])]);
            assert_eq!(
                classpaths,
                vec![
                    std::env::current_dir()
                        .unwrap()
                        .to_string_lossy()
                        .into_owned()
                ]
            );
        }
        let config = configure_with(args(&["X.java"]), Some(".".to_string())).unwrap();
        assert_eq!(config.classpaths, vec![".".to_string()]);
        assert!(config.pending_errors.is_empty());
        let config = configure_with(
            args(&["-cp", "missing-merapi-entry", "X.java"]),
            Some(".".to_string()),
        )
        .unwrap();
        assert!(config.classpaths.is_empty());
        assert_eq!(
            config.pending_errors,
            vec![bind(
                "configure.incorrectClasspath",
                &["missing-merapi-entry"]
            )]
        );
    }

    #[test]
    fn addon_options_follow_module_finder_extraction() {
        for value in ["bogus", "/b=c"] {
            assert_eq!(
                configure(args(&["--add-exports", value, "X.java"])).unwrap_err(),
                format!("incorrectly formatted option: --add-exports {value}")
            );
        }
        for value in ["a/b", "a/b=", "a/=c", "a/b=c,d"] {
            assert!(configure(args(&["--add-exports", value, "X.java"])).is_ok());
        }
        for value in ["bogus", "a=", "=b"] {
            assert_eq!(
                configure(args(&["--add-reads", value, "X.java"])).unwrap_err(),
                format!("incorrectly formatted option: --add-reads {value}")
            );
        }
        assert!(configure(args(&["--add-reads", "a=b=c", "X.java"])).is_ok());
        assert_eq!(
            configure(args(&[
                "--add-exports",
                "a/b=c",
                "--add-exports",
                "a/b=d",
                "X.java"
            ]))
            .unwrap_err(),
            "can specify a package in a module only once with --add-export"
        );
    }

    #[test]
    fn properties_files() {
        let parsed = parse_properties("# c\na.b = x\\\n  y\nc:d\\u0041\n");
        assert_eq!(
            parsed,
            vec![
                ("a.b".to_string(), "xy".to_string()),
                ("c".to_string(), "dA".to_string())
            ]
        );
    }
}
