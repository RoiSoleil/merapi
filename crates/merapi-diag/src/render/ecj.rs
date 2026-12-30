use std::fmt::Write;

use merapi_span::{SourceMap, TextSize};

use crate::diagnostic::{Diagnostic, Severity};

const SEPARATOR: &str = "----------";

fn shown_path(path: &std::path::Path) -> String {
    if let Some(found) = merapi_span::archived::split(path) {
        return found.entry.to_string();
    }
    let absolute = std::path::absolute(path);
    absolute
        .unwrap_or_else(|_| path.to_path_buf())
        .display()
        .to_string()
}

fn severity_word(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "ERROR",
        Severity::Warning => "WARNING",
        Severity::Info | Severity::Note => "INFO",
    }
}

pub(crate) fn unplaced(severity: Severity, message: &str, index: usize) -> String {
    format!("{index}. {}: {message}\n", severity_word(severity))
}

const BEFORE_PARSING: &str = "M3353";

pub(crate) fn render(
    diagnostic: &Diagnostic,
    message: &str,
    sources: &SourceMap,
    index: usize,
    opens_unit: bool,
) -> String {
    let mut out = String::new();
    let Some(label) = &diagnostic.primary else {
        let _ = writeln!(out, "{message}");
        return out;
    };
    let file = sources.get(label.span.file);
    if opens_unit {
        out.push_str(SEPARATOR);
        out.push('\n');
    }
    let line_index = file.line_index(label.span.range.start());
    let _ = write!(
        out,
        "{}. {} in {} (at line {})\n\t",
        index,
        severity_word(diagnostic.severity),
        shown_path(file.path()),
        match diagnostic.key.code {
            BEFORE_PARSING => 0,
            _ => line_index + 1,
        }
    );
    let text = file.text();
    let first_line = file.line_range(line_index);
    let range = label.span.range;
    let last_char = if range.is_empty() {
        range.start()
    } else {
        range.end() - TextSize::from(1)
    };
    let ends_line = !range.is_empty()
        && usize::from(range.end()) < text.len()
        && text.as_bytes()[usize::from(last_char)] == b'\n';
    let last_line = match ends_line {
        true => file.line_range(file.line_index(range.end())),
        false => file.line_range(file.line_index(last_char)),
    };
    let begin = usize::from(first_line.start());
    let begin = begin
        + text[begin..]
            .bytes()
            .take_while(|b| *b == b' ' || *b == b'\t')
            .count();
    let begin = begin.min(usize::from(last_line.end()));
    let end = usize::from(last_line.end()).max(begin);
    out.push_str(&text[begin..end]);
    out.push_str("\n\t");
    let start = usize::from(label.span.range.start());
    for c in text[begin.min(start)..start].chars() {
        out.push(if c == '\t' { '\t' } else { ' ' });
    }
    let marked_end = if range.is_empty() {
        start + text[start..].chars().next().map_or(0, char::len_utf8)
    } else {
        usize::from(range.end()).min(text.len())
    };
    for _ in text[start..marked_end.max(start)].encode_utf16() {
        out.push('^');
    }
    out.push('\n');
    out.push_str(message);
    out.push('\n');
    out.push_str(SEPARATOR);
    out.push('\n');
    out
}

pub(crate) fn summary(errors: usize, reported: usize, infos: usize, tasks: usize) -> String {
    let warnings = reported + tasks;
    let problems = errors + warnings + infos;
    if problems == 0 {
        return String::new();
    }
    let count = |n: usize, one: &str, many: &str| {
        if n == 1 {
            one.to_string()
        } else {
            format!("{n} {many}")
        }
    };
    let error_message = (errors > 0).then(|| count(errors, "1 error", "errors"));
    let warning_message = (warnings > 0).then(|| count(warnings, "1 warning", "warnings"));
    let info_message = (infos > 0).then(|| count(infos, "1 info", "infos"));
    let line = if problems == 1 {
        let what = error_message
            .or(info_message)
            .or(warning_message)
            .unwrap_or_default();
        format!("1 problem ({what})")
    } else if problems == infos || problems == errors || problems == reported {
        let what = error_message
            .or(warning_message)
            .or(info_message)
            .unwrap_or_default();
        format!("{problems} problems ({what})")
    } else if infos == 0 {
        format!(
            "{problems} problems ({}, {})",
            error_message.unwrap_or_else(|| "null".to_string()),
            warning_message.unwrap_or_default()
        )
    } else {
        format!(
            "{problems} problems ({}, {}, {})",
            error_message.unwrap_or_else(|| format!("{errors} errors")),
            warning_message.unwrap_or_else(|| format!("{warnings} warnings")),
            info_message.unwrap_or_default()
        )
    };
    format!("{line}\n")
}
