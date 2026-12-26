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
            if !line.is_empty() {
                out.push('\n');
                out.push_str(line);
                out.push('\n');
                for unit in line.encode_utf16().take(position.col_utf16 as usize) {
                    out.push(if unit == u16::from(b'\t') { '\t' } else { ' ' });
                }
                out.push('^');
            }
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

pub(crate) fn resolve_positions(
    diagnostic: &Diagnostic,
    message: &str,
    sources: &SourceMap,
) -> String {
    if !message.contains(crate::catalog::POSITION_MARK) {
        return message.to_string();
    }
    let mut out = String::with_capacity(message.len());
    let mut parts = message.split(crate::catalog::POSITION_MARK);
    out.push_str(parts.next().unwrap_or_default());
    while let (Some(offset), Some(text)) = (parts.next(), parts.next()) {
        if let Some(label) = &diagnostic.primary {
            let file = sources.get(label.span.file);
            let line = file.line_col(label.span.range.start()).line;
            let offset = offset.parse::<u32>().unwrap_or_default();
            let position = file.line_col(merapi_span::TextSize::from(offset));
            let line_start = u32::from(file.line_range(position.line as usize - 1).start());
            let column = file
                .text()
                .get(line_start as usize..offset as usize)
                .map_or(0, |t| t.encode_utf16().count())
                + 1;
            if position.line == line {
                let _ = write!(out, "@{column}");
            } else {
                let _ = write!(out, "@{}:{column}", position.line);
            }
        }
        out.push_str(text);
    }
    out
}

pub(crate) fn render_raw(diagnostic: &Diagnostic, message: &str, sources: &SourceMap) -> String {
    let mut out = String::new();
    match &diagnostic.primary {
        Some(label) => {
            let file = sources.get(label.span.file);
            let text = file.text();
            let start = u32::from(label.span.range.start()) as usize;
            let position = file.line_col(label.span.range.start());
            let line_start =
                u32::from(file.line_range(position.line as usize - 1).start()) as usize;
            let mut column = 0u32;
            for c in text.get(line_start..start).unwrap_or_default().chars() {
                column = if c == '\t' {
                    column / 8 * 8 + 8
                } else {
                    column + c.len_utf16() as u32
                };
            }
            let name = file
                .path()
                .file_name()
                .map(|n| n.to_string_lossy())
                .unwrap_or_default();
            let _ = write!(out, "{}:{}:{}: ", name, position.line, column + 1);
        }
        None => match diagnostic
            .file
            .map(|f| sources.get(f).path().to_string_lossy().into_owned())
        {
            Some(path) if path.ends_with(".class") || path.ends_with(".class)") => {
                let _ = write!(out, "{}:-:-: ", crate::catalog::raw_file_name(&path));
            }
            _ => out.push_str("- "),
        },
    }
    out.push_str(message);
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
