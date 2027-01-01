use std::path::{Path, PathBuf};

use rustc_hash::{FxHashMap, FxHashSet};

use merapi_diag::{Diagnostic, Severity, messages};
use merapi_jvm::{DiagnosticKind, HostDiagnostic, HostRequest, HostStatus, VmConfig};
use merapi_span::{FileId, Origin, SourceMap, Span, TextRange, TextSize};

use crate::ExitCode;
use crate::options::{CompileState, Options};
use crate::report::Reporter;

pub(crate) struct Report {
    stdout: String,
    output: String,
    diagnostics: Vec<Diagnostic>,
    marks: Vec<Option<u64>>,
    phases: Vec<(String, u64)>,
    counts: Vec<(String, u64)>,
}

pub(crate) enum Outcome {
    Continue {
        sources: Vec<PathBuf>,
        classes: bool,
        rewritten: Box<[merapi_jvm::Rewritten]>,
        outputs: Option<Box<merapi_jvm::Outputs>>,
        report: Box<Report>,
        late: Option<merapi_jvm::Pending>,
        annotated: Option<Box<merapi_jvm::AnnotatedRound>>,
        warnings: Vec<(String, String)>,
        enters: Box<[(String, u64)]>,
    },
    Fallback(PathBuf, String),
    Stop(ExitCode),
}

const WARNINGS_AND_WERROR: &str = "compiler.err.warnings.and.werror";

pub(crate) fn emit_report(report: Report, reporter: &mut Reporter<'_, '_, '_>) {
    reporter.times.host(&report.phases, &report.counts);
    if !report.stdout.is_empty() {
        let stdout =
            merapi_diag::without_line_separator(&report.stdout, merapi_diag::LINE_SEPARATOR);
        let _ = write!(reporter.out.stdout, "{stdout}");
    }
    let output = report.output.as_str();
    let mut cursor = 0usize;
    for (index, diagnostic) in report.diagnostics.iter().enumerate() {
        if let Some(mark) = report.marks.get(index).copied().flatten() {
            let target = (u32::from(utf16_to_byte(output, mark)) as usize)
                .min(output.len())
                .max(cursor);
            if target > cursor && output.is_char_boundary(target) {
                let chunk = merapi_diag::without_line_separator(
                    &output[cursor..target],
                    merapi_diag::LINE_SEPARATOR,
                );
                let _ = write!(reporter.out.stderr, "{chunk}");
                cursor = target;
            }
        }
        reporter.emit(std::slice::from_ref(diagnostic));
    }
    if cursor < output.len() {
        let chunk =
            merapi_diag::without_line_separator(&output[cursor..], merapi_diag::LINE_SEPARATOR);
        let _ = write!(reporter.out.stderr, "{chunk}");
    }
}

const MESSAGER: &str = ".proc.messager";

const LOMBOK_SKIPPED: &str = "merapi.lombok.skipped";

fn from_processor(d: &HostDiagnostic) -> bool {
    d.code != LOMBOK_SKIPPED && !d.javac_key || d.code.ends_with(MESSAGER)
}

fn from_front(d: &HostDiagnostic) -> bool {
    d.javac_key && !d.code.contains(".proc.")
}

pub(crate) fn placed_like_ecj(mut d: Diagnostic, sources: &SourceMap) -> Diagnostic {
    let Some(label) = &mut d.primary else {
        return d;
    };
    let text = sources.get(label.span.file);
    let root = merapi_syntax::parse(text.text()).syntax_node();
    match element_range(&root, label.span.range.start()) {
        Some(range) => label.span.range = range,
        None => d.primary = None,
    }
    d
}

fn element_range(root: &merapi_syntax::SyntaxNode, at: TextSize) -> Option<TextRange> {
    use merapi_syntax::SyntaxKind::{
        ANNOTATION, ANNOTATION_TYPE_DECL, CLASS_DECL, CONSTRUCTOR_DECL, ENUM_CONSTANT, ENUM_DECL,
        IDENT, INTERFACE_DECL, METHOD_DECL, MODULE_DECL, PARAMETER, PARAMETER_LIST, RECORD_DECL,
        TYPE_PARAMETER, VARIABLE_DECLARATOR,
    };
    let token = root.token_at_offset(at).right_biased()?;
    for node in token.parent_ancestors() {
        let named = || {
            let mut tokens = node.children_with_tokens().filter_map(|e| e.into_token());
            tokens.find(|t| t.kind() == IDENT).map(|t| t.text_range())
        };
        match node.kind() {
            ANNOTATION => {
                let start = node.first_token().map(|t| t.text_range().start())?;
                let end = node
                    .descendants_with_tokens()
                    .filter_map(|e| e.into_token())
                    .take_while(|t| t.text() != "(")
                    .filter(|t| t.kind() == IDENT)
                    .last()?;
                return Some(TextRange::new(start, end.text_range().end()));
            }
            CLASS_DECL | INTERFACE_DECL | ENUM_DECL | ANNOTATION_TYPE_DECL
            | VARIABLE_DECLARATOR => return named(),
            PARAMETER
                if node
                    .parent()
                    .is_some_and(|p| p.parent().is_none_or(|p| p.kind() != RECORD_DECL)) =>
            {
                return named();
            }
            METHOD_DECL | CONSTRUCTOR_DECL => {
                let start = named()?.start();
                return Some(TextRange::new(
                    start,
                    merapi_check::unused::header_end(&node)?,
                ));
            }
            RECORD_DECL | ENUM_CONSTANT | TYPE_PARAMETER | PARAMETER => return None,
            MODULE_DECL => return Some(token.text_range()),
            PARAMETER_LIST => {}
            _ => {}
        }
    }
    None
}

fn status_exit(
    status: HostStatus,
    options: &Options,
    java_home: &Path,
    reporter: &mut Reporter<'_, '_, '_>,
) -> Option<ExitCode> {
    match status {
        HostStatus::Ok => None,
        HostStatus::Error => {
            if reporter.error_count() == 0 {
                reporter.emitter.count_silent_error();
            }
            Some(reporter.finish())
        }
        HostStatus::Usage => {
            let _ = write!(reporter.out.stderr, "{}", crate::usage_text(options.mode));
            Some(ExitCode::CommandLine)
        }
        HostStatus::SysErr => Some(ExitCode::System),
        HostStatus::Uncaught => Some(ExitCode::Error),
        HostStatus::Abnormal | HostStatus::Skip => Some(ExitCode::Abnormal),
        HostStatus::Unavailable => {
            reporter.emit(&[Diagnostic::error(messages::JVM_UNAVAILABLE)
                .arg(format!("{} has no Java compiler", java_home.display()))]);
            Some(reporter.finish())
        }
    }
}

pub(crate) fn javac_compile(
    options: &Options,
    java_home: &Path,
    paths: &[PathBuf],
    reason: (PathBuf, String),
    files: &mut Files<'_>,
    reporter: &mut Reporter<'_, '_, '_>,
) -> ExitCode {
    let note = Diagnostic::new(Severity::Note, messages::JAVAC_FALLBACK)
        .arg(merapi_diag::display_path(&reason.0))
        .arg(reason.1);
    if crate::in_process() {
        reporter.emit_mandatory(&note);
    } else if options.mode == merapi_diag::Mode::Merapi {
        reporter.emit(&[note]);
    }
    let config = VmConfig {
        java_home: java_home.to_path_buf(),
        options: vm_options(options, java_home, paths.len()),
        dump_archive: dump_archive(java_home),
    };
    let request = HostRequest {
        options: options.fallback_options(),
        files: paths.iter().map(|p| p.display().to_string()).collect(),
        class_names: options.class_names.clone(),
    };
    let result = match merapi_jvm::process(&config, request) {
        Ok(result) => result,
        Err(error) => {
            reporter.emit(&[jvm_unavailable(java_home, &error)]);
            return reporter.finish();
        }
    };
    let diagnostics = result
        .diagnostics
        .iter()
        .map(|d| convert(d, files))
        .collect();
    let marks = result
        .diagnostics
        .iter()
        .map(|d| Some(d.output_mark))
        .collect();
    emit_report(
        Report {
            stdout: result.stdout,
            output: result.output,
            diagnostics,
            marks,
            phases: result.phases,
            counts: result.counts,
        },
        reporter,
    );
    status_exit(result.status, options, java_home, reporter).unwrap_or_else(|| reporter.finish())
}

