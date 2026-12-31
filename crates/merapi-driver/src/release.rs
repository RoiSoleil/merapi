use std::path::Path;

use merapi_diag::{Diagnostic, Mode, messages};
use merapi_jimage::Platform;

use crate::options::Options;

pub const MIN_LEVEL: u32 = 8;
const LEGACY_CONFLICT_BEFORE: u32 = 22;
const RELEASE_7_REMOVED_SINCE: u32 = 20;
const RELEASE_NOTE_SINCE: u32 = 22;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Levels {
    pub source: u32,
    pub target: u32,
    pub release: Option<u32>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Ok(Levels),
    Usage,
    Fail,
}

pub fn lookup(value: &str, max: u32, legacy_floor: u32) -> Option<u32> {
    let level = match value.strip_prefix("1.") {
        Some(minor) => {
            let n: u32 = minor.parse().ok()?;
            if minor.starts_with('0') || !(legacy_floor..=10).contains(&n) {
                return None;
            }
            n
        }
        None => {
            if value.starts_with('0') || !value.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let n: u32 = value.parse().ok()?;
            if n < 5 {
                return None;
            }
            n
        }
    };
    (level <= max).then_some(level)
}

fn name(level: u32) -> String {
    if level < 5 {
        format!("1.{level}")
    } else {
        level.to_string()
    }
}

fn required_target(source: u32) -> u32 {
    match source {
        0..=3 => 1,
        n => n,
    }
}

fn release_supported(release: u32, jdk: u32, home: Option<&Path>) -> bool {
    match home {
        None => (MIN_LEVEL..=jdk).contains(&release),
        Some(home) => {
            release == jdk
                || Platform::supported_releases(home)
                    .map(|r| r.contains(&release))
                    .unwrap_or(false)
        }
    }
}

fn canonical_release(value: &str) -> Option<u32> {
    let canonical = value.bytes().all(|b| b.is_ascii_digit()) && !value.starts_with('0');
    value.parse::<u32>().ok().filter(|_| canonical)
}

