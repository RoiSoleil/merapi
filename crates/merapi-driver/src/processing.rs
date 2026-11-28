use std::path::{Path, PathBuf};

use merapi_diag::{Diagnostic, Severity, messages};
use merapi_jvm::{DiagnosticKind, HostDiagnostic, HostRequest, HostStatus, VmConfig};
use merapi_span::{FileId, SourceMap, Span, TextRange, TextSize};

use crate::ExitCode;
use crate::options::Options;
use crate::report::Reporter;

pub(crate) enum Outcome {
    Continue {
        sources: Vec<PathBuf>,
        classes: bool,
        rewritten: Vec<(PathBuf, String)>,
    },
    Stop(ExitCode),
}

fn kept(d: &HostDiagnostic, proc_only: bool) -> bool {
    if d.code == "compiler.warn.proc.proc-only.requested.no.procs" {
        return proc_only;
    }
    d.kind == DiagnosticKind::Error || d.code.contains(".proc.")
}

fn utf16_to_byte(text: &str, position: u64) -> TextSize {
    let mut units = 0u64;
    for (index, c) in text.char_indices() {
        if units >= position {
            return TextSize::new(index as u32);
        }
        units += c.len_utf16() as u64;
    }
    TextSize::of(text)
}

pub(crate) struct Files<'s> {
    sources: &'s SourceMap,
    known: std::collections::HashMap<PathBuf, FileId>,
    charset: crate::encoding::Charset,
}

impl<'s> Files<'s> {
    pub(crate) fn new(
        sources: &'s SourceMap,
        files: &[FileId],
        charset: crate::encoding::Charset,
    ) -> Files<'s> {
        let known = files
            .iter()
            .map(|&f| (crate::pipeline::canonical(sources.get(f).path()), f))
            .collect();
        Files {
            sources,
            known,
            charset,
        }
    }

    pub(crate) fn load(&mut self, path: &Path) -> Option<FileId> {
        let key = crate::pipeline::canonical(path);
        if let Some(&id) = self.known.get(&key) {
            return Some(id);
        }
        let bytes = std::fs::read(path).ok()?;
        let text = self.charset.decode_lossy(&bytes);
        let id = self.sources.add(path.to_path_buf(), text);
        self.known.insert(key, id);
        Some(id)
    }
}

fn token_at(text: &str, offset: usize) -> &str {
    let rest = &text[offset..];
    let Some(first) = rest.chars().next() else {
        return "";
    };
    let end = if first == '"' {
        let mut escaped = false;
        rest.char_indices()
            .skip(1)
            .find(|&(_, c)| {
                let done = c == '"' && !escaped;
                escaped = c == '\\' && !escaped;
                done
            })
            .map_or(rest.len(), |(i, _)| i + 1)
    } else if first.is_alphanumeric() || first == '_' || first == '$' {
        rest.char_indices()
            .find(|&(_, c)| !(c.is_alphanumeric() || c == '_' || c == '$'))
            .map_or(rest.len(), |(i, _)| i)
    } else {
        first.len_utf8()
    };
    &rest[..end]
}

fn line_start(text: &str, line: usize) -> Option<usize> {
    if line == 0 {
        return Some(0);
    }
    text.match_indices('\n').nth(line - 1).map(|(i, _)| i + 1)
}

fn map_offset(rewritten: &str, original: &str, offset: usize) -> Option<usize> {
    let line = rewritten[..offset].matches('\n').count();
    let from = line_start(rewritten, line)?;
    let to = line_start(original, line)?;
    let original_line = original[to..].split('\n').next().unwrap_or_default();
    let rewritten_line = rewritten[from..].split('\n').next().unwrap_or_default();
    let token = token_at(rewritten, offset);
    let indent = original_line.len() - original_line.trim_start().len();
    if token.trim().is_empty() {
        return Some(to + indent);
    }
    let ordinal = rewritten_line[..offset - from].matches(token).count();
    let found: Vec<usize> = original_line.match_indices(token).map(|(i, _)| i).collect();
    let at = found
        .get(ordinal)
        .or(found.last())
        .copied()
        .unwrap_or(indent);
    Some(to + at)
}

pub(crate) fn to_original(
    d: &Diagnostic,
    rewritten: &std::collections::HashMap<FileId, FileId>,
    sources: &SourceMap,
) -> Diagnostic {
    let mut mapped = d.clone();
    let labels = mapped.primary.iter_mut().chain(mapped.secondary.iter_mut());
    for label in labels {
        let Some(&original) = rewritten.get(&label.span.file) else {
            continue;
        };
        let new_text = sources.get(label.span.file);
        let old_text = sources.get(original);
        let start = u32::from(label.span.range.start()) as usize;
        let Some(at) = map_offset(new_text.text(), old_text.text(), start) else {
            continue;
        };
        let len = u32::from(label.span.range.len()) as usize;
        let same = new_text
            .text()
            .get(start..start + len)
            .is_some_and(|t| old_text.text()[at..].starts_with(t));
        let len = if same { len } else { 0 };
        label.span = Span::new(
            original,
            TextRange::at(TextSize::new(at as u32), TextSize::new(len as u32)),
        );
    }
    mapped
}

fn vm_options(options: &Options, java_home: &Path) -> Vec<String> {
    let mut out = vec![format!("-Dapplication.home={}", java_home.display())];
    if let Some(cp) = std::env::var_os("CLASSPATH") {
        out.push(format!("-Denv.class.path={}", cp.to_string_lossy()));
    }
    out.extend(options.vm_options());
    out
}