fn kept(d: &HostDiagnostic, proc_only: bool, native: bool) -> bool {
    if d.code == "compiler.warn.proc.proc-only.requested.no.procs" {
        return proc_only;
    }
    if !d.javac_key || d.code.contains(".proc.") || (d.analysis && !native) {
        return true;
    }
    if d.options_phase && d.kind != DiagnosticKind::Error {
        return false;
    }
    !d.analysis
        && matches!(
            d.kind,
            DiagnosticKind::Error | DiagnosticKind::Warning | DiagnosticKind::MandatoryWarning
        )
}

fn same_warning(d: &Diagnostic, host_code: &str, message: &str) -> bool {
    if d.severity != Severity::Warning || d.key.raw.split(':').next() != Some(host_code) {
        return false;
    }
    let javac = merapi_diag::format_message(d.key.javac, &d.args);
    let raw = merapi_diag::format_raw(d.key.raw, &d.args);
    message == javac
        || message == raw
        || raw
            .split_once(": ")
            .is_some_and(|(_, args)| message == args)
        || d.lint
            .is_some_and(|lint| message == format!("[{lint}] {javac}"))
}

pub(crate) fn reported_by_host(d: &Diagnostic, warnings: &mut Vec<(String, String)>) -> bool {
    let found = warnings
        .iter()
        .position(|(code, message)| same_warning(d, code, message));
    if let Some(index) = found {
        warnings.remove(index);
    }
    found.is_some()
}

fn utf16_to_byte(text: &str, position: u64) -> TextSize {
    let bytes = text.as_bytes();
    if position <= bytes.len() as u64 {
        let limit = position as usize;
        if bytes[..limit].is_ascii() {
            return TextSize::new(position as u32);
        }
    }
    let mut units = 0u64;
    for (index, c) in text.char_indices() {
        if units >= position {
            return TextSize::new(index as u32);
        }
        units += c.len_utf16() as u64;
    }
    TextSize::of(text)
}

fn byte_offsets(text: &str, positions: impl Iterator<Item = i32>) -> FxHashMap<i32, TextSize> {
    let mut sorted: Vec<i32> = positions.filter(|&p| p >= 0).collect();
    sorted.sort_unstable();
    sorted.dedup();
    let mut out = FxHashMap::default();
    let mut chars = text.char_indices();
    let mut units = 0;
    let mut at = 0;
    for position in sorted {
        while units < position {
            let Some((index, c)) = chars.next() else {
                break;
            };
            units += c.len_utf16() as i32;
            at = index + c.len_utf8();
        }
        out.insert(position, TextSize::new(at as u32));
    }
    out
}

const FIXED: i32 = -2;

fn origins(new: &str, old: &str, entries: &[[i32; 3]]) -> Vec<Origin> {
    let place = |from: i32| if from <= FIXED { FIXED - from } else { from };
    if new.is_ascii() && old.is_ascii() {
        let size = |value: i32| TextSize::new(value as u32);
        return entries
            .iter()
            .map(|&[start, from, len]| Origin {
                start: size(start),
                from: usize::try_from(place(from))
                    .is_ok_and(|from| from <= old.len())
                    .then(|| size(place(from))),
                len: size(len.max(0)),
                fixed: from <= FIXED,
                unplaced: len < 0,
            })
            .collect();
    }
    let starts = byte_offsets(
        new,
        entries
            .iter()
            .flat_map(|&[start, _, len]| [start, start + len.max(0)]),
    );
    let froms = byte_offsets(old, entries.iter().map(|&[_, from, _]| place(from)));
    entries
        .iter()
        .map(|&[start, from, len]| Origin {
            start: starts[&start],
            from: froms.get(&place(from)).copied(),
            len: starts[&(start + len.max(0))] - starts[&start],
            fixed: from <= FIXED,
            unplaced: len < 0,
        })
        .collect()
}

pub(crate) fn add_rewritten(
    sources: &SourceMap,
    original: FileId,
    unit: merapi_jvm::Rewritten,
) -> FileId {
    let entries = origins(&unit.text, sources.get(original).text(), &unit.origins);
    sources.add_rewritten(original, unit.text, entries)
}

#[derive(Clone)]
pub(crate) struct Files<'s> {
    sources: &'s SourceMap,
    known: FxHashMap<PathBuf, FileId>,
    canonical: Option<FxHashMap<PathBuf, FileId>>,
    files: Vec<FileId>,
    charset: crate::encoding::Charset,
}

impl<'s> Files<'s> {
    pub(crate) fn new(
        sources: &'s SourceMap,
        files: &[FileId],
        charset: crate::encoding::Charset,
    ) -> Files<'s> {
        let mut known = FxHashMap::default();
        for &file in files {
            known.insert(sources.get(file).path().to_path_buf(), file);
        }
        Files {
            sources,
            known,
            canonical: None,
            files: files.to_vec(),
            charset,
        }
    }

    pub(crate) fn load(&mut self, path: &Path) -> Option<FileId> {
        if let Some(&id) = self.known.get(path) {
            return Some(id);
        }
        let key = crate::pipeline::canonical(path);
        if self.canonical.is_none() {
            let mut map = FxHashMap::default();
            for &file in &self.files {
                map.insert(
                    crate::pipeline::canonical(self.sources.get(file).path()),
                    file,
                );
            }
            self.canonical = Some(map);
        }
        if let Some(&id) = self.canonical.as_ref().and_then(|map| map.get(&key)) {
            return Some(id);
        }
        let bytes = merapi_model::read_source(&crate::pipeline::absolute(path)).ok()?;
        let text = self.charset.decode_lossy(&bytes);
        let id = self.sources.add(path.to_path_buf(), text);
        self.known.insert(path.to_path_buf(), id);
        self.files.push(id);
        if let Some(map) = &mut self.canonical {
            map.insert(key, id);
        }
        Some(id)
    }
}

fn token_at(text: &str, offset: usize) -> &str {
    let rest = &text[offset..];
    let Some(first) = rest.chars().next() else {
        return "";
    };
    let end = if first == '"' {
        let mut escaped = false;
        rest.char_indices()
            .skip(1)
            .find(|&(_, c)| {
                let done = c == '"' && !escaped;
                escaped = c == '\\' && !escaped;
                done
            })
            .map_or(rest.len(), |(i, _)| i + 1)
    } else if first.is_alphanumeric() || first == '_' || first == '$' {
        rest.char_indices()
            .find(|&(_, c)| !(c.is_alphanumeric() || c == '_' || c == '$'))
            .map_or(rest.len(), |(i, _)| i)
    } else {
        first.len_utf8()
    };
    &rest[..end]
}

fn lines(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\r' if bytes.get(i + 1) == Some(&b'\n') => {
                out.push((start, i));
                i += 2;
                start = i;
            }
            b'\r' | b'\n' => {
                out.push((start, i));
                i += 1;
                start = i;
            }
            _ => i += 1,
        }
    }
    out.push((start, bytes.len()));
    out
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

