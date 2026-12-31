use rustc_hash::{FxHashMap, FxHashSet};
use std::path::PathBuf;
use std::sync::Arc;

use merapi_diag::{Diagnostic, Severity};
use merapi_span::{FileId, Span, TextRange, TextSize};
use merapi_syntax::SyntaxKind::{
    ANNOTATION, BLOCK, CLASS_BODY, COMPACT_CONSTRUCTOR_DECL, COMPILATION_UNIT, CONSTRUCTOR_DECL,
    EMPTY_DECL, ENUM_BODY, FIELD_DECL, INITIALIZER, LAMBDA_EXPR, METHOD_DECL, MODIFIERS, NEW_EXPR,
    STATIC_KW, STRING_LITERAL,
};

use super::{Config, DISABLED, ENABLED, ERROR, IGNORE, INFO, WARNING, problem_for_template};

type SuppressionTokens = Vec<(String, TextRange)>;
type Suppressions = FxHashMap<FileId, Vec<(TextRange, SuppressionTokens)>>;

fn severity_option(problem: &str) -> Option<&'static str> {
    match problem {
        "RecordAccessorMissingOverrideAnnotation" => {
            Some("org.eclipse.jdt.core.compiler.problem.missingOverrideAnnotation")
        }
        _ => None,
    }
}

