pub mod cli;
mod manifest;
pub mod report;
pub mod session;
pub mod syntax;
#[rustfmt::skip]
mod tables;

use std::collections::BTreeMap;
use std::sync::OnceLock;

use rustc_hash::FxHashMap;

pub use cli::{Config, configure};

#[allow(dead_code)]
pub struct Problem {
    pub id: i32,
    pub name: &'static str,
    pub template: &'static str,
    pub option: Option<&'static str>,
    pub token: Option<&'static str>,
    pub category: i32,
}

pub const ERROR: &str = "error";
pub const WARNING: &str = "warning";
pub const INFO: &str = "info";
pub const IGNORE: &str = "ignore";
pub const ENABLED: &str = "enabled";
pub const DISABLED: &str = "disabled";

pub type Settings = BTreeMap<String, String>;

pub fn default_settings() -> Settings {
    tables::DEFAULT_OPTIONS
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

pub fn batch_message(key: &str) -> Option<&'static str> {
    tables::BATCH_MESSAGES
        .binary_search_by(|(k, _)| k.cmp(&key))
        .ok()
        .map(|i| tables::BATCH_MESSAGES[i].1)
}

pub fn bind(key: &str, args: &[&str]) -> String {
    match batch_message(key) {
        Some(template) => message_format(template, args),
        None => {
            format!("Missing message: {key} in: org.eclipse.jdt.internal.compiler.batch.messages")
        }
    }
}

pub fn message_format(template: &str, args: &[&str]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut chars = template.chars().peekable();
    let mut quoted = false;
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                if chars.peek() == Some(&'\'') {
                    chars.next();
                    out.push('\'');
                } else {
                    quoted = !quoted;
                }
            }
            '{' if !quoted => {
                let mut index = String::new();
                for d in chars.by_ref() {
                    if d == '}' {
                        break;
                    }
                    index.push(d);
                }
                let number = index.split(',').next().unwrap_or_default().trim();
                match number.parse::<usize>().ok().and_then(|i| args.get(i)) {
                    Some(arg) => out.push_str(arg),
                    None => {
                        out.push('{');
                        out.push_str(&index);
                        out.push('}');
                    }
                }
            }
            _ => out.push(c),
        }
    }
    out
}

fn template_key(template: &str) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template.replace("''", "'");
    while let Some(open) = rest.find('{') {
        let close = rest[open..].find('}').map(|c| open + c);
        match close {
            Some(close) if rest[open + 1..close].chars().all(|c| c.is_ascii_digit()) => {
                out.push_str(&rest[..open]);
                rest = rest[close + 1..].to_string();
            }
            _ => {
                out.push_str(&rest[..=open]);
                rest = rest[open + 1..].to_string();
            }
        }
    }
    out.push_str(&rest);
    out.replace("()", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace("''", "'")
}

fn by_template() -> &'static FxHashMap<String, Vec<&'static Problem>> {
    static MAP: OnceLock<FxHashMap<String, Vec<&'static Problem>>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut map: FxHashMap<String, Vec<&'static Problem>> = FxHashMap::default();
        for problem in tables::PROBLEMS {
            map.entry(template_key(problem.template))
                .or_default()
                .push(problem);
        }
        map
    })
}

pub fn problem_for_template(template: &str) -> Option<&'static Problem> {
    let documented = template.strip_prefix("Javadoc: ");
    let candidates = by_template().get(&template_key(documented.unwrap_or(template)))?;
    let relevant: Vec<&'static Problem> = candidates
        .iter()
        .copied()
        .filter(|p| p.name.starts_with("Javadoc") == documented.is_some())
        .collect();
    let pool = if relevant.is_empty() {
        candidates.clone()
    } else {
        relevant
    };
    pool.iter()
        .find(|p| p.option.is_none())
        .or_else(|| pool.first())
        .copied()
}

#[cfg(test)]
pub fn problem_named(name: &str) -> Option<&'static Problem> {
    static MAP: OnceLock<FxHashMap<&'static str, &'static Problem>> = OnceLock::new();
    MAP.get_or_init(|| tables::PROBLEMS.iter().map(|p| (p.name, p)).collect())
        .get(name)
        .copied()
}

const LINT_OPTIONS: &[(&str, &[&str])] = &[
    ("unchecked", &["uncheckedTypeOperation"]),
    ("rawtypes", &["rawTypeReference"]),
    ("deprecation", &["deprecation"]),
    ("removal", &["terminalDeprecation"]),
    ("serial", &["missingSerialVersion"]),
    ("fallthrough", &["fallthroughCase"]),
    ("finally", &["finallyBlockNotCompletingNormally"]),
    ("cast", &["unnecessaryTypeCheck"]),
    ("dep-ann", &["missingDeprecatedAnnotation"]),
    ("static", &["staticAccessReceiver", "indirectStaticAccess"]),
    ("empty", &["emptyStatement"]),
    ("varargs", &["varargsArgumentNeedCast"]),
    ("overrides", &["missingHashCodeMethod"]),
    ("preview", &["reportPreviewFeatures"]),
];

