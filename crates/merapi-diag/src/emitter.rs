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

pub struct Emitter {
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
            mode,
            format,
            errors: 0,
            warnings: 0,
            infos: 0,
            notes: 0,
            ecj_unit: None,
        }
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
        let message =
            crate::catalog::format_message(diagnostic.key.template(self.mode), &diagnostic.args);
        match self.format {
            Format::Human { color } => render::human::render(diagnostic, &message, sources, color),
            Format::Javac => render::javac::render(diagnostic, &message, sources),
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
        match self.format {
            Format::Human { color } => render::human::summary(self.errors, self.warnings, color),
            Format::Javac => render::javac::summary(self.errors, self.warnings),
            Format::Ecj => {
                render::ecj::summary(self.errors, self.warnings, self.infos + self.notes)
            }
        }
    }
}