fn occurrences(line: &str, token: &str) -> Vec<usize> {
    let word = token.chars().next().is_some_and(is_word);
    line.match_indices(token)
        .map(|(i, _)| i)
        .filter(|&i| {
            !word
                || (!line[..i].chars().next_back().is_some_and(is_word)
                    && !line[i + token.len()..].chars().next().is_some_and(is_word))
        })
        .collect()
}

fn context_score(a: &str, b: &str) -> usize {
    let a = a.chars().filter(|c| !c.is_whitespace());
    let b = b.chars().filter(|c| !c.is_whitespace());
    a.zip(b).take(80).take_while(|(x, y)| x == y).count()
}

fn map_offset(rewritten: &str, original: &str, offset: usize) -> Option<usize> {
    let new_lines = lines(rewritten);
    let line = new_lines.partition_point(|&(start, _)| start <= offset) - 1;
    let (from, from_end) = new_lines[line];
    let (to, to_end) = *lines(original).get(line)?;
    let original_line = &original[to..to_end];
    let token = token_at(&rewritten[..from_end.max(offset)], offset);
    let indent = original_line.len() - original_line.trim_start().len();
    if token.trim().is_empty() {
        return Some(to + indent);
    }
    let candidates = occurrences(original_line, token);
    let after = &rewritten[offset..from_end.max(offset)];
    let before: String = rewritten[from..offset].chars().rev().collect();
    let at = candidates
        .iter()
        .copied()
        .max_by_key(|&c| {
            let ahead = context_score(after, &original_line[c..]);
            let behind: String = original_line[..c].chars().rev().collect();
            (ahead, context_score(&before, &behind))
        })
        .unwrap_or(indent);
    Some(to + at)
}

pub(crate) fn to_original(
    d: &Diagnostic,
    rewritten: &FxHashMap<FileId, FileId>,
    sources: &SourceMap,
) -> Diagnostic {
    let mut mapped = d.clone();
    let labels = mapped.primary.iter_mut().chain(mapped.secondary.iter_mut());
    for label in labels {
        let Some(&original) = rewritten.get(&label.span.file) else {
            continue;
        };
        let new_text = sources.get(label.span.file);
        let old_text = sources.get(original);
        let start = u32::from(label.span.range.start()) as usize;
        let origin = new_text
            .origin(label.span.range.start())
            .and_then(|origin| origin.from)
            .map(|from| u32::from(from) as usize);
        let Some(at) = origin.or_else(|| map_offset(new_text.text(), old_text.text(), start))
        else {
            continue;
        };
        let len = u32::from(label.span.range.len()) as usize;
        let same = new_text
            .text()
            .get(start..start + len)
            .is_some_and(|t| old_text.text()[at..].starts_with(t));
        let len = if same { len } else { 0 };
        label.span = Span::new(
            original,
            TextRange::at(TextSize::new(at as u32), TextSize::new(len as u32)),
        );
    }
    mapped
}

const PROCESSOR_SERVICE: &str = "META-INF/services/javax.annotation.processing.Processor";

fn lists_providers(text: &[u8]) -> bool {
    String::from_utf8_lossy(text).lines().any(|line| {
        let line = line.split('#').next().unwrap_or_default().trim();
        !line.is_empty()
    })
}

fn manifest_class_path(manifest: &str) -> Vec<String> {
    class_path_value(manifest)
        .map(|v| v.split_whitespace().map(decode_url).collect())
        .unwrap_or_default()
}

pub(crate) fn manifest_class_path_entries(manifest: &str) -> Vec<String> {
    class_path_value(manifest)
        .map(|v| {
            v.split_whitespace()
                .filter(|e| {
                    !e.contains(':') || e.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("file:"))
                })
                .map(decode_url)
                .collect()
        })
        .unwrap_or_default()
}

fn class_path_value(manifest: &str) -> Option<String> {
    let mut joined: Vec<String> = Vec::new();
    for line in manifest.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty() {
            break;
        }
        if let Some(rest) = line.strip_prefix(' ')
            && let Some(last) = joined.last_mut()
        {
            last.push_str(rest);
        } else {
            joined.push(line.to_string());
        }
    }
    joined.iter().find_map(|l| {
        let (name, value) = l.split_once(':')?;
        name.eq_ignore_ascii_case("Class-Path")
            .then(|| value.to_string())
    })
}

