use std::fmt::Write;

use merapi_span::{SourceFile, SourceMap};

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

pub(crate) fn render_layout(
    diagnostic: &Diagnostic,
    message: &str,
    sources: &SourceMap,
    layout: &crate::Layout,
) -> String {
    let prefix = match diagnostic.severity {
        Severity::Error => "error: ",
        Severity::Warning => "warning: ",
        Severity::Info | Severity::Note => "Note: ",
    };
    let utf16_offset = |file: &SourceFile, offset: u32| -> u32 {
        file.text()
            .get(..offset as usize)
            .map_or(0, |text| text.encode_utf16().count() as u32)
    };
    let position = diagnostic.primary.as_ref().map(|label| {
        let file = sources.get(label.span.file);
        let start = u32::from(label.span.range.start());
        let end = u32::from(label.span.range.end());
        let line_col = file.line_col(label.span.range.start());
        let line_start = u32::from(file.line_range(line_col.line as usize - 1).start());
        let column = file
            .text()
            .get(line_start as usize..start as usize)
            .map_or(0, |text| text.encode_utf16().count())
            + 1;
        (
            file.path().to_path_buf(),
            line_col.line,
            column,
            utf16_offset(&file, start),
            utf16_offset(&file, end),
        )
    });
    let source_path = position
        .as_ref()
        .map(|(path, ..)| path.clone())
        .or_else(|| {
            diagnostic
                .file
                .map(|file| sources.get(file).path().to_path_buf())
        });
    let class_source = position.is_none()
        && diagnostic.file.is_some_and(|file| {
            sources
                .get(file)
                .path()
                .extension()
                .is_some_and(|extension| extension == "class")
        });
    let pattern = if position.is_some() {
        &layout.pos
    } else if class_source {
        &layout.class
    } else {
        &layout.nopos
    };
    let lint = diagnostic
        .lint
        .map(|category| format!("[{category}] "))
        .unwrap_or_default();
    let mut out = String::new();
    let mut chars = pattern.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let Some(meta) = chars.next() else {
            out.push('%');
            break;
        };
        match meta {
            'b' => {
                if let Some(path) = &source_path {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    out.push_str(&name);
                }
            }
            'f' => {
                if let Some(path) = &source_path {
                    out.push_str(&crate::platform::display_path(path));
                }
            }
            'l' => {
                if let Some((_, line, ..)) = &position {
                    let _ = write!(out, "{line}");
                }
            }
            'c' => {
                if let Some((_, _, column, ..)) = &position {
                    let _ = write!(out, "{column}");
                }
            }
            'o' | 's' => {
                if let Some((_, _, _, start, _)) = &position {
                    let _ = write!(out, "{start}");
                }
            }
            'e' => {
                if let Some((_, _, _, _, end)) = &position {
                    let _ = write!(out, "{end}");
                }
            }
            'p' => out.push_str(prefix),
            't' => {
                if diagnostic.severity != Severity::Error || position.is_none() {
                    out.push_str(prefix);
                }
            }
            'L' => out.push_str(&lint),
            'm' => out.push_str(message),
            '_' => out.push(' '),
            '%' => out.push('%'),
            other => out.push(other),
        }
    }
    let source = diagnostic.primary.as_ref().and_then(|label| {
        let file = sources.get(label.span.file);
        let position = file.line_col(label.span.range.start());
        let line = file.line_text(position.line as usize - 1);
        if line.is_empty() {
            return None;
        }
        let mut text = String::new();
        text.push('\n');
        text.push_str(line);
        text.push('\n');
        for unit in line.encode_utf16().take(position.col_utf16 as usize) {
            text.push(if unit == u16::from(b'\t') { '\t' } else { ' ' });
        }
        text.push('^');
        Some(text)
    });
    if let Some(source) = source {
        if let Some(at) = out.find('\n') {
            out.insert_str(at, &source);
        } else {
            out.push_str(&source);
        }
    }
    out.push('\n');
    out
}
