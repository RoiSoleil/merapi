use std::collections::HashMap;
use std::sync::Arc;

use merapi_diag::{Diagnostic, Severity};
use merapi_span::{FileId, TextRange};
use merapi_syntax::SyntaxKind::{ANNOTATION, MODIFIERS, STRING_LITERAL};

use super::{Config, DISABLED, ENABLED, ERROR, IGNORE, INFO, WARNING, problem_for_template};

pub struct EcjReport {
    config: Arc<Config>,
    buffered: Vec<Diagnostic>,
    errors: usize,
    suppressions: HashMap<FileId, Vec<(TextRange, Vec<String>)>>,
}

fn suppression_ranges(green: &merapi_check::Green) -> Vec<(TextRange, Vec<String>)> {
    let root = merapi_syntax::SyntaxNode::new_root(green.clone());
    let mut out = Vec::new();
    for node in root.descendants().filter(|n| n.kind() == MODIFIERS) {
        let Some(decl) = node.parent() else {
            continue;
        };
        let mut tokens = Vec::new();
        for a in node.children().filter(|a| a.kind() == ANNOTATION) {
            let name = a
                .children()
                .next()
                .map(|n| n.text().to_string())
                .unwrap_or_default();
            if name != "SuppressWarnings" && name != "java.lang.SuppressWarnings" {
                continue;
            }
            tokens.extend(
                a.descendants_with_tokens()
                    .filter_map(|e| e.into_token())
                    .filter(|t| t.kind() == STRING_LITERAL)
                    .map(|t| t.text().trim_matches('"').to_string()),
            );
        }
        if !tokens.is_empty() {
            let first_type = decl.parent().is_some_and(|p| {
                p.kind() == merapi_syntax::SyntaxKind::COMPILATION_UNIT
                    && p.children()
                        .find(|c| merapi_check::is_type_decl(c.kind()))
                        .is_some_and(|c| c == decl)
            });
            let range = if first_type {
                TextRange::new(0.into(), decl.text_range().end())
            } else {
                decl.text_range()
            };
            out.push((range, tokens));
        }
    }
    out
}

impl EcjReport {
    pub fn new(config: Arc<Config>) -> EcjReport {
        EcjReport {
            config,
            buffered: Vec::new(),
            errors: 0,
            suppressions: HashMap::new(),
        }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn severity(&self, d: &Diagnostic) -> Option<Severity> {
        if matches!(d.severity, Severity::Note) {
            return None;
        }
        if d.severity == Severity::Error {
            return Some(Severity::Error);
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
            None if problem.is_some() => Some(d.severity),
            None => None,
        }
    }

    pub fn error_files(&self) -> std::collections::HashSet<FileId> {
        let mut out = std::collections::HashSet::new();
        for d in &self.buffered {
            if self.severity(d) == Some(Severity::Error)
                && let Some(file) = d
                    .primary
                    .as_ref()
                    .map(|l| l.span.file)
                    .or_else(|| d.secondary.first().map(|l| l.span.file))
            {
                out.insert(file);
            }
        }
        out
    }

    fn suppressed(&mut self, d: &Diagnostic, tree: Option<&merapi_check::Green>) -> bool {
        let (Some(label), Some(tree)) = (&d.primary, tree) else {
            return false;
        };
        let Some(token) = problem_for_template(d.key.ecj).and_then(|p| p.option.and(p.token))
        else {
            return false;
        };
        let at = label.span.range.start();
        self.suppressions
            .entry(label.span.file)
            .or_insert_with(|| suppression_ranges(tree))
            .iter()
            .any(|(range, tokens)| {
                range.contains(at) && tokens.iter().any(|t| t == token || t == "all")
            })
    }

    fn suppressible(&self, d: &Diagnostic, severity: Severity) -> bool {
        if self
            .config
            .get("org.eclipse.jdt.core.compiler.problem.suppressWarnings")
            == DISABLED
        {
            return false;
        }
        severity != Severity::Error
            || (d.severity != Severity::Error
                && self
                    .config
                    .get("org.eclipse.jdt.core.compiler.problem.suppressOptionalErrors")
                    == ENABLED)
    }

    pub fn collect(&mut self, d: &Diagnostic, tree: Option<&merapi_check::Green>) {
        let mut d = d.clone();
        merapi_check::ecj_spans::restricted_type_name(&mut d, self.config.compliance_level());
        let d = &d;
        let Some(severity) = self.severity(d) else {
            return;
        };
        if self.suppressible(d, severity) && self.suppressed(d, tree) {
            return;
        }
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
                u8::from(d.lint != Some("rawtypes")),
            ),
            None => (1, None, 0, 1),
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

#[cfg(test)]
mod tests {
    use super::*;
    use merapi_check::messages;

    #[test]
    fn errors_are_never_lowered() {
        let mut config =
            super::super::configure(vec!["-warn:none".into(), "X.java".into()]).unwrap();
        config.settings.insert(
            "org.eclipse.jdt.core.compiler.problem.forbiddenReference".into(),
            IGNORE.into(),
        );
        let report = EcjReport::new(Arc::new(config));
        let error = Diagnostic::error(messages::CANT_RESOLVE_TYPE);
        assert_eq!(report.severity(&error), Some(Severity::Error));
    }
}