fn decode_url(entry: &str) -> String {
    let path = match entry.get(..5) {
        Some(scheme) if scheme.eq_ignore_ascii_case("file:") => {
            let rest = &entry[5..];
            match rest.strip_prefix("//") {
                Some(after) => after.find('/').map_or("", |i| &after[i..]),
                None => rest,
            }
        }
        _ => entry,
    };
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(hex) = path.get(i + 1..i + 3)
            && hex.bytes().all(|b| b.is_ascii_hexdigit())
            && let Ok(value) = u8::from_str_radix(hex, 16)
        {
            out.push(value);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct EntryStamp {
    is_dir: bool,
    len: u64,
    modified: Option<std::time::SystemTime>,
    #[cfg(unix)]
    unix: UnixStamp,
}

#[cfg(unix)]
#[derive(Clone, Copy, PartialEq, Eq)]
struct UnixStamp {
    dev: u64,
    ino: u64,
    ctime: i64,
    ctime_nsec: i64,
}

impl EntryStamp {
    fn of(meta: &std::fs::Metadata) -> EntryStamp {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        EntryStamp {
            is_dir: meta.is_dir(),
            len: meta.len(),
            modified: meta.modified().ok(),
            #[cfg(unix)]
            unix: UnixStamp {
                dev: meta.dev(),
                ino: meta.ino(),
                ctime: meta.ctime(),
                ctime_nsec: meta.ctime_nsec(),
            },
        }
    }
}

struct EntryInfo {
    stamp: EntryStamp,
    service: bool,
    class_path: Vec<PathBuf>,
}

const ENTRY_CACHE_LIMIT: usize = 8192;

fn entries() -> &'static std::sync::Mutex<FxHashMap<PathBuf, EntryInfo>> {
    static ENTRIES: std::sync::OnceLock<std::sync::Mutex<FxHashMap<PathBuf, EntryInfo>>> =
        std::sync::OnceLock::new();
    ENTRIES.get_or_init(|| std::sync::Mutex::new(FxHashMap::default()))
}

fn entry_stamp(meta: Option<&std::fs::Metadata>, service: Option<&Path>) -> Option<EntryStamp> {
    if let Some(service) = service
        && let Ok(meta) = std::fs::metadata(service)
    {
        return Some(EntryStamp::of(&meta));
    }
    meta.map(EntryStamp::of)
}

fn read_entry(path: &Path, is_dir: bool) -> Option<(bool, Vec<PathBuf>)> {
    if is_dir {
        let service =
            std::fs::read(path.join(PROCESSOR_SERVICE)).is_ok_and(|text| lists_providers(&text));
        return Some((service, Vec::new()));
    }
    let zip = merapi_jimage::Zip::open(path).ok()?;
    let mut service = None;
    let mut manifest = None;
    let _ = zip.scan_names(|offset, name| {
        if name == PROCESSOR_SERVICE.as_bytes() {
            service = Some(offset);
        } else if name.eq_ignore_ascii_case(b"META-INF/MANIFEST.MF") {
            manifest = Some(offset);
        }
    });
    if service
        .and_then(|o| zip.read(o).ok())
        .is_some_and(|t| lists_providers(&t))
    {
        return Some((true, Vec::new()));
    }
    let Some(text) = manifest.and_then(|o| zip.read(o).ok()) else {
        return Some((false, Vec::new()));
    };
    let base = path.parent().unwrap_or(Path::new("."));
    let class_path = manifest_class_path(&String::from_utf8_lossy(&text))
        .into_iter()
        .map(|entry| base.join(entry))
        .collect();
    Some((false, class_path))
}

fn entry_lists_processors(path: &Path, seen: &mut FxHashSet<PathBuf>) -> bool {
    let key = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    if !seen.insert(key.clone()) {
        return false;
    }
    let meta = std::fs::metadata(path).ok();
    let is_dir = meta.as_ref().is_some_and(std::fs::Metadata::is_dir);
    let service = is_dir.then(|| path.join(PROCESSOR_SERVICE));
    let stamp = entry_stamp(meta.as_ref(), service.as_deref());
    if let Some(stamp) = stamp
        && let Some(info) = entries().lock().ok().and_then(|map| {
            map.get(&key)
                .map(|info| (info.stamp, info.service, info.class_path.clone()))
        })
        && info.0 == stamp
    {
        return info.1
            || info
                .2
                .iter()
                .any(|entry| entry_lists_processors(entry, seen));
    }
    let Some((service, class_path)) = read_entry(path, is_dir) else {
        return false;
    };
    if let Some(stamp) = stamp
        && let Ok(mut map) = entries().lock()
    {
        if map.len() >= ENTRY_CACHE_LIMIT {
            map.clear();
        }
        map.insert(
            key,
            EntryInfo {
                stamp,
                service,
                class_path: class_path.clone(),
            },
        );
    }
    service
        || class_path
            .iter()
            .any(|entry| entry_lists_processors(entry, seen))
}

pub(crate) fn class_names_refused(options: &Options) -> Diagnostic {
    Diagnostic::error(messages::CLASS_NAMES_WITHOUT_PROCESSING).arg(options.class_names.join(","))
}

pub(crate) fn host_forced(options: &Options) -> bool {
    !options.plugins.is_empty() || !options.class_names.is_empty()
}

pub(crate) fn only_discovered(options: &Options) -> bool {
    let config = options.ecj.as_ref();
    config.is_some_and(|config| !config.processors_requested)
}

pub(crate) fn warn_unusable_jdk(options: &Options, java_home: &Path, out: &mut dyn std::io::Write) {
    let config = options.ecj.as_ref();
    let jars: Vec<&str> = config
        .into_iter()
        .flat_map(|config| &config.processor_path)
        .filter(|entry| entry_lists_processors(Path::new(entry), &mut FxHashSet::default()))
        .map(String::as_str)
        .collect();
    let _ = writeln!(
        out,
        "Annotation processors are ignored: a JDK 21 or later is required to run them, and {} is an older one. They are in {}. Use a JDK 21 or later, or -proc:none to hide this message.",
        java_home.display(),
        jars.join(", ")
    );
}

pub(crate) fn processors_found(options: &Options, class_path: &[PathBuf]) -> bool {
    let mut processor_path = None;
    let mut flags = options.flags.iter();
    while let Some(flag) = flags.next() {
        match flag.as_str() {
            "-processor" | "--processor-module-path" | "-Xprint" => return true,
            "-processorpath" | "--processor-path" => {
                processor_path = flags
                    .next()
                    .map(|v| std::env::split_paths(v).collect::<Vec<_>>());
            }
            other if other.starts_with("--processor-module-path=") => return true,
            other => {
                if let Some(v) = other.strip_prefix("--processor-path=") {
                    processor_path = Some(std::env::split_paths(v).collect());
                }
            }
        }
    }
    let search = processor_path.unwrap_or_else(|| class_path.to_vec());
    let mut seen = FxHashSet::default();
    search.iter().any(|p| entry_lists_processors(p, &mut seen))
}

fn cache_dir() -> Option<PathBuf> {
    if let Some(dir) = crate::env::var_os("MERAPI_CACHE_DIR") {
        return Some(PathBuf::from(dir));
    }
    let base = if cfg!(windows) {
        crate::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        crate::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library").join("Caches"))
    } else {
        crate::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| crate::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
    };
    base.map(|b| b.join("merapi"))
}

fn archive_path(java_home: &Path) -> Option<PathBuf> {
    use std::hash::{Hash, Hasher};
    let release = std::fs::read(java_home.join("release")).ok()?;
    let modules = std::fs::metadata(java_home.join("lib").join("modules")).ok()?;
    let mut hasher = std::hash::DefaultHasher::new();
    crate::pipeline::canonical(java_home).hash(&mut hasher);
    release.hash(&mut hasher);
    modules.len().hash(&mut hasher);
    modules.modified().ok().hash(&mut hasher);
    crate::VERSION.hash(&mut hasher);
    let dir = cache_dir()?;
    std::fs::create_dir_all(&dir).ok()?;
    remove_stale_drafts(&dir);
    Some(dir.join(format!("host-{:016x}.jsa", hasher.finish())))
}

fn remove_stale_drafts(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let now = std::time::SystemTime::now();
    for entry in entries.flatten() {
        let path = entry.path();
        let draft = path.extension().is_some_and(|e| e == "tmp")
            && path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("host-"));
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|m| now.duration_since(m).ok())
            .is_some_and(|age| age > std::time::Duration::from_secs(3600));
        if draft && old {
            let _ = std::fs::remove_file(path);
        }
    }
}

static ARCHIVE: std::sync::OnceLock<Option<(PathBuf, bool)>> = std::sync::OnceLock::new();

fn shared_archive(java_home: &Path) -> Option<(PathBuf, bool)> {
    if merapi_jvm::is_embedded() {
        return None;
    }
    ARCHIVE
        .get_or_init(|| archive_path(java_home).map(|p| (p.clone(), p.is_file())))
        .clone()
}

fn dump_archive(java_home: &Path) -> Option<PathBuf> {
    if crate::serving() {
        return None;
    }
    shared_archive(java_home).and_then(|(a, ready)| (!ready).then_some(a))
}

const SHORT_HOST_SOURCES: usize = 500;

fn vm_options(options: &Options, java_home: &Path, sources: usize) -> Vec<String> {
    let mut out = vec![
        format!("-Dapplication.home={}", java_home.display()),
        "-Djava.class.path=".to_string(),
    ];
    if !cfg!(windows) {
        out.push("--add-opens=java.base/sun.nio.fs=ALL-UNNAMED".to_string());
    }
    if let Some(cp) = crate::env::var_os("CLASSPATH") {
        out.push(format!("-Denv.class.path={}", cp.to_string_lossy()));
    }
    let serving = crate::serving();
    if serving || (options.plugins.is_empty() && sources < SHORT_HOST_SOURCES) {
        out.push("-XX:TieredStopAtLevel=1".to_string());
    }
    match shared_archive(java_home) {
        Some((archive, true)) => {
            out.push(format!("-XX:SharedArchiveFile={}", archive.display()));
            out.push("-Xlog:disable".to_string());
        }
        Some((archive, false)) if !serving => {
            out.push(format!(
                "-XX:ArchiveClassesAtExit={}",
                merapi_jvm::archive_draft(&archive).display()
            ));
            out.push("-Xlog:disable".to_string());
        }
        _ => {}
    }
    if only_discovered(options) {
        out.push("-Dsun.misc.unsafe.memory.access=allow".to_string());
    }
    out.extend(options.vm_options());
    out.push("-XX:-UsePerfData".to_string());
    out
}