pub fn validate(
    options: &Options,
    jdk: u32,
    home: Option<&Path>,
    task: bool,
) -> (Vec<Diagnostic>, Outcome) {
    let mut out = Vec::new();
    let m = &options.modules;
    let ecj = options.mode == Mode::Ecj;
    let max_level = if ecj {
        jdk.max(crate::ecj::cli::LATEST)
    } else {
        jdk
    };
    let mut release = None;
    if let Some(value) = options.release.as_deref() {
        let mut conflicts: Vec<&str> = Vec::new();
        if !task && !ecj {
            conflicts.extend(m.boot_class_path.iter().copied());
        }
        if options.source.is_some() {
            conflicts.push("--source");
        }
        if options.target.is_some() {
            conflicts.push("--target");
        }
        if !task && !ecj && m.system.is_some() {
            conflicts.push("--system");
        }
        if !task && m.upgrade_module_path.is_some() {
            conflicts.push("--upgrade-module-path");
        }
        for option in &conflicts {
            out.push(Diagnostic::error(messages::RELEASE_OPTION_CONFLICT).arg(*option));
        }
        let preview_platform =
            !ecj && jdk >= 28 && options.flags.iter().any(|f| f == "--enable-preview");
        match canonical_release(value)
            .filter(|&r| {
                if ecj {
                    jdk >= 9 && (MIN_LEVEL..=crate::ecj::cli::LATEST).contains(&r)
                } else {
                    release_supported(r, jdk, home)
                }
            })
            .filter(|&r| !preview_platform || r == jdk)
        {
            Some(r) => release = Some(r),
            None => {
                let shown = home.map(merapi_diag::display_path).unwrap_or_default();
                out.push(
                    Diagnostic::error(messages::RELEASE_NOT_SUPPORTED)
                        .arg(value)
                        .arg(shown),
                );
                return (out, Outcome::Usage);
            }
        }
        if !conflicts.is_empty() {
            return (out, Outcome::Usage);
        }
    }
    let source_string = match release {
        Some(r) => Some(r.to_string()),
        None => options.source.clone(),
    };
    let target_string = match release {
        Some(r) => Some(r.to_string()),
        None => options.target.clone(),
    };
    let source = match source_string.as_deref() {
        Some(value) => match lookup(value, max_level, 2) {
            Some(level) => level,
            None => {
                out.push(Diagnostic::error(messages::INVALID_SOURCE).arg(value));
                return (out, Outcome::Usage);
            }
        },
        None => jdk,
    };
    let mut target = match target_string.as_deref() {
        Some(value) => match lookup(value, max_level, 1) {
            Some(level) => level,
            None => {
                out.push(Diagnostic::error(messages::INVALID_TARGET).arg(value));
                return (out, Outcome::Usage);
            }
        },
        None => jdk,
    };
    let mut failed = false;
    if !ecj && !task {
        for (option, paths) in [
            ("--module-path", &m.module_path),
            ("--upgrade-module-path", &m.upgrade_module_path),
        ] {
            let refused = paths
                .iter()
                .flatten()
                .find(|path| refused_module_path(path));
            if let Some(path) = refused {
                out.push(
                    Diagnostic::error(messages::ILLEGAL_ARGUMENT_FOR_OPTION)
                        .arg(option)
                        .arg(merapi_diag::display_path(path)),
                );
                failed = true;
            }
        }
        let headers = crate::pipeline::header_dir(options);
        let directories = [&options.output_dir, &options.source_output, &headers];
        let file = directories.into_iter().flatten().find(|directory| {
            std::fs::metadata(crate::pipeline::absolute(directory)).is_ok_and(|m| !m.is_dir())
        });
        if let Some(file) = file {
            out.push(
                Diagnostic::error(messages::FILE_NOT_DIRECTORY)
                    .arg(merapi_diag::display_path(file)),
            );
            return (out, Outcome::Fail);
        }
    }
    if target < required_target(source) {
        match (&source_string, &target_string) {
            (_, None) => target = required_target(source),
            (Some(_), Some(_)) if ecj => {}
            (None, Some(t)) if jdk < LEGACY_CONFLICT_BEFORE => {
                out.push(
                    Diagnostic::warning(messages::TARGET_DEFAULT_SOURCE_CONFLICT_LEGACY)
                        .arg(t.clone())
                        .arg(name(source)),
                );
                return (out, Outcome::Fail);
            }
            (Some(s), Some(_)) if jdk < LEGACY_CONFLICT_BEFORE => {
                out.push(
                    Diagnostic::warning(messages::SOURCE_TARGET_CONFLICT_LEGACY)
                        .arg(s.clone())
                        .arg(name(required_target(source))),
                );
                return (out, Outcome::Fail);
            }
            (None, Some(t)) => {
                out.push(
                    Diagnostic::error(messages::TARGET_DEFAULT_SOURCE_CONFLICT)
                        .arg(name(source))
                        .arg(t.clone()),
                );
                return (out, Outcome::Fail);
            }
            (Some(s), Some(t)) => {
                out.push(
                    Diagnostic::error(messages::SOURCE_TARGET_CONFLICT)
                        .arg(s.clone())
                        .arg(t.clone()),
                );
                return (out, Outcome::Fail);
            }
        }
    }
    if options.flags.iter().any(|f| f == "--enable-preview") {
        if source_string.is_none() {
            out.push(Diagnostic::error(
                merapi_check::messages::PREVIEW_WITHOUT_SOURCE,
            ));
            return (out, Outcome::Fail);
        }
        if !ecj && source != jdk {
            out.push(
                Diagnostic::error(merapi_check::messages::PREVIEW_INVALID_RELEASE)
                    .arg(source_string.clone().unwrap_or_default())
                    .arg(jdk.to_string()),
            );
            return (out, Outcome::Fail);
        }
    }
    if !ecj
        && options.flags.iter().any(|f| f == "-profile")
        && m.boot_class_path.contains(&"--boot-class-path")
    {
        out.push(Diagnostic::error(messages::PROFILE_BOOTCLASSPATH_CONFLICT));
        failed = true;
    }
    if !task && options.source_path.is_some() && !m.module_source_path.is_empty() {
        out.push(Diagnostic::error(
            messages::SOURCEPATH_MODULESOURCEPATH_CONFLICT,
        ));
        failed = true;
    }
    if source < jdk && release.is_none() {
        let with_target = target_string
            .as_deref()
            .map(|t| format!(" -target {t}"))
            .unwrap_or_default();
        let note = |key: &str| match target_string.as_deref() {
            Some(t) => format!("(compiler.misc.{key}.with.target: {}, {t})", name(source)),
            None => format!("(compiler.misc.{key}: {})", name(source)),
        };
        let legacy = jdk < RELEASE_NOTE_SINCE;
        if source <= 8 {
            let default_bootclasspath = if ecj {
                m.boot_class_path.is_empty()
            } else {
                !m.boot_class_path.iter().any(|option| {
                    matches!(
                        *option,
                        "--boot-class-path"
                            | "-Xbootclasspath:"
                            | "-Xbootclasspath/a:"
                            | "-Xbootclasspath/p:"
                    )
                })
            };
            if default_bootclasspath {
                let runs_on = if with_target.is_empty() {
                    name(source)
                } else {
                    "8".to_string()
                };
                out.push(
                    Diagnostic::warning(if legacy {
                        messages::SOURCE_NO_BOOTCLASSPATH_LEGACY
                    } else {
                        messages::SOURCE_NO_BOOTCLASSPATH
                    })
                    .arg(name(source))
                    .arg(runs_on)
                    .arg(with_target)
                    .arg(note("source.no.bootclasspath"))
                    .lint("options"),
                );
            }
        } else if m.system.is_none() {
            out.push(
                Diagnostic::warning(if legacy {
                    messages::SOURCE_NO_SYSTEM_MODULES_PATH_LEGACY
                } else {
                    messages::SOURCE_NO_SYSTEM_MODULES_PATH
                })
                .arg(name(source))
                .arg(name(source))
                .arg(with_target)
                .arg(note("source.no.system.modules.path"))
                .lint("options"),
            );
        }
    }
    let obsolete_level = jdk >= RELEASE_7_REMOVED_SINCE;
    let mut obsolete = false;
    if source < MIN_LEVEL {
        out.push(
            Diagnostic::error(messages::OPTION_REMOVED_SOURCE)
                .arg(name(source))
                .arg(MIN_LEVEL.to_string()),
        );
        failed = true;
    } else if source == MIN_LEVEL && obsolete_level {
        out.push(
            Diagnostic::warning(messages::OPTION_OBSOLETE_SOURCE)
                .arg(name(source))
                .lint("options"),
        );
        obsolete = true;
    }
    if target < MIN_LEVEL {
        out.push(
            Diagnostic::error(messages::OPTION_REMOVED_TARGET)
                .arg(name(target))
                .arg(MIN_LEVEL.to_string()),
        );
        failed = true;
    } else if target == MIN_LEVEL && obsolete_level {
        out.push(
            Diagnostic::warning(messages::OPTION_OBSOLETE_TARGET)
                .arg(name(target))
                .lint("options"),
        );
        obsolete = true;
    }
    let mut not_allowed: Vec<&str> = Vec::new();
    if target > 8 {
        if !task {
            not_allowed.extend(m.boot_class_path.iter().copied());
        }
        if !ecj && options.flags.iter().any(|f| f == "-profile") {
            not_allowed.push("-profile");
        }
    } else if !ecj {
        let checks: [(&str, bool); 10] = [
            (
                "--module-source-path",
                !task && !m.module_source_path.is_empty(),
            ),
            (
                "--upgrade-module-path",
                !task && m.upgrade_module_path.is_some(),
            ),
            ("--system", !task && m.system.is_some()),
            ("--module-path", !task && m.module_path.is_some()),
            ("--add-modules", !m.add_modules.is_empty()),
            ("--add-exports", !m.add_exports.is_empty()),
            ("--add-opens", !m.add_opens.is_empty()),
            ("--add-reads", !m.add_reads.is_empty()),
            ("--limit-modules", !m.limit_modules.is_empty()),
            ("--patch-module", !task && !m.patch_module.is_empty()),
        ];
        not_allowed.extend(checks.iter().filter(|(_, set)| *set).map(|(n, _)| *n));
    }
    for option in not_allowed {
        out.push(
            Diagnostic::error(messages::OPTION_NOT_ALLOWED_WITH_TARGET)
                .arg(option)
                .arg(name(target)),
        );
        failed = true;
    }
    if !ecj
        && !m.module_source_path.is_empty()
        && options.output_dir.is_none()
        && !options.flags.iter().any(|f| f == "-proc:only")
    {
        out.push(Diagnostic::error(messages::NO_OUTPUT_DIR));
        failed = true;
    }
    if obsolete {
        out.push(Diagnostic::warning(messages::OPTION_OBSOLETE_SUPPRESSION).lint("options"));
    }
    if !ecj {
        for (option, values, special) in [
            (
                "--add-modules",
                &m.add_modules,
                &["ALL-SYSTEM", "ALL-MODULE-PATH"][..],
            ),
            ("--limit-modules", &m.limit_modules, &[][..]),
        ] {
            for name in values.iter().flat_map(|value| value.split(',')) {
                if name.is_empty()
                    || special.contains(&name)
                    || crate::options::is_name_for_source(name, source)
                {
                    continue;
                }
                out.push(
                    Diagnostic::error(messages::BAD_NAME_FOR_OPTION)
                        .arg(option)
                        .arg(name),
                );
                failed = true;
            }
        }
    }
    if !ecj
        && let Some(name) = &options.default_module_for_created_files
        && !crate::options::is_name_for_source(name, source)
    {
        out.push(
            Diagnostic::error(messages::BAD_NAME_FOR_OPTION)
                .arg("--default-module-for-created-files")
                .arg(name),
        );
        failed = true;
    }
    if !m.add_opens.is_empty() {
        out.push(Diagnostic::warning(messages::ADDOPENS_IGNORED).lint("options"));
    }
    if failed {
        return (out, Outcome::Fail);
    }
    (
        out,
        Outcome::Ok(Levels {
            source,
            target,
            release,
        }),
    )
}

