use merapi_span::Span;

use crate::catalog::MessageKey;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Severity {
    Note,
    Info,
    Warning,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    pub span: Span,
    pub message: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub key: MessageKey,
    pub args: Vec<String>,
    pub primary: Option<Label>,
    pub secondary: Vec<Label>,
    pub notes: Vec<String>,
    pub help: Vec<String>,
    pub lint: Option<&'static str>,
    pub file: Option<merapi_span::FileId>,
    pub where_clause: String,
    pub fallback: Vec<Diagnostic>,
    pub lower: bool,
    pub repeat: bool,
    pub recovered: bool,
    pub region: bool,
    pub nopos_file: Option<merapi_span::FileId>,
    pub compressed: bool,
    pub declared_at: Option<merapi_span::TextSize>,
    pub cast_mismatch_guards: bool,
}

impl Diagnostic {
    pub fn new(severity: Severity, key: MessageKey) -> Diagnostic {
        Diagnostic {
            severity,
            key,
            args: Vec::new(),
            primary: None,
            secondary: Vec::new(),
            notes: Vec::new(),
            help: Vec::new(),
            lint: None,
            file: None,
            where_clause: String::new(),
            fallback: Vec::new(),
            lower: false,
            repeat: false,
            recovered: false,
            region: false,
            nopos_file: None,
            compressed: false,
            declared_at: None,
            cast_mismatch_guards: false,
        }
    }

    pub fn error(key: MessageKey) -> Diagnostic {
        Diagnostic::new(Severity::Error, key)
    }

    pub fn warning(key: MessageKey) -> Diagnostic {
        Diagnostic::new(Severity::Warning, key)
    }

    pub fn arg(mut self, arg: impl Into<String>) -> Diagnostic {
        self.args.push(arg.into());
        self
    }

    pub fn at(mut self, span: Span) -> Diagnostic {
        self.primary = Some(Label {
            span,
            message: None,
        });
        self
    }

    pub fn label(mut self, span: Span, message: impl Into<String>) -> Diagnostic {
        self.primary = Some(Label {
            span,
            message: Some(message.into()),
        });
        self
    }

    pub fn secondary(mut self, span: Span, message: impl Into<String>) -> Diagnostic {
        self.secondary.push(Label {
            span,
            message: Some(message.into()),
        });
        self
    }

    pub fn note(mut self, note: impl Into<String>) -> Diagnostic {
        self.notes.push(note.into());
        self
    }

    pub fn help(mut self, help: impl Into<String>) -> Diagnostic {
        self.help.push(help.into());
        self
    }

    pub fn in_file(mut self, file: merapi_span::FileId) -> Diagnostic {
        self.file = Some(file);
        self
    }

    pub fn lint(mut self, category: &'static str) -> Diagnostic {
        self.lint = Some(category);
        self
    }
}
