use std::fmt::Write;

use merapi_span::SourceMap;

use crate::diagnostic::{Diagnostic, Label, Severity};

struct Style {
    color: bool,
}

impl Style {
    fn paint(&self, code: &str, text: &str) -> String {
        if self.color {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }

    fn severity(&self, severity: Severity, text: &str) -> String {
        let code = match severity {
            Severity::Error => "1;31",
            Severity::Warning => "1;33",
            Severity::Info | Severity::Note => "1;36",
        };
        self.paint(code, text)
    }

    fn gutter(&self, text: &str) -> String {
        self.paint("1;34", text)
    }

    fn bold(&self, text: &str) -> String {
        self.paint("1", text)
    }
}

fn severity_name(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Info => "info",
        Severity::Note => "note",
    }
}

pub(crate) fn render(
    diagnostic: &Diagnostic,
    message: &str,
    sources: &SourceMap,
    color: bool,
) -> String {
    let style = Style { color };
    let mut out = String::new();
    let head = format!(
        "{}[{}]",
        severity_name(diagnostic.severity),
        diagnostic.key.code
    );
    let _ = writeln!(
        out,
        "{}{}",
        style.severity(diagnostic.severity, &head),
        style.bold(&format!(": {message}"))
    );
    let labels: Vec<(&Label, bool)> = diagnostic
        .primary
        .iter()
        .map(|label| (label, true))
        .chain(diagnostic.secondary.iter().map(|label| (label, false)))
        .collect();
    let width = labels
        .iter()
        .map(|(label, _)| {
            let file = sources.get(label.span.file);
            file.line_col(label.span.range.start())
                .line
                .to_string()
                .len()
        })
        .max()
        .unwrap_or(0);
    let pad = " ".repeat(width);
    let mut current_file = None;
    for (label, primary) in &labels {
        let file = sources.get(label.span.file);
        let start = file.line_col(label.span.range.start());
        if current_file != Some(label.span.file) {
            current_file = Some(label.span.file);
            let _ = writeln!(
                out,
                "{}{} {}:{}:{}",
                pad,
                style.gutter("-->"),
                file.path().display(),
                start.line,
                start.col_utf16 + 1
            );
            let _ = writeln!(out, "{} {}", pad, style.gutter("|"));
        }
        let line_index = start.line as usize - 1;
        let line_range = file.line_range(line_index);
        let line = file.line_text(line_index);
        let _ = writeln!(
            out,
            "{} {} {}",
            style.gutter(&format!("{:>width$}", start.line)),
            style.gutter("|"),
            line.replace('\t', "    ")
        );
        let range_start =
            usize::from(label.span.range.start() - line_range.start()).min(line.len());
        let range_end = usize::from(label.span.range.end().min(line_range.end()))
            .saturating_sub(usize::from(line_range.start()))
            .max(range_start);
        let indent: usize = line[..range_start]
            .chars()
            .map(|c| if c == '\t' { 4 } else { 1 })
            .sum();
        let marks = line[range_start..range_end].chars().count().max(1);
        let mark = if *primary { "^" } else { "-" };
        let mut underline = format!("{}{}", " ".repeat(indent), mark.repeat(marks));
        if let Some(text) = &label.message {
            underline.push(' ');
            underline.push_str(text);
        }
        let underline = if *primary {
            style.severity(diagnostic.severity, &underline)
        } else {
            style.gutter(&underline)
        };
        let _ = writeln!(out, "{} {} {}", pad, style.gutter("|"), underline);
    }
    for (kind, items) in [("note", &diagnostic.notes), ("help", &diagnostic.help)] {
        for item in items {
            let _ = writeln!(
                out,
                "{} {} {}: {}",
                pad,
                style.gutter("="),
                style.bold(kind),
                item
            );
        }
    }
    if let Some(lint) = diagnostic.lint {
        let _ = writeln!(
            out,
            "{} {} {}: `-Xlint:{}` is enabled",
            pad,
            style.gutter("="),
            style.bold("note"),
            lint
        );
    }
    out.push('\n');
    out
}

pub(crate) fn summary(errors: usize, warnings: usize, color: bool) -> String {
    let style = Style { color };
    let mut out = String::new();
    if warnings > 0 {
        let noun = if warnings == 1 { "warning" } else { "warnings" };
        let _ = writeln!(
            out,
            "{}{}",
            style.severity(Severity::Warning, "warning"),
            style.bold(&format!(": {warnings} {noun} emitted"))
        );
    }
    if errors > 0 {
        let noun = if errors == 1 { "error" } else { "errors" };
        let _ = writeln!(
            out,
            "{}{}",
            style.severity(Severity::Error, "error"),
            style.bold(&format!(": aborting due to {errors} previous {noun}"))
        );
    }
    out
}