fn refused_module_path(path: &std::path::Path) -> bool {
    let named = path
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| {
            name.rfind('.')
                .filter(|&dot| dot > 0)
                .map(|dot| &name[dot..])
        });
    !matches!(named, Some(".jar" | ".jmod"))
        && std::fs::metadata(crate::pipeline::absolute(path)).is_ok_and(|m| !m.is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;
    use merapi_diag::Mode;

    fn run(list: &[&str]) -> (Vec<&'static str>, Outcome) {
        let args = list.iter().map(|s| s.to_string()).collect();
        let options = crate::options::parse(Mode::Javac, args).unwrap();
        let (diags, outcome) = validate(&options, 27, None, false);
        (diags.iter().map(|d| d.key.code).collect(), outcome)
    }

    fn task(list: &[&str]) -> (Vec<&'static str>, Outcome) {
        let args = list.iter().map(|s| s.to_string()).collect();
        let options = crate::options::parse(Mode::Javac, args).unwrap();
        let (diags, outcome) = validate(&options, 27, None, true);
        (diags.iter().map(|d| d.key.code).collect(), outcome)
    }

    #[test]
    fn level_8_is_obsolete_since_jdk_20() {
        let args = ["-source", "8", "-target", "8"].map(str::to_string);
        let options = crate::options::parse(Mode::Javac, args.to_vec()).unwrap();
        let obsolete = |jdk| {
            let (diags, _) = validate(&options, jdk, None, false);
            diags
                .iter()
                .filter(|d| {
                    d.key == messages::OPTION_OBSOLETE_SOURCE
                        || d.key == messages::OPTION_OBSOLETE_TARGET
                })
                .count()
        };
        assert_eq!(obsolete(17), 0);
        assert_eq!(obsolete(21), 2);
    }

    #[test]
    fn lookups() {
        assert_eq!(lookup("1.8", 27, 2), Some(8));
        assert_eq!(lookup("8", 27, 2), Some(8));
        assert_eq!(lookup("1.10", 27, 2), Some(10));
        assert_eq!(lookup("1.11", 27, 2), None);
        assert_eq!(lookup("1.1", 27, 2), None);
        assert_eq!(lookup("1.1", 27, 1), Some(1));
        assert_eq!(lookup("4", 27, 2), None);
        assert_eq!(lookup("28", 27, 2), None);
        assert_eq!(lookup("28", 28, 2), Some(28));
        assert_eq!(lookup("08", 27, 2), None);
    }

    #[test]
    fn source_target_rules() {
        assert_eq!(
            run(&["-source", "17", "-target", "11"]).0,
            vec![messages::SOURCE_TARGET_CONFLICT.code]
        );
        assert_eq!(
            run(&["-target", "11"]).0,
            vec![messages::TARGET_DEFAULT_SOURCE_CONFLICT.code]
        );
        let (codes, outcome) = run(&["-source", "7"]);
        assert_eq!(
            codes,
            vec![
                messages::SOURCE_NO_BOOTCLASSPATH.code,
                messages::OPTION_REMOVED_SOURCE.code
            ]
        );
        assert_eq!(outcome, Outcome::Fail);
        let (codes, outcome) = run(&["-source", "11"]);
        assert_eq!(codes, vec![messages::SOURCE_NO_SYSTEM_MODULES_PATH.code]);
        assert_eq!(
            outcome,
            Outcome::Ok(Levels {
                source: 11,
                target: 27,
                release: None
            })
        );
        assert_eq!(run(&["-source", "30"]).1, Outcome::Usage);
        assert_eq!(
            run(&["-source", "8", "-target", "8", "--add-modules", "java.sql"]).0,
            vec![
                messages::SOURCE_NO_BOOTCLASSPATH.code,
                messages::OPTION_OBSOLETE_SOURCE.code,
                messages::OPTION_OBSOLETE_TARGET.code,
                messages::OPTION_NOT_ALLOWED_WITH_TARGET.code,
                messages::OPTION_OBSOLETE_SUPPRESSION.code,
            ]
        );
        assert_eq!(
            run(&["-source", "8", "-bootclasspath", "x"]).0,
            vec![
                messages::OPTION_OBSOLETE_SOURCE.code,
                messages::OPTION_NOT_ALLOWED_WITH_TARGET.code,
                messages::OPTION_OBSOLETE_SUPPRESSION.code,
            ]
        );
    }

    #[test]
    fn profile_bootclasspath_validation() {
        let (codes, outcome) = run(&[
            "-source", "8", "-target", "8", "-profile", "compact1", "-extdirs", "foo",
        ]);
        assert_eq!(
            codes,
            vec![
                messages::SOURCE_NO_BOOTCLASSPATH.code,
                messages::OPTION_OBSOLETE_SOURCE.code,
                messages::OPTION_OBSOLETE_TARGET.code,
                messages::OPTION_OBSOLETE_SUPPRESSION.code,
            ]
        );
        assert_eq!(
            outcome,
            Outcome::Ok(Levels {
                source: 8,
                target: 8,
                release: None
            })
        );
        let args = [
            "-source",
            "8",
            "-target",
            "8",
            "-profile",
            "compact1",
            "-Xbootclasspath/a:foo",
        ];
        let (codes, outcome) = run(&args);
        assert_eq!(
            codes,
            vec![
                messages::OPTION_OBSOLETE_SOURCE.code,
                messages::OPTION_OBSOLETE_TARGET.code,
                messages::OPTION_OBSOLETE_SUPPRESSION.code,
            ]
        );
        assert_eq!(
            outcome,
            Outcome::Ok(Levels {
                source: 8,
                target: 8,
                release: None
            })
        );
        let args = [
            "-source",
            "8",
            "-target",
            "8",
            "-profile",
            "compact1",
            "-Xbootclasspath:foo",
        ];
        let (codes, outcome) = run(&args);
        assert_eq!(
            codes,
            vec![
                messages::OPTION_OBSOLETE_SOURCE.code,
                messages::OPTION_OBSOLETE_TARGET.code,
                messages::OPTION_OBSOLETE_SUPPRESSION.code,
            ]
        );
        assert_eq!(
            outcome,
            Outcome::Ok(Levels {
                source: 8,
                target: 8,
                release: None
            })
        );
        for args in [
            vec![
                "-source",
                "8",
                "-target",
                "8",
                "-profile",
                "compact1",
                "-bootclasspath",
                "foo",
            ],
            vec![
                "-profile",
                "compact1",
                "-bootclasspath",
                "foo",
                "-source",
                "8",
                "-target",
                "8",
            ],
        ] {
            let (codes, outcome) = run(&args);
            assert_eq!(
                codes,
                vec![
                    messages::PROFILE_BOOTCLASSPATH_CONFLICT.code,
                    messages::OPTION_OBSOLETE_SOURCE.code,
                    messages::OPTION_OBSOLETE_TARGET.code,
                    messages::OPTION_OBSOLETE_SUPPRESSION.code,
                ]
            );
            assert_eq!(outcome, Outcome::Fail);
        }
    }

    #[test]
    fn default_module_name_uses_source_version() {
        let (codes, outcome) = run(&[
            "--default-module-for-created-files=_",
            "-source",
            "8",
            "-target",
            "8",
        ]);
        assert_eq!(
            codes,
            vec![
                messages::SOURCE_NO_BOOTCLASSPATH.code,
                messages::OPTION_OBSOLETE_SOURCE.code,
                messages::OPTION_OBSOLETE_TARGET.code,
                messages::OPTION_OBSOLETE_SUPPRESSION.code,
            ]
        );
        assert_eq!(
            outcome,
            Outcome::Ok(Levels {
                source: 8,
                target: 8,
                release: None
            })
        );
        let (codes, outcome) = run(&[
            "--default-module-for-created-files=_",
            "-source",
            "9",
            "-target",
            "9",
        ]);
        assert_eq!(
            codes,
            vec![
                messages::SOURCE_NO_SYSTEM_MODULES_PATH.code,
                messages::BAD_NAME_FOR_OPTION.code,
            ]
        );
        assert_eq!(outcome, Outcome::Fail);
    }

    #[test]
    fn release_conflicts() {
        let (codes, outcome) = run(&["--release", "27", "-source", "11", "-target", "11"]);
        assert_eq!(
            codes,
            vec![
                messages::RELEASE_OPTION_CONFLICT.code,
                messages::RELEASE_OPTION_CONFLICT.code
            ]
        );
        assert_eq!(outcome, Outcome::Usage);
        assert_eq!(run(&["--release", "7"]).1, Outcome::Usage);
        assert!(matches!(run(&["--release", "17"]).1, Outcome::Ok(_)));
        assert_eq!(
            run(&["--release", "27"]).1,
            Outcome::Ok(Levels {
                source: 27,
                target: 27,
                release: Some(27)
            })
        );
    }

    #[test]
    fn ecj_release_may_exceed_the_host_jdk() {
        let args: Vec<String> = ["--release", "25"].iter().map(|s| s.to_string()).collect();
        let mut options = crate::options::parse(Mode::Javac, args.clone()).unwrap();
        assert_eq!(validate(&options, 21, None, false).1, Outcome::Usage);
        options.mode = Mode::Ecj;
        assert_eq!(
            validate(&options, 21, None, false).1,
            Outcome::Ok(Levels {
                source: 25,
                target: 25,
                release: Some(25)
            })
        );
    }

    #[test]
    fn ecj_allows_module_options_at_target_8() {
        let list = ["-source", "8", "-target", "8", "--module-path", "m"];
        let (codes, outcome) = run(&list);
        assert_eq!(outcome, Outcome::Fail);
        assert!(codes.contains(&messages::OPTION_NOT_ALLOWED_WITH_TARGET.code));
        let args: Vec<String> = list.iter().map(|s| s.to_string()).collect();
        let mut options = crate::options::parse(Mode::Ecj, args).unwrap();
        options.mode = Mode::Ecj;
        assert!(matches!(
            validate(&options, 27, None, false).1,
            Outcome::Ok(Levels {
                source: 8,
                target: 8,
                release: None
            })
        ));
    }

    #[test]
    fn ecj_release_allows_bootclasspath_and_system() {
        let boot: Vec<String> = ["--release", "8", "-bootclasspath", "x"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let options = crate::options::parse(Mode::Ecj, boot.clone()).unwrap();
        assert_eq!(
            validate(&options, 21, None, false).1,
            Outcome::Ok(Levels {
                source: 8,
                target: 8,
                release: Some(8)
            })
        );
        let options = crate::options::parse(Mode::Javac, boot).unwrap();
        assert_eq!(validate(&options, 21, None, false).1, Outcome::Usage);
        let system: Vec<String> = ["--release", "21", "--system", "h"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let options = crate::options::parse(Mode::Ecj, system.clone()).unwrap();
        assert_eq!(
            validate(&options, 21, None, false).1,
            Outcome::Ok(Levels {
                source: 21,
                target: 21,
                release: Some(21)
            })
        );
        let options = crate::options::parse(Mode::Javac, system).unwrap();
        assert_eq!(validate(&options, 21, None, false).1, Outcome::Usage);
    }

    #[test]
    fn ecj_allows_target_below_source() {
        let list = ["-source", "17", "-target", "11"];
        let args: Vec<String> = list.iter().map(|s| s.to_string()).collect();
        let mut options = crate::options::parse(Mode::Ecj, args.clone()).unwrap();
        options.mode = Mode::Ecj;
        assert_eq!(
            validate(&options, 21, None, false).1,
            Outcome::Ok(Levels {
                source: 17,
                target: 11,
                release: None
            })
        );
        let options = crate::options::parse(Mode::Javac, args).unwrap();
        assert_eq!(validate(&options, 21, None, false).1, Outcome::Fail);
        assert_eq!(validate(&options, 27, None, false).1, Outcome::Fail);
    }

    #[test]
    fn task_ignores_file_manager_options() {
        assert!(matches!(
            task(&["--release", "21", "-extdirs", "lib"]).1,
            Outcome::Ok(_)
        ));
        assert!(matches!(
            task(&[
                "--release",
                "8",
                "-Xbootclasspath/a:x.jar",
                "--system",
                "none"
            ])
            .1,
            Outcome::Ok(_)
        ));
        assert_eq!(
            task(&["--release", "21", "-extdirs", "lib", "-source", "21"]).0,
            vec![messages::RELEASE_OPTION_CONFLICT.code]
        );
        assert_eq!(
            run(&["--release", "21", "-extdirs", "lib"]).1,
            Outcome::Usage
        );
        assert!(matches!(
            task(&[
                "-source",
                "8",
                "-target",
                "8",
                "--module-path",
                "m",
                "-sourcepath",
                "s",
                "--module-source-path",
                "t",
                "-d",
                "o"
            ])
            .1,
            Outcome::Ok(_)
        ));
        assert_eq!(
            task(&["-source", "8", "-target", "8", "--add-modules", "java.sql"]).1,
            Outcome::Fail
        );
        assert!(matches!(task(&["-bootclasspath", "x"]).1, Outcome::Ok(_)));
        assert_eq!(run(&["-bootclasspath", "x"]).1, Outcome::Fail);
    }
}