fn compiler_version() -> String {
    match batch_message("compiler.version") {
        Some("bundle_qualifier, bundle_version") | None => {
            format!("merapi {}", crate::VERSION)
        }
        Some(version) => version.to_string(),
    }
}

pub fn version_text() -> String {
    let name = bind("compiler.name", &[]);
    let copyright = bind("compiler.copyright", &[]);
    format!(
        "{}\n",
        bind("misc.version", &[&name, &compiler_version(), &copyright])
    )
}

pub fn usage_text(section: &str) -> String {
    let separator = if cfg!(windows) { ";" } else { ":" };
    let name = bind("compiler.name", &[]);
    let copyright = bind("compiler.copyright", &[]);
    format!(
        "{}\n",
        bind(
            section,
            &[separator, &name, &compiler_version(), &copyright]
        )
    )
}

fn level(version: &str) -> String {
    version.strip_prefix("1.").unwrap_or(version).to_string()
}

pub fn javac_args(config: &Config, merapi_flags: &[String]) -> Vec<String> {
    let mut out = vec!["--mode=ecj".to_string()];
    out.extend(merapi_flags.iter().cloned());
    if let Some(dest) = &config.destination
        && (!config.no_output() || config.has_module_source_path())
    {
        out.extend(["-d".to_string(), dest.clone()]);
    }
    let separator = if cfg!(windows) { ";" } else { ":" };
    if !config.classpaths.is_empty() {
        out.extend(["-classpath".to_string(), config.classpaths.join(separator)]);
    }
    if let Some(path) = &config.sourcepath {
        out.extend([
            "-sourcepath".to_string(),
            cli::path_entries(path).join(separator),
        ]);
    }
    if let Some(path) = &config.module_path {
        out.extend(["--module-path".to_string(), path.clone()]);
    }
    if config.has_module_source_path()
        && let Some(path) = &config.module_source_path
    {
        out.extend(["--module-source-path".to_string(), path.clone()]);
    }
    if let Some(system) = &config.system {
        out.extend(["--system".to_string(), system.clone()]);
    }
    for (flag, values) in [
        ("--add-exports", &config.add_exports),
        ("--add-reads", &config.add_reads),
    ] {
        for value in values {
            out.extend([flag.to_string(), value.clone()]);
        }
    }
    if !config.add_modules.is_empty() {
        out.extend(["--add-modules".to_string(), config.add_modules.join(",")]);
    }
    if !config.limit_modules.is_empty() {
        out.extend([
            "--limit-modules".to_string(),
            config.limit_modules.join(","),
        ]);
    }
    if let Some(version) = &config.module_version
        && config.process_annotations
    {
        out.extend(["--module-version".to_string(), version.clone()]);
    }
    for (module, path) in &config.patch_modules {
        out.extend(["--patch-module".to_string(), format!("{module}={path}")]);
    }
    match &config.release {
        Some(_) => out.extend(["--release".to_string(), level(config.compliance())]),
        None => out.extend([
            "-source".to_string(),
            level(config.source()),
            "-target".to_string(),
            level(config.target()),
        ]),
    }
    if let Some(encoding) = config.settings.get(cli::ENCODING) {
        out.extend(["-encoding".to_string(), encoding.clone()]);
    }
    if config.enable_preview {
        out.push("--enable-preview".to_string());
    }
    out.extend(processing_args(config, separator));
    let debug: Vec<&str> = [
        ("org.eclipse.jdt.core.compiler.debug.lineNumber", "lines"),
        ("org.eclipse.jdt.core.compiler.debug.localVariable", "vars"),
        ("org.eclipse.jdt.core.compiler.debug.sourceFile", "source"),
    ]
    .iter()
    .filter(|(key, _)| config.get(key) == "generate")
    .map(|(_, name)| *name)
    .collect();
    out.push(if debug.is_empty() {
        "-g:none".to_string()
    } else {
        format!("-g:{}", debug.join(","))
    });
    if config.get("org.eclipse.jdt.core.compiler.codegen.methodParameters") == "generate" {
        out.push("-parameters".to_string());
    }
    let lints: String = LINT_OPTIONS
        .iter()
        .filter(|(_, keys)| {
            keys.iter().any(|key| {
                let value = config.get(&format!("org.eclipse.jdt.core.compiler.problem.{key}"));
                !value.is_empty() && value != IGNORE
            })
        })
        .map(|(lint, _)| format!(",{lint}"))
        .collect();
    out.push(format!("-Xlint:none{lints}"));
    out.extend(config.files.iter().cloned());
    out
}

