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

#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub pos: String,
    pub nopos: String,
    pub class: String,
}

#[derive(Clone)]
pub struct Emitter {
    collected: Option<Vec<Collected>>,
    listener: bool,
    mode: Mode,
    format: Format,
    layout: Option<Layout>,
    errors: usize,
    warnings: usize,
    infos: usize,
    tasks: (usize, usize),
    notes: usize,
    ecj_unit: Option<Option<FileId>>,
    names: Option<std::sync::Arc<dyn crate::names::Resolve + Send + Sync>>,
    features: crate::names::Features,
}

impl Emitter {
    pub fn new(mode: Mode, format: Format) -> Emitter {
        let raw = format == Format::Raw;
        Emitter {
            collected: None,
            listener: false,
            mode,
            format,
            layout: None,
            errors: 0,
            warnings: 0,
            infos: 0,
            tasks: (0, 0),
            notes: 0,
            ecj_unit: None,
            names: None,
            features: crate::names::Features {
                simple: !raw,
                where_clauses: !raw,
                unique_tvars: !raw,
            },
        }
    }

    pub fn set_simple_names(&mut self, simple: bool) {
        self.features.simple = simple;
    }

    pub fn set_where_clauses(&mut self, where_clauses: bool) {
        self.features.where_clauses = where_clauses;
    }

    pub fn set_unique_tvars(&mut self, unique: bool) {
        self.features.unique_tvars = unique;
    }

    pub fn features(&self) -> crate::names::Features {
        self.features
    }

    pub fn resolve_names(
        &mut self,
        names: Option<std::sync::Arc<dyn crate::names::Resolve + Send + Sync>>,
    ) {
        self.names = names;
    }

    pub fn finish_headers(&self) {
        if let Some(names) = &self.names {
            names.finish_headers();
        }
    }

