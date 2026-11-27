use std::path::PathBuf;

use merapi_diag::{Diagnostic, MessageKey, Mode, messages};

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
    Help,
}

#[derive(Clone, Debug)]
pub struct Options {
    pub mode: Mode,
    pub action: Action,
    pub diagnostics: DiagnosticsFormat,
    pub jobs: Option<usize>,
    pub output_dir: Option<PathBuf>,
    pub class_path: Vec<PathBuf>,
    pub release: Option<String>,
    pub source: Option<String>,
    pub target: Option<String>,
    pub encoding: Option<String>,
    pub flags: Vec<String>,
    pub sources: Vec<PathBuf>,
    pub class_names: Vec<String>,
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
];

const JAVAC_FLAG_PREFIXES: &[&str] = &[
    "-g:",
    "-Xlint:",
    "-Xdoclint:",
    "-Werror:",
    "-Xprefer:",
    "-A",
    "-J",
    "-XD",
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
    chars
        .next()
        .is_some_and(|c| c.is_alphabetic() || c == '_' || c == '$')
        && chars.all(|c| c.is_alphanumeric() || c == '_' || c == '$')
        && !JAVA_KEYWORDS.contains(&part)
}

fn is_name(text: &str) -> bool {
    text.split('.').all(is_identifier)
}

fn is_class_name(text: &str) -> bool {
    match text.split_once('/') {
        Some((module, class)) => is_name(module) && is_name(class),
        None => is_name(text),
    }
}

const ECJ_FLAG_PREFIXES: &[&str] = &[
    "-warn:",
    "-err:",
    "-info:",
    "-proceedOnError",
    "-properties",
    "-1.",
];

fn parse_jobs(value: &str) -> Option<usize> {
    value.parse().ok().filter(|jobs| *jobs > 0)
}

fn invalid(key: MessageKey, arg: impl Into<String>) -> Box<Diagnostic> {
    Box::new(Diagnostic::error(key).arg(arg))
}

impl Options {
    pub fn processing_requested(&self) -> bool {
        self.flags.iter().any(|flag| {
            flag == "-processor"
                || flag == "-proc:only"
                || flag == "-proc:full"
                || flag == "-Xprint"
        })
    }
}

pub fn parse(mode: Mode, args: Vec<String>) -> Result<Options, Box<Diagnostic>> {
    let mut options = Options {
        mode,
        action: Action::Compile,
        diagnostics: DiagnosticsFormat::Auto,
        jobs: None,
        output_dir: None,
        class_path: Vec::new(),
        release: None,
        source: None,
        target: None,
        encoding: None,
        flags: Vec::new(),
        sources: Vec::new(),
        class_names: Vec::new(),
    };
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
        match arg.as_str() {
            "-version" | "--version" => {
                options.action = Action::Version;
                continue;
            }
            "-help" | "--help" | "-?" => {
                options.action = Action::Help;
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
                None => return Err(invalid(messages::REQUIRES_ARGUMENT, arg)),
            },
            _ => (arg.clone(), None),
        };
        if let Some(value) = value {
            let arg = name;
            match arg.as_str() {
                "-d" => options.output_dir = Some(PathBuf::from(value)),
                "-cp" | "-classpath" | "--class-path" => {
                    options.class_path = std::env::split_paths(&value).collect();
                }
                "--release" => options.release = Some(value),
                "-source" | "--source" => options.source = Some(value),
                "-target" | "--target" => options.target = Some(value),
                "-encoding" => options.encoding = Some(value),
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
        let is_flag = JAVAC_FLAGS.contains(&arg.as_str())
            || JAVAC_FLAG_PREFIXES.iter().any(|p| arg.starts_with(p))
            || (options.mode == Mode::Ecj && ECJ_FLAG_PREFIXES.iter().any(|p| arg.starts_with(p)));
        if is_flag {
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
        assert_eq!(
            options.flags,
            args(&["-Xlint:all", "--add-modules", "ALL-SYSTEM"])
        );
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
    fn unknown_flag() {
        let error = parse(Mode::Javac, args(&["-bogus"])).unwrap_err();
        assert_eq!(error.key, messages::INVALID_FLAG);
        assert_eq!(error.args, args(&["-bogus"]));
    }

    #[test]
    fn ecj_flags_only_in_ecj_mode() {
        assert!(parse(Mode::Javac, args(&["-warn:+null"])).is_err());
        assert!(parse(Mode::Ecj, args(&["-warn:+null"])).is_ok());
    }
}