fn convert(d: &HostDiagnostic, files: &mut Files<'_>) -> Diagnostic {
    let severity = match d.kind {
        DiagnosticKind::Error => Severity::Error,
        DiagnosticKind::Warning | DiagnosticKind::MandatoryWarning => Severity::Warning,
        DiagnosticKind::Note | DiagnosticKind::Other => Severity::Note,
    };
    let mut diagnostic = Diagnostic::new(severity, messages::HOST_MESSAGE)
        .arg(merapi_diag::names::sanitize(&d.message));
    if let (Some(path), Some(position)) = (&d.path, d.position)
        && let Some(file) = files.load(path)
    {
        let offset = utf16_to_byte(files.sources.get(file).text(), position);
        diagnostic = diagnostic.at(Span::new(file, TextRange::empty(offset)));
    }
    diagnostic
}

fn probe_flag(flag: &str) -> bool {
    if flag == "-XDuseUnsharedTable=true" || flag == "-XDuseUnsharedTable=false" {
        return false;
    }
    matches!(
        flag,
        "-Xprint" | "-XprintRounds" | "-XprintProcessorInfo" | "-verbose" | "-proc:only"
    ) || flag.starts_with("-XD")
}

pub(crate) fn probe_eligible(options: &Options) -> bool {
    options.ecj.is_none()
        && options.mode != merapi_diag::Mode::Ecj
        && options.plugins.is_empty()
        && options.class_names.is_empty()
        && !options.proc_mode_is("only")
        && !options.host_options().iter().any(|f| probe_flag(f))
}

pub(crate) fn annotated_eligible(options: &Options) -> bool {
    let modules = &options.modules;
    options.annotated
        && probe_eligible(options)
        && options.processing_enabled()
        && modules.module.is_none()
        && modules.module_source_path.is_empty()
        && modules.patch_module.is_empty()
}

pub(crate) struct Trial {
    failed: std::cell::Cell<Option<&'static str>>,
    over: std::cell::Cell<bool>,
    pending: std::cell::RefCell<Option<Held>>,
    backup: merapi_jvm::Backup,
}

pub(crate) struct Held {
    pub report: Report,
    pub round: merapi_jvm::AnnotatedRound,
}

impl Trial {
    pub(crate) fn new() -> Trial {
        Trial {
            failed: std::cell::Cell::new(None),
            over: std::cell::Cell::new(false),
            pending: std::cell::RefCell::new(None),
            backup: merapi_jvm::Backup::new(),
        }
    }

    pub(crate) fn hold(&self, held: Held) {
        *self.pending.borrow_mut() = Some(held);
    }

    pub(crate) fn backup(&self) -> Option<&merapi_jvm::Backup> {
        self.active().then_some(&self.backup)
    }

    pub(crate) fn take(&self) -> Option<Held> {
        self.pending.borrow_mut().take()
    }

    pub(crate) fn unsettled(&self) -> bool {
        self.pending.borrow().is_some()
    }

    pub(crate) fn fail(&self, reason: &'static str) {
        self.failed.set(Some(reason));
    }

    pub(crate) fn failed(&self) -> bool {
        self.failed.get().is_some() || self.unsettled() || self.backup.holds()
    }

    pub(crate) fn active(&self) -> bool {
        !self.over.get()
    }

    pub(crate) fn reason(&self) -> Option<&'static str> {
        self.over
            .get()
            .then(|| self.failed.get().unwrap_or("errors"))
    }

    pub(crate) fn undo(&self) {
        self.over.set(true);
        self.take();
        self.backup.restore();
    }

    pub(crate) fn settle(&self) {
        self.backup.settle();
    }
}

fn vm_config(options: &Options, java_home: &Path, sources: usize) -> VmConfig {
    VmConfig {
        java_home: java_home.to_path_buf(),
        options: vm_options(options, java_home, sources),
        dump_archive: dump_archive(java_home),
    }
}

pub(crate) fn start_probe(
    options: &Options,
    java_home: &Path,
    paths: &[PathBuf],
    backup: Option<&merapi_jvm::Backup>,
) -> merapi_jvm::Probe {
    let config = vm_config(options, java_home, paths.len());
    merapi_jvm::spawn_probe(&config, request(options, paths), backup)
}

const AFTER_PROCESSING_LINTS: &[&str] = &[
    "cast",
    "dep-ann",
    "deprecation",
    "divzero",
    "empty",
    "fallthrough",
    "finally",
    "lossy-conversions",
    "overloads",
    "overrides",
    "rawtypes",
    "removal",
    "serial",
    "static",
    "this-escape",
    "try",
    "unchecked",
    "varargs",
];

pub(crate) fn host_warning(d: &Diagnostic, entered: &FxHashSet<FileId>) -> bool {
    d.severity == Severity::Warning
        && !after_processing(d)
        && !matches!(d.lint, Some("missing-explicit-ctor" | "synchronization"))
        && d.primary
            .as_ref()
            .is_none_or(|l| !entered.contains(&l.span.file))
}

pub(crate) fn after_processing(d: &Diagnostic) -> bool {
    d.severity == Severity::Warning && d.lint.is_some_and(|l| AFTER_PROCESSING_LINTS.contains(&l))
}

pub(crate) enum Decision {
    Skip(Report),
    Host(merapi_jvm::Pending),
}

pub(crate) fn probe_decide(
    probe: merapi_jvm::Probe,
    present: Option<Vec<String>>,
    emitted: &[Diagnostic],
    files: &mut Files<'_>,
) -> Decision {
    match probe.decide(present) {
        merapi_jvm::ProbeOutcome::Host(pending) => Decision::Host(pending),
        merapi_jvm::ProbeOutcome::Skip(result) => {
            let mut own: Vec<&Diagnostic> = emitted.iter().collect();
            let mut diagnostics = Vec::new();
            let mut marks = Vec::new();
            for d in result
                .diagnostics
                .iter()
                .filter(|d| kept(d, false, true))
                .filter(|d| {
                    let found = (d.javac_key && d.kind == DiagnosticKind::Warning)
                        .then(|| {
                            own.iter()
                                .position(|own| same_warning(own, &d.code, &d.message))
                        })
                        .flatten();
                    if let Some(index) = found {
                        own.remove(index);
                    }
                    found.is_none()
                })
            {
                diagnostics.push(convert(d, files));
                marks.push(Some(d.output_mark));
            }
            Decision::Skip(Report {
                stdout: result.stdout,
                output: String::new(),
                diagnostics,
                marks,
                phases: result.phases,
                counts: result.counts,
            })
        }
    }
}

pub(crate) fn report_skip(report: Report, reporter: &mut Reporter<'_, '_, '_>) {
    reporter.times.host(&report.phases, &report.counts);
    if !report.stdout.is_empty() {
        let stdout =
            merapi_diag::without_line_separator(&report.stdout, merapi_diag::LINE_SEPARATOR);
        let _ = write!(reporter.out.stdout, "{stdout}");
    }
    if let Some(buffer) = &mut reporter.buffer {
        buffer.extend(report.diagnostics);
    }
}