pub struct EcjReport {
    config: Arc<Config>,
    buffered: Vec<Diagnostic>,
    buffered_mandatory: Vec<bool>,
    quiet_raw_members: Vec<Diagnostic>,
    errors: usize,
    suppressions: Suppressions,
    used_suppressions: FxHashSet<(FileId, TextRange)>,
    module_info_files: FxHashSet<FileId>,
    originals: FxHashMap<FileId, FileId>,
    empty_decl_starts: FxHashSet<(FileId, TextSize)>,
    ignored_files: FxHashMap<FileId, bool>,
    restricted_seen: FxHashSet<(FileId, merapi_span::TextSize, &'static str, Vec<String>)>,
}

fn suppression_ranges(green: &merapi_check::Green) -> Vec<(TextRange, SuppressionTokens)> {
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
                    .map(|t| (t.text().trim_matches('"').to_string(), t.text_range())),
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

fn drop_low_priorities<'t>(
    all: &mut Vec<Diagnostic>,
    max: usize,
    tree: impl Fn(FileId) -> Option<&'t merapi_check::Green>,
) {
    if all.len() <= max {
        return;
    }
    let file = |d: &Diagnostic| d.primary.as_ref().map(|l| l.span.file);
    let mut counts: FxHashMap<FileId, usize> = FxHashMap::default();
    for f in all.iter().filter_map(file) {
        *counts.entry(f).or_default() += 1;
    }
    let mut dropped = vec![false; all.len()];
    for (f, _) in counts.into_iter().filter(|(_, count)| *count > max) {
        let Some(green) = tree(f) else {
            continue;
        };
        let root = merapi_syntax::SyntaxNode::new_root(green.clone());
        let text = root.text().to_string();
        let breaks = text.bytes().enumerate().filter(|&(_, b)| b == b'\n');
        let breaks: Vec<usize> = breaks.map(|(i, _)| i).collect();
        let contexts = problem_contexts(&root);
        let mut failed: FxHashSet<TextRange> = FxHashSet::default();
        let mut order: Vec<(i64, usize)> = Vec::new();
        for (i, d) in all.iter().enumerate().filter(|(_, d)| file(d) == Some(f)) {
            let start = d
                .primary
                .as_ref()
                .map_or(0.into(), |l| l.span.range.start());
            let line = breaks.partition_point(|&b| b < usize::from(start)) as i64 + 1;
            let mut priority = (10000 - line).max(0);
            let last = contexts.partition_point(|(c, _)| c.text_range().start() <= start);
            let mut around = last.checked_sub(1);
            while let Some(i) = around
                && !contexts[i].0.text_range().contains(start)
            {
                around = contexts[i].1;
            }
            let context = around.map_or(&root, |i| &contexts[i].0);
            match context.kind() {
                LAMBDA_EXPR | CLASS_BODY | COMPILATION_UNIT => priority += 40000,
                _ if is_static(context) => priority += 10000,
                _ => {}
            }
            if d.severity == Severity::Error {
                priority += 100_000;
                if failed.insert(context.text_range()) {
                    priority += 20000;
                }
            }
            order.push((-priority, i));
        }
        order.sort();
        for (_, i) in &order[max..] {
            dropped[*i] = true;
        }
    }
    let mut dropped = dropped.into_iter();
    all.retain(|_| !dropped.next().unwrap_or(false));
}

enum ErrorScope {
    Method(TextRange),
    Type(TextRange),
}

fn error_scope(root: &merapi_syntax::SyntaxNode, range: TextRange) -> Option<ErrorScope> {
    let token = root.token_at_offset(range.start()).right_biased()?;
    let mut lambda = false;
    let mut blocked = false;
    for n in token.parent_ancestors() {
        if merapi_check::is_type_decl(n.kind()) {
            return Some(ErrorScope::Type(n.text_range()));
        }
        match n.kind() {
            LAMBDA_EXPR => lambda = true,
            METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL => {
                if !lambda && !blocked {
                    return Some(ErrorScope::Method(n.text_range()));
                }
                blocked = true;
            }
            FIELD_DECL | INITIALIZER => blocked = true,
            CLASS_BODY | ENUM_BODY => return Some(ErrorScope::Type(n.text_range())),
            _ => {}
        }
    }
    None
}

fn warning_method(root: &merapi_syntax::SyntaxNode, range: TextRange) -> Option<TextRange> {
    let token = root.token_at_offset(range.start()).right_biased()?;
    token.parent_ancestors().find_map(|n| {
        matches!(
            n.kind(),
            METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL
        )
        .then(|| n.text_range())
    })
}

fn problem_contexts(
    root: &merapi_syntax::SyntaxNode,
) -> Vec<(merapi_syntax::SyntaxNode, Option<usize>)> {
    let mut contexts: Vec<(merapi_syntax::SyntaxNode, Option<usize>)> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let nodes = root.descendants().filter(|n| {
        matches!(
            n.kind(),
            METHOD_DECL
                | CONSTRUCTOR_DECL
                | COMPACT_CONSTRUCTOR_DECL
                | LAMBDA_EXPR
                | CLASS_BODY
                | COMPILATION_UNIT
        )
    });
    for node in nodes {
        let range = node.text_range();
        let around = |&i: &usize| contexts[i].0.text_range().contains_range(range);
        open.truncate(open.iter().rposition(around).map_or(0, |i| i + 1));
        let parent = open.last().copied();
        open.push(contexts.len());
        contexts.push((node, parent));
    }
    contexts
}

fn is_static(method: &merapi_syntax::SyntaxNode) -> bool {
    let modifiers = method.children().filter(|n| n.kind() == MODIFIERS);
    let mut tokens = modifiers.flat_map(|m| m.children_with_tokens());
    tokens.any(|t| t.kind() == STATIC_KW)
}

fn raw_member(d: &Diagnostic) -> Option<usize> {
    let length = match d.key {
        key if key == merapi_check::ecj_messages::UNSAFE_RAW_CONSTRUCTOR => 3,
        key if key == merapi_check::ecj_messages::UNSAFE_RAW_METHOD => 4,
        _ => return None,
    };
    (d.args.len() > length).then_some(length)
}

fn resolution_order(root: &merapi_syntax::SyntaxNode, range: TextRange) -> Vec<(u8, TextSize)> {
    use merapi_syntax::SyntaxKind::{
        CLASS_BODY, COMPACT_CONSTRUCTOR_DECL, CONSTRUCTOR_DECL, ENUM_CONSTANT, FIELD_DECL,
        INITIALIZER, METHOD_DECL, NEW_EXPR,
    };
    let token = root.token_at_offset(range.start()).right_biased();
    let members = token.into_iter().flat_map(|t| t.parent_ancestors());
    let mut order: Vec<(u8, TextSize)> = members
        .filter_map(|n| {
            let step = match n.kind() {
                FIELD_DECL | INITIALIZER | ENUM_CONSTANT => 1,
                METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL => 2,
                CLASS_BODY if n.parent().is_some_and(|p| p.kind() == NEW_EXPR) => 0,
                kind if merapi_check::is_type_decl(kind) => 0,
                _ => return None,
            };
            Some((step, n.text_range().start()))
        })
        .collect();
    order.reverse();
    order.push((0, range.end()));
    order
}

fn settle_raw_types<K: Ord>(
    all: &mut Vec<Diagnostic>,
    quiet: Vec<Diagnostic>,
    rank: impl Fn(&Diagnostic) -> K,
) {
    let open = |d: &Diagnostic| raw_member(d).is_some_and(|length| d.args.len() > length + 1);
    if !all.iter().any(open) {
        for d in all.iter_mut() {
            if let Some(length) = raw_member(d) {
                d.args.truncate(length);
            }
        }
        return;
    }
    let reported = all.len();
    all.extend(quiet);
    let mut members: Vec<usize> = (0..all.len())
        .filter(|&i| raw_member(&all[i]).is_some())
        .collect();
    members.sort_by_cached_key(|&i| rank(&all[i]));
    let mut settled: FxHashSet<String> = FxHashSet::default();
    let mut dropped: FxHashSet<(Option<FileId>, u32)> = FxHashSet::default();
    for i in members {
        let d = &mut all[i];
        let Some(length) = raw_member(d) else {
            continue;
        };
        let added = d.args.split_off(length);
        let first = settled.insert(added[0].clone());
        let file = d.primary.as_ref().map(|l| l.span.file);
        match added.get(1) {
            Some(_) if first => {
                let starts = added[2..].iter().filter_map(|start| start.parse().ok());
                dropped.extend(starts.map(|start| (file, start)));
            }
            Some(params) => d.args[1] = params.clone(),
            None => {}
        }
    }
    all.truncate(reported);
    if !dropped.is_empty() {
        all.retain(|d| {
            let at = d.primary.as_ref().map(|l| l.span);
            let start = at.map_or(0, |at| u32::from(at.range.start()));
            d.key != merapi_check::messages::UNCHECKED_ASSIGN
                || !dropped.contains(&(at.map(|at| at.file), start))
        });
    }
}

fn drop_unimplemented(all: &mut Vec<Diagnostic>) {
    let internal = |d: &Diagnostic| d.key == merapi_diag::messages::NOT_IMPLEMENTED;
    let file = |d: &Diagnostic| d.primary.as_ref().map(|label| label.span.file);
    if !all.iter().any(internal) {
        return;
    }
    let explained: Vec<_> = all
        .iter()
        .filter(|d| d.severity == merapi_diag::Severity::Error && !internal(d))
        .map(file)
        .collect();
    all.retain(|d| !internal(d) || !explained.contains(&file(d)));
}

impl EcjReport {
    pub fn new(config: Arc<Config>) -> EcjReport {
        EcjReport {
            config,
            buffered: Vec::new(),
            buffered_mandatory: Vec::new(),
            quiet_raw_members: Vec::new(),
            errors: 0,
            suppressions: FxHashMap::default(),
            used_suppressions: FxHashSet::default(),
            module_info_files: FxHashSet::default(),
            originals: FxHashMap::default(),
            empty_decl_starts: FxHashSet::default(),
            ignored_files: FxHashMap::default(),
            restricted_seen: FxHashSet::default(),
        }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn set_originals(&mut self, originals: FxHashMap<FileId, FileId>) {
        self.originals = originals;
    }

    pub fn set_module_info_files(&mut self, files: FxHashSet<FileId>) {
        self.module_info_files = files;
    }

    pub fn ignores_message(&self, d: &Diagnostic) -> bool {
        let key = match d.severity {
            Severity::Error => return false,
            Severity::Warning => WARNING,
            _ => INFO,
        };
        self.config.get(key) == IGNORE
    }

    pub fn severity(&self, d: &Diagnostic) -> Option<Severity> {
        if matches!(d.severity, Severity::Note) {
            return None;
        }
        if d.severity == Severity::Error {
            return Some(Severity::Error);
        }
        if d.key == merapi_check::ecj_messages::PREVIEW_API_DISABLED {
            return Some(match d.severity {
                Severity::Info => Severity::Warning,
                _ => Severity::Error,
            });
        }
        let problem = problem_for_template(d.key.ecj);
        match problem.and_then(|p| p.option.or_else(|| severity_option(p.name))) {
            Some(option) => match self.config.get(option) {
                ERROR => Some(Severity::Error),
                WARNING
                    if d.severity == Severity::Info
                        && d.key
                            == merapi_check::ecj_messages::NONNULL_TYPE_VARIABLE_FROM_LEGACY =>
                {
                    Some(Severity::Info)
                }
                WARNING => Some(Severity::Warning),
                INFO => Some(Severity::Info),
                IGNORE => None,
                _ => Some(d.severity),
            },
            None if problem.is_some() => Some(d.severity),
            None => None,
        }
    }

    pub fn error_files(&self) -> FxHashSet<FileId> {
        let mut out = FxHashSet::default();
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

    pub fn mentions_type(
        &self,
        qualified: &str,
        simple: &str,
        in_context: impl Fn(FileId) -> bool,
    ) -> bool {
        const UNRESOLVED: [&str; 6] = [
            "{0} cannot be resolved to a type",
            "The import {0} cannot be resolved",
            "{0} cannot be resolved",
            "{0} cannot be resolved to a variable",
            "The type {0} cannot be resolved. It is indirectly referenced from required .class files",
            "The type {0} cannot be resolved. It is indirectly referenced from required type {1}",
        ];
        self.buffered.iter().any(|d| {
            self.severity(d) == Some(Severity::Error)
                && UNRESOLVED.contains(&d.key.ecj)
                && d.args.first().is_some_and(|a| {
                    a == qualified
                        || (a == simple
                            && d.primary.as_ref().is_some_and(|l| in_context(l.span.file)))
                })
        })
    }

    pub fn retract(&mut self, d: &Diagnostic) {
        while let Some(i) = self
            .buffered
            .iter()
            .position(|b| b.primary.is_none() && b.key == d.key && b.args == d.args)
        {
            let removed = self.buffered.remove(i);
            if i < self.buffered_mandatory.len() {
                self.buffered_mandatory.remove(i);
            }
            if removed.severity == Severity::Error {
                self.errors = self.errors.saturating_sub(1);
            }
        }
    }

    pub fn buffered_errors(&self) -> Vec<(Diagnostic, bool)> {
        if self.buffered_mandatory.len() != self.buffered.len() {
            return Vec::new();
        }
        self.buffered
            .iter()
            .zip(&self.buffered_mandatory)
            .filter(|(d, _)| d.severity == Severity::Error)
            .map(|(d, m)| (d.clone(), *m))
            .collect()
    }

    fn suppressors(
        &mut self,
        d: &Diagnostic,
        tree: Option<&merapi_check::Green>,
    ) -> Vec<(FileId, TextRange)> {
        let (Some(label), Some(tree)) = (&d.primary, tree) else {
            return Vec::new();
        };
        let problem = problem_for_template(d.key.ecj);
        if problem.is_some_and(|p| p.option.is_none() && p.token.is_none()) {
            return Vec::new();
        }
        let token = problem.and_then(|p| p.token).or(d.lint);
        let at = label.span.range.start();
        let file = label.span.file;
        self.suppressions
            .entry(file)
            .or_insert_with(|| suppression_ranges(tree))
            .iter()
            .filter(|(range, _)| range.contains(at))
            .map(|(_, tokens)| {
                tokens
                    .iter()
                    .filter(|(t, _)| t == "all" || token.is_some_and(|token| t == token))
                    .map(|(_, range)| (file, *range))
                    .collect::<Vec<_>>()
            })
            .find(|found| !found.is_empty())
            .unwrap_or_default()
    }

    fn suppressed(&mut self, d: &Diagnostic, tree: Option<&merapi_check::Green>) -> bool {
        let suppressors = self.suppressors(d, tree);
        let found = !suppressors.is_empty();
        self.used_suppressions.extend(suppressors);
        found
    }

    pub fn reports_error(
        &mut self,
        d: &Diagnostic,
        tree: Option<&merapi_check::Green>,
        path: impl Fn(FileId) -> PathBuf,
    ) -> bool {
        if self.ignored(d, path) {
            return false;
        }
        self.severity(d) == Some(Severity::Error)
            && !(self.suppressible(d, Severity::Error) && !self.suppressors(d, tree).is_empty())
    }

    pub fn load_suppressions(&mut self, file: FileId, tree: &merapi_check::Green) {
        self.suppressions
            .entry(file)
            .or_insert_with(|| suppression_ranges(tree));
        if self.buffered.iter().any(|d| {
            d.key == merapi_check::messages::SUPERFLUOUS_SEMICOLON
                && d.primary.as_ref().is_some_and(|l| l.span.file == file)
        }) {
            let root = merapi_syntax::SyntaxNode::new_root(tree.clone());
            for node in root.descendants().filter(|n| n.kind() == EMPTY_DECL) {
                if node
                    .ancestors()
                    .any(|a| matches!(a.kind(), BLOCK | NEW_EXPR))
                {
                    continue;
                }
                self.empty_decl_starts
                    .insert((file, node.text_range().start()));
            }
        }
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
            || (self
                .config
                .get("org.eclipse.jdt.core.compiler.problem.suppressOptionalErrors")
                == ENABLED
                && (d.severity != Severity::Error
                    || problem_for_template(d.key.ecj)
                        .is_some_and(|p| p.option.is_some() || p.token.is_some())))
    }

    fn ignored(&mut self, d: &Diagnostic, path: impl Fn(FileId) -> PathBuf) -> bool {
        d.primary.as_ref().is_some_and(|label| {
            problem_for_template(d.key.ecj).is_some_and(|p| p.option.is_some())
                && self.ignored_file(label.span.file, path)
        })
    }

    fn ignored_file(&mut self, file: FileId, path: impl Fn(FileId) -> PathBuf) -> bool {
        if self.config.ignore_optional_folders.is_empty() {
            return false;
        }
        let config = &self.config;
        let ignored = self.ignored_files.entry(file);
        *ignored.or_insert_with(|| config.ignores_optional_problems(&path(file)))
    }

    pub fn collect(
        &mut self,
        d: &Diagnostic,
        tree: Option<&merapi_check::Green>,
        path: impl Fn(FileId) -> PathBuf,
    ) {
        if self.ignored(d, path) {
            return;
        }
        let mut d = d.clone();
        merapi_check::ecj_spans::restricted_type_name(&mut d, self.config.compliance_level(), tree);
        merapi_check::ecj_spans::module_reference(&mut d, tree);
        merapi_check::ecj_spans::repeated_modifier(&mut d, tree);
        merapi_check::ecj_spans::literal_out_of_range(&mut d, tree);
        merapi_check::ecj_spans::declaration_places(&mut d, tree);
        if d.key == merapi_syntax::messages::RESTRICTED_TYPE_NOT_ALLOWED
            && let Some(label) = &d.primary
        {
            if let Some(version) = d.args.get_mut(1).filter(|v| *v == "8") {
                *version = "1.8".to_string();
            }
            let id = (
                label.span.file,
                label.span.range.start(),
                d.key.code,
                d.args.clone(),
            );
            if !self.restricted_seen.insert(id) {
                return;
            }
        }
        let d = &d;
        let Some(severity) = self.severity(d) else {
            return;
        };
        if raw_member(d).is_some() && d.args[0].is_empty() {
            self.quiet_raw_members.push(d.clone());
            return;
        }
        if self.suppressible(d, severity) && self.suppressed(d, tree) {
            if raw_member(d).is_some() {
                self.quiet_raw_members.push(d.clone());
            }
            return;
        }
        let mandatory = d.severity == Severity::Error;
        let mut d = d.clone();
        d.severity = severity;
        if severity == Severity::Error {
            self.errors += 1;
        }
        self.buffered.push(d);
        self.buffered_mandatory.push(mandatory);
    }

    pub fn error_count(&self) -> usize {
        self.errors
    }

    fn report_unused_suppressions(&mut self) {
        const KEY: &str = "org.eclipse.jdt.core.compiler.problem.unusedWarningToken";
        if self
            .config
            .get("org.eclipse.jdt.core.compiler.problem.suppressWarnings")
            == DISABLED
        {
            return;
        }
        let severity = match self.config.get(KEY) {
            ERROR => Severity::Error,
            INFO => Severity::Info,
            IGNORE => return,
            _ => Severity::Warning,
        };
        let suppressions = std::mem::take(&mut self.suppressions);
        for (file, ranges) in &suppressions {
            let has_mandatory_error = self.buffered.iter().any(|d| {
                d.primary.as_ref().is_some_and(|l| l.span.file == *file)
                    && self.severity(d) == Some(Severity::Error)
                    && problem_for_template(d.key.ecj)
                        .and_then(|p| p.option)
                        .is_none()
            });
            if has_mandatory_error {
                continue;
            }
            for (i, (_, tokens)) in ranges.iter().enumerate() {
                if severity != Severity::Error && tokens.iter().any(|(t, _)| t == "all") {
                    continue;
                }
                let covered_all = |tok: &TextRange| {
                    severity != Severity::Error
                        && ranges[..i].iter().any(|(r2, t2)| {
                            t2.iter().any(|(t, _)| t == "all")
                                && r2.start() <= tok.start()
                                && tok.end() <= r2.end()
                        })
                };
                for (token, tok_range) in tokens {
                    if token == "all"
                        || self.used_suppressions.contains(&(*file, *tok_range))
                        || covered_all(tok_range)
                    {
                        continue;
                    }
                    let ignored = super::tables::PROBLEMS
                        .iter()
                        .filter(|p| p.token == Some(token.as_str()))
                        .filter_map(|p| p.option)
                        .find(|o| self.config.get(o) == IGNORE);
                    if ignored.is_some() {
                        let sev = match self
                            .config
                            .get("org.eclipse.jdt.core.compiler.problem.suppressWarningsNotFullyAnalysed")
                        {
                            ERROR => Severity::Error,
                            WARNING => Severity::Warning,
                            IGNORE => continue,
                            _ => Severity::Info,
                        };
                        let mut d =
                            Diagnostic::warning(merapi_check::ecj_messages::PROBLEM_NOT_ANALYSED)
                                .at(Span::new(*file, *tok_range));
                        d.severity = sev;
                        d.args = vec![token.clone()];
                        self.buffered.push(d);
                        self.buffered_mandatory.push(false);
                        continue;
                    }
                    if !super::tables::PROBLEMS
                        .iter()
                        .any(|p| p.token == Some(token.as_str()))
                    {
                        continue;
                    }
                    let mut d =
                        Diagnostic::warning(merapi_check::ecj_messages::UNUSED_WARNING_TOKEN)
                            .at(Span::new(*file, *tok_range));
                    d.severity = severity;
                    d.args = vec![token.clone()];
                    self.buffered.push(d);
                    self.buffered_mandatory.push(false);
                }
            }
        }
    }

    fn tasks<'t>(
        &self,
        trees: impl Iterator<Item = (FileId, &'t merapi_check::Green)>,
    ) -> Vec<Diagnostic> {
        let option = "org.eclipse.jdt.core.compiler.problem.tasks";
        if !self.config.enabled(option) {
            return Vec::new();
        }
        let sensitive = "org.eclipse.jdt.core.compiler.taskCaseSensitive";
        let Some(tags) = merapi_check::ecj_analyses::TaskTags::new(
            self.config.get("org.eclipse.jdt.core.compiler.taskTags"),
            self.config.get(sensitive) != DISABLED,
        ) else {
            return Vec::new();
        };
        let severity = match self.config.get(option) {
            ERROR => Severity::Error,
            INFO => Severity::Info,
            _ => Severity::Warning,
        };
        let mut found: Vec<Diagnostic> = trees.flat_map(|(f, t)| tags.find(f, t)).collect();
        for task in &mut found {
            task.severity = severity;
        }
        found
    }

    pub fn drain(
        &mut self,
        trees: &FxHashMap<FileId, merapi_check::Green>,
        path: impl Fn(FileId) -> PathBuf,
    ) -> Vec<Diagnostic> {
        let tree = |file| trees.get(&file);
        let suppressed: Vec<FileId> = self.suppressions.keys().copied().collect();
        for file in suppressed {
            if self.ignored_file(file, &path) {
                self.suppressions.remove(&file);
            }
        }
        self.report_unused_suppressions();
        let mut all = std::mem::take(&mut self.buffered);
        let _ = std::mem::take(&mut self.buffered_mandatory);
        drop_unimplemented(&mut all);
        let mut roots: FxHashMap<FileId, merapi_syntax::SyntaxNode> = FxHashMap::default();
        let mut method_errors: FxHashSet<(FileId, TextRange)> = FxHashSet::default();
        let mut type_errors: Vec<(FileId, TextRange)> = Vec::new();
        for d in all.iter().filter(|d| d.severity == Severity::Error) {
            let Some(label) = d.primary.as_ref() else {
                continue;
            };
            let file = label.span.file;
            let Some(tree) = trees.get(&file) else {
                continue;
            };
            let root = roots
                .entry(file)
                .or_insert_with(|| merapi_syntax::SyntaxNode::new_root(tree.clone()));
            match error_scope(root, label.span.range) {
                Some(ErrorScope::Method(context)) => {
                    method_errors.insert((file, context));
                }
                Some(ErrorScope::Type(range)) => type_errors.push((file, range)),
                None => {}
            }
        }
        all.retain(|d| {
            if d.key != merapi_check::ecj_messages::DUPLICATE_RESOURCE {
                return true;
            }
            let Some(label) = d.primary.as_ref() else {
                return true;
            };
            let file = label.span.file;
            let Some(root) = roots.get(&file) else {
                return true;
            };
            if type_errors
                .iter()
                .any(|(f, range)| *f == file && range.contains_range(label.span.range))
            {
                return false;
            }
            warning_method(root, label.span.range)
                .is_none_or(|context| !method_errors.contains(&(file, context)))
        });
        let modules_first = self.config.compliance_level() >= 9;
        let originals = std::mem::take(&mut self.originals);
        let original = |file: FileId| *originals.get(&file).unwrap_or(&file);
        let rank = |d: &Diagnostic| {
            match d.primary.as_ref() {
            Some(label) => (
                0,
                u8::from(modules_first && !self.module_info_files.contains(&label.span.file)),
                Some(original(label.span.file)),
                u32::from(label.span.range.start()),
                u8::from(
                    d.key != merapi_check::messages::SUPERFLUOUS_SEMICOLON
                        || !self
                            .empty_decl_starts
                            .contains(&(label.span.file, label.span.range.start())),
                ),
                if d.key == merapi_check::messages::TYPE_ANNOTATION_INADMISSIBLE {
                    0u8
                } else if d.key
                    == merapi_check::messages::ILLEGAL_TYPE_ANNOTATIONS_IN_STATIC_MEMBER_ACCESS
                {
                    1u8
                } else if d.key == merapi_syntax::messages::RESTRICTED_TYPE_NOT_ALLOWED
                    || d.key == merapi_syntax::messages::RESTRICTED_TYPE_NOT_ALLOWED_HERE
                {
                    2u8
                } else if d.key == merapi_check::messages::FIELD_MIGHT_NOT_HAVE_BEEN_INITIALIZED
                    || d.key
                        == merapi_check::messages::FIELD_MIGHT_NOT_HAVE_BEEN_INITIALIZED_HINT_MISSING_DEFAULT
                    || d.key == merapi_check::messages::VAR_NOT_INITIALIZED_IN_DEFAULT_CTOR
                    || d.key == merapi_check::ecj_messages::UNINITIALIZED_NON_NULL_FIELD
                    || d.key
                        == merapi_check::ecj_messages::UNINITIALIZED_NON_NULL_FIELD_HINT_MISSING_DEFAULT
                    || d.key == merapi_check::ecj_messages::UNINITIALIZED_FREE_TYPE_VARIABLE_FIELD
                    || d.key
                        == merapi_check::ecj_messages::UNINITIALIZED_FREE_TYPE_VARIABLE_FIELD_HINT_MISSING_DEFAULT
                {
                    4u8
                } else if d.key == merapi_check::ecj_messages::CONTRADICTORY_NULL_ANNOTATIONS {
                    2u8
                } else {
                    3u8
                },
                u8::from(d.key == merapi_check::messages::IMPLICIT_CLASS_NO_MAIN),
                if [
                    merapi_check::ecj_messages::DEPRECATED_TYPE,
                    merapi_check::ecj_messages::DEPRECATED_TYPE_SINCE,
                    merapi_check::ecj_messages::REMOVED_TYPE,
                    merapi_check::ecj_messages::REMOVED_TYPE_SINCE,
                    merapi_check::ecj_messages::PREVIEW_API_USED,
                    merapi_check::ecj_messages::PREVIEW_API_DISABLED,
                    merapi_check::ecj_messages::FORBIDDEN_REFERENCE,
                    merapi_check::ecj_messages::DISCOURAGED_REFERENCE,
                ]
                .contains(&d.key)
                    || d.key == merapi_check::messages::INDIRECTLY_REFERENCED_MISSING_TYPE
                    || d.key == merapi_check::messages::ECJ_INDIRECT_CLASS_FILES
                    || d.key == merapi_check::messages::ECJ_TYPE_NOT_VISIBLE
                {
                    0
                } else if d.lint == Some("rawtypes")
                    || [
                        merapi_check::ecj_messages::TYPE_MISSING_DEPRECATED,
                        merapi_check::ecj_messages::FIELD_MISSING_DEPRECATED,
                        merapi_check::ecj_messages::METHOD_MISSING_DEPRECATED,
                        merapi_check::ecj_messages::INCOMPATIBLE_EXCEPTION_IN_THROWS_CLAUSE,
                        merapi_check::ecj_messages::INCOMPATIBLE_EXCEPTION_NON_INHERITED,
                        merapi_check::ecj_messages::FINAL_METHOD_CANNOT_BE_OVERRIDDEN,
                        merapi_check::ecj_messages::METHOD_REDUCES_VISIBILITY,
                        merapi_check::ecj_messages::MISSING_SYNCHRONIZED_ON_INHERITED,
                        merapi_check::ecj_messages::OVERRIDES_DEPRECATED,
                        merapi_check::ecj_messages::OVERRIDES_DEPRECATED_SINCE,
                        merapi_check::ecj_messages::OVERRIDES_REMOVED,
                        merapi_check::ecj_messages::OVERRIDES_REMOVED_SINCE,
                    ]
                    .contains(&d.key)
                {
                    1
                } else if d.key == merapi_check::ecj_messages::MISSING_DEFAULT_CASE
                    || d.key == merapi_check::ecj_messages::MEMBER_OF_DEPRECATED_TYPE
                {
                    3
                } else if d.key == merapi_check::ecj_messages::METHOD_CAN_BE_STATIC
                    || d.key == merapi_check::ecj_messages::METHOD_CAN_POTENTIALLY_BE_STATIC
                {
                    6
                } else if d.key == merapi_check::ecj_messages::JAVADOC_MISSING {
                    4
                } else if [
                    merapi_check::ecj_messages::UNUSED_PRIVATE_FIELD,
                    merapi_check::ecj_messages::UNUSED_PRIVATE_METHOD,
                    merapi_check::ecj_messages::UNUSED_PRIVATE_CONSTRUCTOR,
                    merapi_check::ecj_messages::UNUSED_PRIVATE_TYPE,
                ]
                .contains(&d.key)
                {
                    5
                } else if d.key == merapi_check::ecj_messages::UNSAFE_NULLNESS_CAST {
                    1
                } else {
                    2
                },
            ),
            None => (1, 1, None, 0, 1, 2, 1, 1),
        }
        };
        let per_unit = "org.eclipse.jdt.core.compiler.maxProblemPerUnit";
        let max = self.config.get(per_unit).trim().parse().unwrap_or(100);
        let file = |d: &Diagnostic| d.primary.as_ref().map(|l| l.span.file);
        let modules = [
            merapi_check::messages::REQUIRED_MODULE_NOT_FOUND,
            merapi_check::messages::DUPLICATE_REQUIRES,
            merapi_check::messages::CYCLIC_REQUIRES,
        ];
        let incomplete: Vec<Option<FileId>> = all
            .iter()
            .filter(|d| modules.contains(&d.key))
            .map(file)
            .collect();
        all.retain(|d| {
            d.key != merapi_check::messages::PACKAGE_EMPTY_OR_NOT_FOUND
                || !incomplete.contains(&file(d))
        });
        let quiet = std::mem::take(&mut self.quiet_raw_members);
        settle_raw_types(&mut all, quiet, |d| {
            let (unplaced, module, file, ..) = rank(d);
            let order = d.primary.as_ref().map(|l| l.span).map(|at| {
                let root = tree(at.file).map(|g| merapi_syntax::SyntaxNode::new_root(g.clone()));
                root.map_or_else(Vec::new, |root| resolution_order(&root, at.range))
            });
            (unplaced, module, file, order)
        });
        drop_low_priorities(&mut all, max, tree);
        all.sort_by_cached_key(|d| rank(d));
        let mut out: Vec<Diagnostic> = Vec::with_capacity(all.len());
        let mut per_file = 0usize;
        let mut current: Option<FileId> = None;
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
        let tasks = self.tasks(trees.iter().map(|(file, tree)| (*file, tree)));
        if !tasks.is_empty() {
            out.extend(tasks);
            out.sort_by_cached_key(|d| {
                let (unplaced, module, file, start, ..) = rank(d);
                let task = d.key == merapi_check::ecj_messages::TASK;
                (unplaced, module, file, start, !task)
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use merapi_check::messages;

    #[test]
    fn module_info_problems_drain_first_at_compliance_9_and_above() {
        let sources = merapi_span::SourceMap::new();
        let plain = sources.add("A.java", "class A {}");
        let module_info = sources.add("module-info.java", "module m {}");
        let at = |file: FileId| {
            Diagnostic::error(messages::CANT_RESOLVE_TYPE).at(Span::new(
                file,
                TextRange::empty(merapi_span::TextSize::from(0)),
            ))
        };
        for (args, expected) in [
            (
                vec!["-25".to_string(), "A.java".to_string()],
                vec![module_info, plain],
            ),
            (vec!["A.java".to_string()], vec![plain, module_info]),
        ] {
            let config = super::super::configure(args).unwrap();
            let mut report = EcjReport::new(Arc::new(config));
            report.set_module_info_files([module_info].into_iter().collect::<FxHashSet<_>>());
            report.collect(&at(plain), None, |_| PathBuf::new());
            report.collect(&at(module_info), None, |_| PathBuf::new());
            let drained: Vec<FileId> = report
                .drain(&FxHashMap::default(), |_| PathBuf::new())
                .iter()
                .map(|d| d.primary.as_ref().unwrap().span.file)
                .collect();
            assert_eq!(drained, expected);
        }
    }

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
