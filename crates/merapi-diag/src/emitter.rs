use merapi_span::{FileId, SourceMap};

use crate::diagnostic::{Diagnostic, Severity};
use crate::render;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Mode {
    Merapi,
    Javac,
    Ecj,
}

impl Mode {
    pub fn parse(name: &str) -> Option<Mode> {
        match name {
            "merapi" => Some(Mode::Merapi),
            "javac" => Some(Mode::Javac),
            "ecj" => Some(Mode::Ecj),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Mode::Merapi => "merapi",
            Mode::Javac => "javac",
            Mode::Ecj => "ecj",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Format {
    Human { color: bool },
    Javac,
    Raw,
    Ecj,
}

impl Format {
    pub fn for_mode(mode: Mode, color: bool) -> Format {
        match mode {
            Mode::Merapi => Format::Human { color },
            Mode::Javac => Format::Javac,
            Mode::Ecj => Format::Ecj,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Collected {
    pub severity: Severity,
    pub mandatory: bool,
    pub code: &'static str,
    pub message: String,
    pub path: Option<std::path::PathBuf>,
    pub start: Option<u32>,
    pub end: Option<u32>,
    pub line: Option<u32>,
    pub column: Option<u32>,
}

fn collected(diagnostic: &Diagnostic, message: &str, sources: &SourceMap) -> Collected {
    let mandatory = diagnostic.severity == Severity::Warning
        && matches!(
            diagnostic.lint,
            Some("deprecation" | "removal" | "unchecked" | "preview")
        );
    let mut out = Collected {
        severity: diagnostic.severity,
        mandatory,
        code: diagnostic.key.code,
        message: message.to_string(),
        path: None,
        start: None,
        end: None,
        line: None,
        column: None,
    };
    if diagnostic.primary.is_none()
        && let Some(file) = diagnostic.file
    {
        out.path = Some(sources.get(file).path().to_path_buf());
    }
    if let Some(label) = &diagnostic.primary {
        let file = sources.get(label.span.file);
        let text = file.text();
        let start = u32::from(label.span.range.start()) as usize;
        let end = u32::from(label.span.range.end()) as usize;
        let units = |at: usize| text.get(..at).map_or(0, |t| t.encode_utf16().count()) as u32;
        let position = file.line_col(label.span.range.start());
        let line_start = u32::from(file.line_range(position.line as usize - 1).start()) as usize;
        let mut column = 0u32;
        for c in text.get(line_start..start).unwrap_or_default().chars() {
            column = if c == '\t' {
                column / 8 * 8 + 8
            } else {
                column + c.len_utf16() as u32
            };
        }
        out.path = Some(file.path().to_path_buf());
        out.start = Some(units(start));
        out.end = Some(units(end));
        out.line = Some(position.line);
        out.column = Some(column + 1);
    }
    out
}

pub struct Emitter {
    collected: Option<Vec<Collected>>,
    listener: bool,
    mode: Mode,
    format: Format,
    errors: usize,
    warnings: usize,
    infos: usize,
    notes: usize,
    ecj_unit: Option<Option<FileId>>,
}

impl Emitter {
    pub fn new(mode: Mode, format: Format) -> Emitter {
        Emitter {
            collected: None,
            listener: false,
            mode,
            format,
            errors: 0,
            warnings: 0,
            infos: 0,
            notes: 0,
            ecj_unit: None,
        }
    }

    pub fn collect(&mut self, listener: bool) {
        self.collected = Some(Vec::new());
        self.listener = listener;
    }

    pub fn raw(&self) -> bool {
        self.format == Format::Raw && !self.listener
    }

    pub fn listener(&self) -> bool {
        self.listener
    }

    pub fn take_collected(&mut self) -> Vec<Collected> {
        self.collected.take().unwrap_or_default()
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn error_count(&self) -> usize {
        self.errors
    }

    pub fn warning_count(&self) -> usize {
        self.warnings
    }

    pub fn emit(&mut self, diagnostic: &Diagnostic, sources: &SourceMap) -> String {
        match diagnostic.severity {
            Severity::Error => self.errors += 1,
            Severity::Warning => self.warnings += 1,
            Severity::Info => self.infos += 1,
            Severity::Note => self.notes += 1,
        }
        if self.raw() {
            let raw = !diagnostic.key.raw.is_empty();
            let message = if raw {
                crate::catalog::format_raw(diagnostic.key.raw, &diagnostic.args)
            } else {
                let mut message = crate::catalog::format_message(
                    diagnostic.key.template(self.mode),
                    &diagnostic.args,
                );
                message.push_str(&diagnostic.where_clause);
                crate::names::simplify(&message).into_owned()
            };
            let message = render::javac::resolve_positions(diagnostic, &message, sources);
            if let Some(list) = &mut self.collected {
                list.push(collected(diagnostic, &message, sources));
            }
            return if raw {
                render::javac::render_raw(diagnostic, &message, sources)
            } else {
                render::javac::render(diagnostic, &message, sources)
            };
        }
        let mut message =
            crate::catalog::format_message(diagnostic.key.template(self.mode), &diagnostic.args);
        if self.mode != Mode::Ecj {
            message.push_str(&diagnostic.where_clause);
        }
        if let std::borrow::Cow::Owned(simple) = crate::names::simplify(&message) {
            message = simple;
        }
        if let Some(list) = &mut self.collected {
            list.push(collected(diagnostic, &message, sources));
            if self.listener {
                return String::new();
            }
        }
        match self.format {
            Format::Human { color } => render::human::render(diagnostic, &message, sources, color),
            Format::Javac | Format::Raw => render::javac::render(diagnostic, &message, sources),
            Format::Ecj => {
                let unit = diagnostic.primary.as_ref().map(|label| label.span.file);
                let opens_unit = self.ecj_unit != Some(unit);
                self.ecj_unit = Some(unit);
                let index = self.errors + self.warnings + self.infos + self.notes;
                render::ecj::render(diagnostic, &message, sources, index, opens_unit)
            }
        }
    }

    pub fn summary(&self) -> String {
        if self.listener {
            return String::new();
        }
        match self.format {
            Format::Human { color } => render::human::summary(self.errors, self.warnings, color),
            Format::Javac | Format::Raw => render::javac::summary(self.errors, self.warnings),
            Format::Ecj => {
                render::ecj::summary(self.errors, self.warnings, self.infos + self.notes)
            }
        }
    }
}