    fn ordered_args<'a>(&self, diagnostic: &'a Diagnostic) -> Vec<&'a str> {
        let placeholders = |template: &str| {
            let mut found: Vec<usize> = Vec::new();
            let mut rest = template;
            while let Some(open) = rest.find('{') {
                rest = &rest[open + 1..];
                let end = rest.find(['}', ':']).unwrap_or(rest.len());
                if let Ok(i) = rest[..end].parse::<usize>()
                    && !found.contains(&i)
                {
                    found.push(i);
                }
            }
            found
        };
        let shown = placeholders(diagnostic.key.template(self.mode));
        let mut order: Vec<usize> = placeholders(diagnostic.key.raw)
            .into_iter()
            .filter(|i| shown.contains(i))
            .collect();
        for i in shown {
            if !order.contains(&i) {
                order.push(i);
            }
        }
        order
            .iter()
            .filter_map(|&i| diagnostic.args.get(i).map(String::as_str))
            .collect()
    }

    fn render_names(&self, message: String, diagnostic: &Diagnostic, tail: &str) -> String {
        let Some(names) = self.names.as_deref() else {
            return message + tail;
        };
        let captured = tail.contains("CAP#");
        if !captured && !crate::names::is_marked(&message) && !crate::names::is_marked(tail) {
            return message + tail;
        }
        let args = self.ordered_args(diagnostic);
        let ordered = captured
            .then(|| crate::names::order_captures(&message, &args, tail))
            .flatten();
        let (message, tail) = match &ordered {
            Some((message, tail)) => (message.clone(), &tail[..]),
            None => (message, tail),
        };
        match crate::names::render_features(&message, &args, tail, Some(names), self.features) {
            Some(rendered) => rendered,
            None => message + tail,
        }
    }

    pub fn set_layout(&mut self, layout: Layout) {
        self.layout = Some(layout);
    }

    fn render_raw_names(&self, message: String, diagnostic: &Diagnostic, tail: &str) -> String {
        let Some(names) = self.names.as_deref() else {
            return message;
        };
        if !crate::names::is_marked(&message)
            && !crate::names::is_marked(tail)
            && !diagnostic.args.iter().any(|a| crate::names::is_marked(a))
        {
            return message;
        }
        let args = self.ordered_args(diagnostic);
        match crate::names::render_raw_features(&message, &args, tail, Some(names), self.features) {
            Some(rendered) => rendered,
            None => message,
        }
    }

    pub fn collect(&mut self, listener: bool) {
        self.collected = Some(Vec::new());
        self.listener = listener;
    }

    pub fn raw(&self) -> bool {
        self.format == Format::Raw && !self.listener
    }

    pub fn emit_plain(&mut self, diagnostic: &Diagnostic, sources: &SourceMap) -> String {
        if self.format == Format::Raw {
            self.format = Format::Javac;
            let out = self.emit(diagnostic, sources);
            self.format = Format::Raw;
            out
        } else {
            self.emit(diagnostic, sources)
        }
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

    pub fn count_silent_error(&mut self) {
        self.errors += 1;
    }

    pub fn error_count(&self) -> usize {
        self.errors
    }

    pub fn count_task(&mut self, severity: Severity) {
        match severity {
            Severity::Error => {}
            Severity::Warning => self.tasks.0 += 1,
            _ => self.tasks.1 += 1,
        }
    }

    pub fn problem_warning_count(&self) -> usize {
        self.warnings - self.tasks.0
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
                let message = crate::catalog::format_raw(diagnostic.key.raw, &diagnostic.args);
                self.render_raw_names(message, diagnostic, &diagnostic.where_clause)
            } else {
                let message = crate::catalog::format_message(
                    diagnostic.key.template(self.mode),
                    &diagnostic.args,
                );
                self.render_names(message, diagnostic, &diagnostic.where_clause)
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
        let message =
            crate::catalog::format_message(diagnostic.key.template(self.mode), &diagnostic.args);
        if let Some(list) = &mut self.collected {
            match self.names.as_deref() {
                Some(names) => {
                    let plain = crate::names::qualified(&message, Some(names));
                    list.push(collected(diagnostic, &plain, sources));
                }
                None => list.push(collected(diagnostic, &message, sources)),
            }
            if self.listener {
                return String::new();
            }
        }
        let tail = if self.mode != Mode::Ecj {
            &diagnostic.where_clause[..]
        } else {
            ""
        };
        let message = self.render_names(message, diagnostic, tail);
        match self.format {
            Format::Human { color } => render::human::render(diagnostic, &message, sources, color),
            Format::Javac if self.layout.is_some() => render::javac::render_layout(
                diagnostic,
                &message,
                sources,
                self.layout.as_ref().unwrap(),
            ),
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

    pub fn emit_extra(&mut self, problem: &Diagnostic, sources: &SourceMap, first: bool) -> String {
        self.ecj_unit = problem.primary.as_ref().map(|label| Some(label.span.file));
        if first {
            self.ecj_unit = None;
        }
        let text = self.emit(problem, sources);
        if self.format != Format::Ecj || problem.primary.is_some() || self.listener {
            return text;
        }
        let index = self.errors + self.warnings + self.infos + self.notes;
        render::ecj::unplaced(problem.severity, text.trim_end_matches('\n'), index)
    }

    pub fn message(&self, diagnostic: &Diagnostic) -> String {
        let template = diagnostic.key.template(self.mode);
        let message = crate::catalog::format_message(template, &diagnostic.args);
        self.render_names(message, diagnostic, "")
    }

    pub fn summary(&self) -> String {
        if self.listener {
            return String::new();
        }
        match self.format {
            Format::Human { color } => render::human::summary(self.errors, self.warnings, color),
            Format::Javac | Format::Raw => render::javac::summary(self.errors, self.warnings),
            Format::Ecj => {
                let (warned, noted) = self.tasks;
                render::ecj::summary(
                    self.errors,
                    self.warnings - warned,
                    self.infos + self.notes - noted,
                    warned + noted,
                )
            }
        }
    }
}
