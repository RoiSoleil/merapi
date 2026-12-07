use std::fmt::Write;

use merapi_span::SourceMap;

use crate::diagnostic::{Diagnostic, Severity};

fn prefix(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error: ",
        Severity::Warning => "warning: ",
        Severity::Info | Severity::Note => "Note: ",
    }
}

pub(crate) fn render(diagnostic: &Diagnostic, message: &str, sources: &SourceMap) -> String {
    let mut out = String::new();
    let lint = diagnostic
        .lint
        .map(|category| format!("[{category}] "))
        .unwrap_or_default();
    let (summary, details) = match message.split_once('\n') {
        Some((first, rest)) => (first, Some(rest)),
        None => (message, None),
    };
    match &diagnostic.primary {
        Some(label) => {
            let file = sources.get(label.span.file);
            let position = file.line_col(label.span.range.start());
            let line_index = position.line as usize - 1;
            let _ = write!(
                out,
                "{}:{}: {}{}{}",
                crate::platform::display_path(file.path()),
                position.line,
                prefix(diagnostic.severity),
                lint,
                summary
            );
            let line = file.line_text(line_index);
            out.push('\n');
            out.push_str(line);
            out.push('\n');
            for unit in line.encode_utf16().take(position.col_utf16 as usize) {
                out.push(if unit == u16::from(b'\t') { '\t' } else { ' ' });
            }
            out.push('^');
        }
        None => {
            if let Some(file) = diagnostic.file
                && matches!(diagnostic.severity, Severity::Error | Severity::Warning)
            {
                let _ = write!(
                    out,
                    "{}: ",
                    crate::platform::display_path(sources.get(file).path())
                );
            }
            let _ = write!(out, "{}{}{}", prefix(diagnostic.severity), lint, summary);
        }
    }
    if let Some(details) = details {
        out.push('\n');
        out.push_str(details);
    }
    out.push('\n');
    out
}

pub(crate) fn summary(errors: usize, warnings: usize) -> String {
    let mut out = String::new();
    if errors > 0 {
        let noun = if errors == 1 { "error" } else { "errors" };
        let _ = writeln!(out, "{errors} {noun}");
    }
    if warnings > 0 {
        let noun = if warnings == 1 { "warning" } else { "warnings" };
        let _ = writeln!(out, "{warnings} {noun}");
    }
    out
}