fn request(options: &Options, paths: &[PathBuf]) -> HostRequest {
    let mut host_options = options.host_options();
    let before_processing = options.ecj.is_none()
        && options
            .should_stop
            .should_stop(CompileState::Process, false);
    if options.processing_only() || options.plugins.is_empty() && !before_processing {
        host_options.push("-proc:only".into());
    } else {
        if !options.processing_enabled() {
            host_options.push("-proc:none".into());
        } else if before_processing && options.proc_mode_is("full") {
            host_options.push("-proc:full".into());
        }
        host_options.push(format!(
            "-XDshould-stop.ifNoError={}",
            host_stop(options).name()
        ));
        if before_processing {
            host_options.push(format!(
                "-XDshould-stop.ifError={}",
                options.should_stop.if_error.name()
            ));
        }
        if !options
            .should_stop
            .should_stop(CompileState::Generate, false)
        {
            host_options.push("-XDmerapi.synthesizeGenerate=true".into());
        }
    }
    host_options.push("-implicit:none".into());
    if options.mode == merapi_diag::Mode::Ecj {
        host_options.retain(|f| !f.starts_with("-Xlint"));
        if only_discovered(options) {
            host_options.push("-XDmerapi.processors=discovered".into());
        }
    }
    host_options.extend(["-Xmaxerrs", "2147483647", "-Xmaxwarns", "2147483647"].map(String::from));
    if options.mode != merapi_diag::Mode::Ecj {
        let werror = |f: &&String| *f == "-Werror" || f.starts_with("-Werror:");
        host_options.extend(options.flags.iter().filter(werror).cloned());
    }
    HostRequest {
        options: host_options,
        files: paths.iter().map(|p| p.display().to_string()).collect(),
        class_names: options.class_names.clone(),
    }
}

pub(crate) fn doclint_requested(options: &Options) -> bool {
    if options.ecj.is_some()
        || options.mode == merapi_diag::Mode::Ecj
        || options.processing_only()
        || options.should_stop.should_stop(CompileState::Attr, false)
    {
        return false;
    }
    let mut all = false;
    let mut custom: Option<&str> = None;
    for flag in &options.flags {
        if flag == "-Xdoclint" {
            all = true;
        } else if let Some(list) = flag.strip_prefix("-Xdoclint:") {
            custom = Some(list);
        }
    }
    if !all && custom.is_none() {
        return false;
    }
    if !all && let Some(list) = custom {
        let mut items = list.split_whitespace().filter(|s| !s.is_empty()).peekable();
        if items.peek() == Some(&"none") && items.next().is_some() && items.next().is_none() {
            return false;
        }
    }
    true
}

fn host_stop(options: &Options) -> CompileState {
    if options.should_stop.should_stop(CompileState::Flow, false) {
        options.should_stop.if_no_error
    } else {
        CompileState::Flow
    }
}

fn doclint_request(options: &Options, paths: &[PathBuf]) -> HostRequest {
    let mut host_options = options.host_options();
    host_options.push("-proc:none".into());
    host_options.push(format!(
        "-XDshould-stop.ifNoError={}",
        host_stop(options).name()
    ));
    if !options
        .should_stop
        .should_stop(CompileState::Generate, false)
    {
        host_options.push("-XDmerapi.synthesizeGenerate=true".into());
    }
    host_options.push("-implicit:none".into());
    host_options.extend(["-Xmaxerrs", "2147483647", "-Xmaxwarns", "2147483647"].map(String::from));
    let werror = |f: &&String| *f == "-Werror" || f.starts_with("-Werror:");
    host_options.extend(options.flags.iter().filter(werror).cloned());
    HostRequest {
        options: host_options,
        files: paths.iter().map(|p| p.display().to_string()).collect(),
        class_names: Vec::new(),
    }
}

pub(crate) fn doclint(
    options: &Options,
    java_home: &Path,
    paths: &[PathBuf],
    files: &mut Files<'_>,
) -> Result<Vec<Diagnostic>, String> {
    let config = vm_config(options, java_home, paths.len());
    let result = merapi_jvm::process(&config, doclint_request(options, paths))
        .map_err(|error| error.to_string())?;
    Ok(result
        .diagnostics
        .iter()
        .filter(|d| d.code.ends_with(MESSAGER) && kept(d, false, true))
        .map(|d| convert(d, files))
        .collect())
}

pub(crate) fn start(options: &Options, java_home: &Path, paths: &[PathBuf]) -> merapi_jvm::Pending {
    let config = vm_config(options, java_home, paths.len());
    merapi_jvm::spawn_process(&config, request(options, paths))
}

pub(crate) fn jvm_unavailable(java_home: &Path, error: &merapi_jvm::JvmError) -> Diagnostic {
    let reason = match crate::pipeline::jdk_feature(java_home) {
        Some(feature) if feature < 21 => format!(
            "a JDK 21 or later is required, and {} is a JDK {feature}",
            java_home.display()
        ),
        _ => error.to_string(),
    };
    Diagnostic::error(messages::JVM_UNAVAILABLE).arg(reason)
}

pub(crate) fn finish(
    options: &Options,
    java_home: &Path,
    mut pending: merapi_jvm::Pending,
    files: &mut Files<'_>,
    reporter: &mut Reporter<'_, '_, '_>,
) -> Outcome {
    let proc_only = options.processing_only();
    let (response, late) = if proc_only {
        (pending.wait(), None)
    } else {
        let front = pending.wait_front();
        (front, pending.has_rest().then_some(pending))
    };
    let result = match response {
        Ok(result) => result,
        Err(merapi_jvm::JvmError::Attach(_)) => return Outcome::Stop(ExitCode::Delegate),
        Err(error) => {
            reporter.emit(&[jvm_unavailable(java_home, &error)]);
            return Outcome::Stop(reporter.finish());
        }
    };
    let mut errors = result
        .diagnostics
        .iter()
        .filter(|d| d.kind == DiagnosticKind::Error)
        .peekable();
    let silent = errors.peek().is_none();
    let continues = result.status == HostStatus::Error
        && match options.ecj {
            Some(_) => !silent && errors.all(|d| from_processor(d) || from_front(d)),
            None => {
                !options.should_stop.should_stop(CompileState::Attr, true)
                    && errors.all(|d| d.code.contains(".proc.") || d.code == WARNINGS_AND_WERROR)
            }
        };
    let native = result.status == HostStatus::Ok || continues;
    if native
        && !proc_only
        && let Some((path, reason)) = result.failures.into_iter().next()
    {
        return Outcome::Fallback(path, reason);
    }
    let ran = !result.sources.is_empty() || result.diagnostics.iter().any(from_processor);
    let only_front = |d: &HostDiagnostic| d.kind != DiagnosticKind::Error || from_front(d);
    let status = match result.status {
        HostStatus::Error
            if proc_only
                && ran
                && options.ecj.is_some()
                && result.diagnostics.iter().all(only_front) =>
        {
            HostStatus::Ok
        }
        status => status,
    };
    let warnings = result
        .diagnostics
        .iter()
        .filter(|d| d.javac_key && d.kind == DiagnosticKind::Warning && kept(d, proc_only, native))
        .map(|d| (d.code.clone(), d.message.clone()))
        .collect();
    let mut diagnostics: Vec<Diagnostic> = Vec::new();
    let mut marks: Vec<Option<u64>> = Vec::new();
    for d in result
        .diagnostics
        .iter()
        .filter(|d| kept(d, proc_only, native))
        .filter(|d| !(ran && proc_only && options.ecj.is_some()) || !from_front(d))
        .filter(|d| {
            options.ecj.is_none()
                || d.kind == DiagnosticKind::Error
                    && !from_processor(d)
                    && (!native || proc_only || !from_front(d))
        })
    {
        diagnostics.push(convert(d, files));
        marks.push(Some(d.output_mark));
    }
    if options.class_names_refused()
        && result
            .diagnostics
            .iter()
            .any(|d| d.code == "compiler.err.plugin.not.found")
    {
        diagnostics.push(class_names_refused(options));
        marks.push(Some(result.output.encode_utf16().count() as u64));
    }
    for skipped in result
        .diagnostics
        .iter()
        .filter(|d| d.code == LOMBOK_SKIPPED)
    {
        let jar = skipped.path.as_deref().unwrap_or(Path::new("lombok.jar"));
        let _ = writeln!(
            reporter.out.stderr,
            "Lombok is ignored: {} does not run in the JDK of {} ({}). Use a more recent version of Lombok, or -proc:none to hide this message.",
            jar.display(),
            java_home.display(),
            skipped.message
        );
    }
    if options.ecj.is_some() {
        let sent = result.diagnostics.iter().filter(|d| from_processor(d));
        for message in sent {
            let mut converted = convert(message, files);
            if converted.severity == Severity::Note {
                converted.severity = Severity::Info;
            }
            reporter.processor_messages.push(converted);
        }
        if native && !proc_only {
            let front = |d: &&HostDiagnostic| d.kind == DiagnosticKind::Error && from_front(d);
            let refused = result.diagnostics.iter().filter(front);
            reporter.host_refusals = refused.map(|d| convert(d, files)).collect();
        }
    }
    let report = Report {
        stdout: result.stdout,
        output: result.output,
        diagnostics,
        marks,
        phases: result.phases,
        counts: result.counts,
    };
    if !native || proc_only {
        emit_report(report, reporter);
        return Outcome::Stop(
            status_exit(status, options, java_home, reporter).unwrap_or_else(|| reporter.finish()),
        );
    }
    if continues && silent {
        reporter.emitter.count_silent_error();
    }
    Outcome::Continue {
        annotated: result.annotated.map(Box::new),
        sources: result.sources,
        classes: !result.classes.is_empty(),
        rewritten: result.rewritten.into(),
        outputs: result.outputs.map(Box::new),
        report: Box::new(report),
        late,
        warnings,
        enters: result.enters.into(),
    }
}