fn convert(d: &HostDiagnostic, files: &mut Files<'_>) -> Diagnostic {
    let severity = match d.kind {
        DiagnosticKind::Error => Severity::Error,
        DiagnosticKind::Warning | DiagnosticKind::MandatoryWarning => Severity::Warning,
        DiagnosticKind::Note | DiagnosticKind::Other => Severity::Note,
    };
    let mut diagnostic = Diagnostic::new(severity, messages::HOST_MESSAGE).arg(d.message.clone());
    if let (Some(path), Some(position)) = (&d.path, d.position)
        && let Some(file) = files.load(path)
    {
        let offset = utf16_to_byte(files.sources.get(file).text(), position);
        diagnostic = diagnostic.at(Span::new(file, TextRange::empty(offset)));
    }
    diagnostic
}

pub(crate) fn start(options: &Options, java_home: &Path, paths: &[PathBuf]) -> merapi_jvm::Pending {
    let mut host_options = options.host_options();
    host_options.push("-proc:only".into());
    host_options.push("-implicit:none".into());
    let config = VmConfig {
        java_home: java_home.to_path_buf(),
        options: vm_options(options, java_home),
    };
    let request = HostRequest {
        options: host_options,
        files: paths.iter().map(|p| p.display().to_string()).collect(),
        class_names: options.class_names.clone(),
    };
    merapi_jvm::spawn_process(&config, request)
}

pub(crate) fn finish(
    options: &Options,
    java_home: &Path,
    pending: merapi_jvm::Pending,
    files: &mut Files<'_>,
    reporter: &mut Reporter<'_, '_, '_>,
) -> Outcome {
    let proc_only = options.proc_mode_is("only");
    let result = match pending.wait() {
        Ok(result) => result,
        Err(error) => {
            reporter.emit(&[Diagnostic::error(messages::JVM_UNAVAILABLE).arg(error.to_string())]);
            return Outcome::Stop(reporter.finish());
        }
    };
    if !result.stdout.is_empty() {
        let stdout =
            merapi_diag::without_line_separator(&result.stdout, merapi_diag::LINE_SEPARATOR);
        let _ = write!(reporter.out.stdout, "{stdout}");
    }
    if !result.output.is_empty() {
        let output =
            merapi_diag::without_line_separator(&result.output, merapi_diag::LINE_SEPARATOR);
        let _ = write!(reporter.out.stderr, "{output}");
    }
    let diagnostics: Vec<Diagnostic> = result
        .diagnostics
        .iter()
        .filter(|d| kept(d, proc_only))
        .map(|d| convert(d, files))
        .collect();
    reporter.emit(&diagnostics);
    match result.status {
        HostStatus::Ok => {}
        HostStatus::Error => return Outcome::Stop(reporter.finish()),
        HostStatus::Usage => {
            let _ = write!(reporter.out.stderr, "{}", crate::usage_text(options.mode));
            return Outcome::Stop(ExitCode::CommandLine);
        }
        HostStatus::SysErr => return Outcome::Stop(ExitCode::System),
        HostStatus::Abnormal => return Outcome::Stop(ExitCode::Abnormal),
        HostStatus::Unavailable => {
            reporter.emit(&[Diagnostic::error(messages::JVM_UNAVAILABLE)
                .arg(format!("{} has no Java compiler", java_home.display()))]);
            return Outcome::Stop(reporter.finish());
        }
    }
    if proc_only {
        return Outcome::Stop(reporter.finish());
    }
    Outcome::Continue {
        sources: result.sources,
        classes: !result.classes.is_empty(),
        rewritten: result.rewritten,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewritten_offsets() {
        let original = "class A {\n    void f() {\n        g(1, \"x\");\n    }\n}\n";
        let rewritten = "class A {\n    void f() {\n if (p) throw null; g(1, \"x\"); }\n\n}\n";
        let at = rewritten.find("\"x\"").unwrap();
        let mapped = map_offset(rewritten, original, at).unwrap();
        assert_eq!(&original[mapped..mapped + 3], "\"x\"");
        let g = rewritten.find("g(").unwrap();
        assert_eq!(
            &original[map_offset(rewritten, original, g).unwrap()..][..2],
            "g("
        );
        assert_eq!(token_at("foo.bar", 0), "foo");
        assert_eq!(token_at("\"a\\\"b\" +", 0), "\"a\\\"b\"");
    }

    #[test]
    fn utf16_offsets() {
        assert_eq!(utf16_to_byte("abc", 1), TextSize::new(1));
        assert_eq!(utf16_to_byte("é𝄞x", 3), TextSize::new(6));
        assert_eq!(utf16_to_byte("ab", 9), TextSize::new(2));
    }

    #[test]
    fn host_diagnostic_filter() {
        let d = |kind, code: &str| HostDiagnostic {
            kind,
            code: code.into(),
            path: None,
            position: None,
            line: None,
            column: None,
            message: String::new(),
        };
        assert!(kept(
            &d(DiagnosticKind::Note, "compiler.note.proc.messager"),
            false
        ));
        assert!(kept(
            &d(DiagnosticKind::Error, "compiler.err.cant.resolve"),
            false
        ));
        assert!(!kept(
            &d(DiagnosticKind::Warning, "compiler.warn.has.been.deprecated"),
            false
        ));
        let none = "compiler.warn.proc.proc-only.requested.no.procs";
        assert!(!kept(&d(DiagnosticKind::Warning, none), false));
        assert!(kept(&d(DiagnosticKind::Warning, none), true));
    }
}