fn processing_args(config: &Config, separator: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut given = config.processing.iter();
    let mut sources = false;
    let mut runs = !config.processor_path.is_empty();
    while let Some(arg) = given.next() {
        let value = match arg.as_str() {
            "-processorpath" | "--processor-module-path" | "-processor" | "-s" => given.next(),
            _ => None,
        };
        if matches!(arg.as_str(), "-processorpath" | "--processor-module-path") {
            continue;
        }
        sources |= arg == "-s";
        runs |= matches!(arg.as_str(), "-processor" | "-proc:only");
        out.push(arg.clone());
        out.extend(value.cloned());
    }
    if !config.process_annotations || !runs {
        out.push("-proc:none".to_string());
        return out;
    }
    if !config.processor_path.is_empty() {
        out.extend([
            "-processorpath".to_string(),
            config.processor_path.join(separator),
        ]);
    }
    if !sources && let Ok(dir) = std::env::current_dir() {
        out.extend(["-s".to_string(), dir.to_string_lossy().into_owned()]);
    }
    out
}

pub enum Prepared {
    Compile(Vec<String>, Box<Config>),
    Done(crate::ExitCode),
}

fn jar_has_jrt_provider(jar: &std::path::Path) -> bool {
    let Ok(zip) = merapi_jimage::Zip::open(jar) else {
        return false;
    };
    let mut service = false;
    let mut provider = false;
    let _ = zip.scan_names(|_, name| {
        service |= name == b"META-INF/services/java.nio.file.spi.FileSystemProvider";
        provider |= name.starts_with(b"jdk/internal/jrtfs/") && name.ends_with(b".class");
    });
    service && provider
}

fn system_fails_set_paths(home: &std::path::Path) -> bool {
    let jar = home.join("lib").join("jrt-fs.jar");
    if !jar.is_file() {
        return true;
    }
    jar_has_jrt_provider(&jar)
        && merapi_jimage::JImage::open(home.join("lib").join("modules")).is_err()
}

pub fn prepare(args: Vec<String>, out: &mut crate::Output<'_>) -> Prepared {
    let mut merapi_flags = Vec::new();
    let mut ecj_args = Vec::new();
    for arg in args {
        if arg.starts_with("--mode=") {
            continue;
        }
        if arg.starts_with("--diagnostics=") || arg.starts_with("--jobs=") || arg == "--times" {
            merapi_flags.push(arg);
        } else {
            ecj_args.push(arg);
        }
    }
    let no_exit = ecj_args.iter().any(|arg| arg == "-noExit");
    let config = match configure(ecj_args) {
        Ok(config) => config,
        Err(message) => {
            let _ = writeln!(out.stderr, "{message}");
            return Prepared::Done(match no_exit {
                true => crate::ExitCode::Ok,
                false => crate::ExitCode::Error,
            });
        }
    };
    match config.action {
        cli::Action::Version => {
            let _ = write!(out.stdout, "{}", version_text());
            Prepared::Done(crate::ExitCode::Ok)
        }
        cli::Action::Usage(section) => {
            let _ = write!(out.stdout, "{}", usage_text(section));
            Prepared::Done(crate::ExitCode::Ok)
        }
        cli::Action::Compile => {
            if config.show_version {
                let _ = write!(out.stdout, "{}", version_text());
            }
            session::start(&config);
            for message in &config.warnings {
                let _ = writeln!(out.stdout, "{message}");
                session::log_text(&config, &format!("{message}\n"));
            }
            let system_fails = config.system.as_deref().is_some_and(|home| {
                home != "none" && system_fails_set_paths(std::path::Path::new(home))
            });
            if !system_fails {
                if let Some(message) = &config.multiple_encodings {
                    let _ = writeln!(out.stdout, "{message}");
                    session::log_text(&config, &format!("{message}\n"));
                }
                for message in &config.pending_errors {
                    let _ = writeln!(out.stderr, "{message}");
                    session::log_text(&config, &format!("{message}\n"));
                }
            }
            Prepared::Compile(javac_args(&config, &merapi_flags), Box::new(config))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_format_handles_quotes() {
        assert_eq!(
            message_format("invalid warning token: ''{0}''. Ignoring", &["foo"]),
            "invalid warning token: 'foo'. Ignoring"
        );
        assert_eq!(message_format("'{0}' {1}", &["a", "b"]), "{0} b");
        assert_eq!(message_format("{0} {2}", &["a"]), "a {2}");
    }

    #[test]
    fn tables_are_sorted() {
        assert!(tables::BATCH_MESSAGES.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!(
            bind("configure.unrecognizedOption", &["-x"]),
            "Unrecognized option : -x"
        );
        assert_eq!(
            problem_named("LocalVariableIsNeverUsed").and_then(|p| p.option),
            Some("org.eclipse.jdt.core.compiler.problem.unusedLocal")
        );
    }
}