pub(crate) fn intercepted(
    diagnostics: &[HostDiagnostic],
    files: &mut Files<'_>,
) -> Vec<Diagnostic> {
    diagnostics
        .iter()
        .filter(|d| kept(d, false, true))
        .map(|d| convert(d, files))
        .collect()
}

pub(crate) fn late(pending: merapi_jvm::Pending, mut files: Files<'_>) -> crate::report::Late {
    match pending.wait_rest() {
        Ok(result) => {
            let exit = match result.status {
                HostStatus::SysErr => Some(ExitCode::System),
                HostStatus::Uncaught => Some(ExitCode::Error),
                HostStatus::Abnormal | HostStatus::Skip => Some(ExitCode::Abnormal),
                _ => None,
            };
            crate::report::Late {
                stdout: merapi_diag::without_line_separator(
                    &result.stdout,
                    merapi_diag::LINE_SEPARATOR,
                )
                .into_owned(),
                output: merapi_diag::without_line_separator(
                    &result.output,
                    merapi_diag::LINE_SEPARATOR,
                )
                .into_owned(),
                diagnostics: result
                    .diagnostics
                    .iter()
                    .filter(|d| kept(d, false, true))
                    .map(|d| convert(d, &mut files))
                    .collect(),
                exit,
            }
        }
        Err(error) => crate::report::Late {
            stdout: String::new(),
            output: String::new(),
            diagnostics: vec![Diagnostic::error(messages::JVM_UNAVAILABLE).arg(error.to_string())],
            exit: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewritten_offsets() {
        let original = "class A {\n    void f() {\n        g(1, \"x\");\n    }\n}\n";
        let rewritten = "class A {\n    void f() {\n if (p) throw null; g(1, \"x\"); }\n\n}\n";
        let at = rewritten.find("\"x\"").unwrap();
        let mapped = map_offset(rewritten, original, at).unwrap();
        assert_eq!(&original[mapped..mapped + 3], "\"x\"");
        let g = rewritten.find("g(").unwrap();
        assert_eq!(
            &original[map_offset(rewritten, original, g).unwrap()..][..2],
            "g("
        );
        assert_eq!(token_at("foo.bar", 0), "foo");
        let original = "class A {\r    int n;\r    int f(int n) { return in + n; }\r}\r";
        let rewritten = "class A {\r    int n;\r    int f(int n) { if (n == 0) throw null; return in + n; }\r}\r";
        let at = rewritten.rfind("n;").unwrap();
        let mapped = map_offset(rewritten, original, at).unwrap();
        assert_eq!(mapped, original.rfind("n;").unwrap());
        assert_eq!(token_at("\"a\\\"b\" +", 0), "\"a\\\"b\"");
    }

    #[test]
    fn manifest_entries() {
        let text = "Manifest-Version: 1.0\r\nClass-Path: a.jar lib/b\r\n .jar\r\nMain-Class: X\r\n";
        assert_eq!(manifest_class_path(text), vec!["a.jar", "lib/b.jar"]);
        let text = "class-path: my%20lib.jar file:/opt/x.jar file:///opt/y%2B.jar\n";
        assert_eq!(
            manifest_class_path(text),
            vec!["my lib.jar", "/opt/x.jar", "/opt/y+.jar"]
        );
        let text = "Manifest-Version: 1.0\r\n\r\nName: x.txt\r\nClass-Path: in-section.jar\r\n";
        assert!(manifest_class_path(text).is_empty());
        assert!(lists_providers(b"# none\n  p.Q # c\n"));
        assert!(!lists_providers(b"# none\n\n"));
    }

    #[test]
    fn processor_discovery_cache_tracks_changes() {
        fn stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
            let mut out = Vec::new();
            let mut central = Vec::new();
            for (name, data) in entries {
                let local = out.len() as u32;
                let name = name.as_bytes();
                out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
                out.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
                out.extend_from_slice(&0u32.to_le_bytes());
                out.extend_from_slice(&(data.len() as u32).to_le_bytes());
                out.extend_from_slice(&(data.len() as u32).to_le_bytes());
                out.extend_from_slice(&(name.len() as u16).to_le_bytes());
                out.extend_from_slice(&0u16.to_le_bytes());
                out.extend_from_slice(name);
                out.extend_from_slice(data);
                central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
                central.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
                central.extend_from_slice(&0u32.to_le_bytes());
                central.extend_from_slice(&(data.len() as u32).to_le_bytes());
                central.extend_from_slice(&(data.len() as u32).to_le_bytes());
                central.extend_from_slice(&(name.len() as u16).to_le_bytes());
                central.extend_from_slice(&[0; 12]);
                central.extend_from_slice(&local.to_le_bytes());
                central.extend_from_slice(name);
            }
            let central_offset = out.len() as u32;
            out.extend_from_slice(&central);
            out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
            out.extend_from_slice(&[0, 0, 0, 0]);
            out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
            out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
            out.extend_from_slice(&(central.len() as u32).to_le_bytes());
            out.extend_from_slice(&central_offset.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out
        }
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path().join("lib");
        std::fs::create_dir_all(&lib).unwrap();
        let mut seen = FxHashSet::default();
        assert!(!entry_lists_processors(&lib, &mut seen));
        let service_dir = lib.join("META-INF").join("services");
        std::fs::create_dir_all(&service_dir).unwrap();
        let service = service_dir.join("javax.annotation.processing.Processor");
        std::fs::write(&service, "p.Proc\n").unwrap();
        let mut seen = FxHashSet::default();
        assert!(entry_lists_processors(&lib, &mut seen));
        std::fs::write(&service, "#\n").unwrap();
        let mut seen = FxHashSet::default();
        assert!(!entry_lists_processors(&lib, &mut seen));
        std::fs::remove_file(&service).unwrap();
        let mut seen = FxHashSet::default();
        assert!(!entry_lists_processors(&lib, &mut seen));
        let a = dir.path().join("a.jar");
        let b = dir.path().join("b.jar");
        let manifest = b"Manifest-Version: 1.0\r\nClass-Path: b.jar\r\n\r\n";
        std::fs::write(&a, stored_zip(&[("META-INF/MANIFEST.MF", manifest)])).unwrap();
        std::fs::write(
            &b,
            stored_zip(&[(
                "META-INF/services/javax.annotation.processing.Processor",
                b"p.Proc\n",
            )]),
        )
        .unwrap();
        let mut seen = FxHashSet::default();
        assert!(entry_lists_processors(&a, &mut seen));
        std::fs::write(&b, stored_zip(&[("A.class", b"x")])).unwrap();
        let mut seen = FxHashSet::default();
        assert!(!entry_lists_processors(&a, &mut seen));
    }

    #[test]
    fn host_compiler_levels() {
        let args = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let home = Path::new("/nonexistent-jdk");
        let parse =
            |list: &[&str]| crate::options::parse(merapi_diag::Mode::Javac, args(list)).unwrap();
        let short = |options: &Options, sources| {
            vm_options(options, home, sources).contains(&"-XX:TieredStopAtLevel=1".to_string())
        };
        let processors = parse(&["-processorpath", "procs", "A.java"]);
        assert!(short(&processors, 1));
        assert!(short(&processors, SHORT_HOST_SOURCES - 1));
        assert!(!short(&processors, SHORT_HOST_SOURCES));
        let plugin = parse(&["-Xplugin:P", "A.java"]);
        assert!(!short(&plugin, 1));
        let tiered = parse(&[
            "-J-XX:TieredStopAtLevel=4",
            "-J-XX:+UsePerfData",
            "-processorpath",
            "p",
            "A.java",
        ]);
        let vm = vm_options(&tiered, home, 1);
        let level = vm
            .iter()
            .rposition(|o| o.starts_with("-XX:TieredStopAtLevel"));
        assert_eq!(
            level.map(|i| vm[i].as_str()),
            Some("-XX:TieredStopAtLevel=4")
        );
        assert_eq!(vm.last().map(String::as_str), Some("-XX:-UsePerfData"));
    }

    #[test]
    fn utf16_offsets() {
        assert_eq!(utf16_to_byte("abc", 1), TextSize::new(1));
        assert_eq!(utf16_to_byte("é𝄞x", 3), TextSize::new(6));
        assert_eq!(utf16_to_byte("ab", 9), TextSize::new(2));
    }

    #[test]
    fn host_diagnostic_filter() {
        let d = |kind, code: &str| HostDiagnostic {
            kind,
            code: code.into(),
            path: None,
            position: None,
            line: None,
            column: None,
            message: String::new(),
            analysis: false,
            options_phase: false,
            javac_key: true,
            output_mark: 0,
        };
        assert!(kept(
            &d(DiagnosticKind::Note, "compiler.note.proc.messager"),
            false,
            true
        ));
        assert!(kept(
            &d(DiagnosticKind::Error, "compiler.err.cant.resolve"),
            false,
            true
        ));
        assert!(kept(
            &d(DiagnosticKind::Warning, "compiler.warn.sun.proprietary"),
            false,
            true
        ));
        assert!(!kept(
            &d(DiagnosticKind::Note, "compiler.note.deprecated.filename"),
            false,
            true
        ));
        let none = "compiler.warn.proc.proc-only.requested.no.procs";
        assert!(!kept(&d(DiagnosticKind::Warning, none), false, true));
        assert!(kept(&d(DiagnosticKind::Warning, none), true, true));
        let plugin = HostDiagnostic {
            analysis: true,
            javac_key: false,
            ..d(DiagnosticKind::Warning, "compiler.warn.error.prone")
        };
        assert!(kept(&plugin, false, true));
        let attr = HostDiagnostic {
            analysis: true,
            ..d(DiagnosticKind::Error, "compiler.err.cant.resolve")
        };
        assert!(!kept(&attr, false, true));
        assert!(kept(&attr, false, false));
    }

    #[test]
    fn doclint_options_follow_javac_arguments() {
        let parse = |list: &[&str]| {
            let args = list.iter().map(|s| s.to_string()).collect();
            crate::options::parse(merapi_diag::Mode::Javac, args).unwrap()
        };
        assert!(doclint_requested(&parse(&["-Xdoclint", "A.java"])));
        assert!(doclint_requested(&parse(&[
            "-Xdoclint:all,-missing",
            "A.java"
        ])));
        assert!(!doclint_requested(&parse(&["-Xdoclint:none", "A.java"])));
        assert!(!doclint_requested(&parse(&[
            "-Xdoclint/package:a.b",
            "A.java"
        ])));
        assert!(doclint_requested(&parse(&[
            "-Xdoclint",
            "-Xdoclint:none",
            "A.java"
        ])));
        assert!(!doclint_requested(&parse(&[
            "-Xdoclint",
            "-proc:only",
            "A.java"
        ])));
        assert!(!doclint_requested(&parse(&[
            "-Xdoclint",
            "--should-stop=ifNoError=ENTER",
            "A.java"
        ])));
        assert!(!doclint_requested(&parse(&[
            "-Xdoclint",
            "--should-stop=ifNoError=PROCESS",
            "A.java"
        ])));
        assert!(doclint_requested(&parse(&[
            "-Xdoclint",
            "--should-stop=ifNoError=ATTR",
            "A.java"
        ])));
        let none = doclint_request(&parse(&["-proc:none", "-Xdoclint", "A.java"]), &[]);
        assert!(none.options.iter().any(|f| f == "-proc:none"));
        let default = doclint_request(&parse(&["-Xdoclint", "A.java"]), &[]);
        assert!(default.options.iter().any(|f| f == "-proc:none"));
        assert!(
            default
                .options
                .iter()
                .any(|f| f == "-XDshould-stop.ifNoError=FLOW")
        );
        assert!(
            default
                .options
                .iter()
                .any(|f| f == "-XDmerapi.synthesizeGenerate=true")
        );
        let attr = doclint_request(
            &parse(&["-Xdoclint", "--should-stop=ifNoError=ATTR", "A.java"]),
            &[],
        );
        assert!(
            attr.options
                .iter()
                .any(|f| f == "-XDshould-stop.ifNoError=ATTR")
        );
        assert!(
            !attr
                .options
                .iter()
                .any(|f| f == "-XDmerapi.synthesizeGenerate=true")
        );
        let flow = doclint_request(
            &parse(&["-Xdoclint", "--should-stop=ifNoError=FLOW", "A.java"]),
            &[],
        );
        assert!(
            flow.options
                .iter()
                .any(|f| f == "-XDshould-stop.ifNoError=FLOW")
        );
        assert!(
            !flow
                .options
                .iter()
                .any(|f| f == "-XDmerapi.synthesizeGenerate=true")
        );
    }

    #[test]
    fn probe_ignores_the_maven_unshared_name_table() {
        let parse = |list: &[&str]| {
            let args = list.iter().map(|s| s.to_string()).collect();
            crate::options::parse(merapi_diag::Mode::Javac, args).unwrap()
        };
        let options = parse(&[
            "-processorpath",
            "procs",
            "-proc:full",
            "-XDuseUnsharedTable=true",
            "A.java",
        ]);
        assert!(probe_eligible(&options));
        let options = parse(&[
            "-processorpath",
            "procs",
            "-proc:full",
            "-XDuseUnsharedTable=false",
            "A.java",
        ]);
        assert!(probe_eligible(&options));
        let options = parse(&[
            "-processorpath",
            "procs",
            "-proc:full",
            "-XDfoo=bar",
            "A.java",
        ]);
        assert!(!probe_eligible(&options));
    }
}
