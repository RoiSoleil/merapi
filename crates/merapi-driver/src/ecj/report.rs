use std::sync::Arc;

use merapi_diag::{Diagnostic, Severity};
use merapi_span::FileId;

use super::{Config, ERROR, IGNORE, INFO, WARNING, problem_for_template};

pub struct EcjReport {
    config: Arc<Config>,
    buffered: Vec<Diagnostic>,
    errors: usize,
}

impl EcjReport {
    pub fn new(config: Arc<Config>) -> EcjReport {
        EcjReport {
            config,
            buffered: Vec::new(),
            errors: 0,
        }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn severity(&self, d: &Diagnostic) -> Option<Severity> {
        if matches!(d.severity, Severity::Note) {
            return None;
        }
        let problem = problem_for_template(d.key.ecj);
        match problem.and_then(|p| p.option) {
            Some(option) => match self.config.get(option) {
                ERROR => Some(Severity::Error),
                WARNING => Some(Severity::Warning),
                INFO => Some(Severity::Info),
                IGNORE => None,
                _ => Some(d.severity),
            },
            None if d.severity == Severity::Error => Some(Severity::Error),
            None if problem.is_some() => Some(d.severity),
            None => None,
        }
    }

    pub fn collect(&mut self, d: &Diagnostic) {
        let Some(severity) = self.severity(d) else {
            return;
        };
        let mut d = d.clone();
        d.severity = severity;
        if severity == Severity::Error {
            self.errors += 1;
        }
        self.buffered.push(d);
    }

    pub fn error_count(&self) -> usize {
        self.errors
    }

    pub fn drain(&mut self) -> Vec<Diagnostic> {
        let mut all = std::mem::take(&mut self.buffered);
        let rank = |d: &Diagnostic| match d.primary.as_ref() {
            Some(label) => (
                0,
                Some(label.span.file),
                u32::from(label.span.range.start()),
            ),
            None => (1, None, 0),
        };
        all.sort_by_key(|d| rank(d));
        let mut out: Vec<Diagnostic> = Vec::with_capacity(all.len());
        let mut per_file = 0usize;
        let mut current: Option<FileId> = None;
        let max = self.config.max_problems.unwrap_or(100);
        for d in all {
            let file = d.primary.as_ref().map(|l| l.span.file);
            if file != current {
                current = file;
                per_file = 0;
            }
            if file.is_some() {
                per_file += 1;
                if per_file > max {
                    continue;
                }
            }
            out.push(d);
        }
        out
    }
}
