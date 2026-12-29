use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use merapi_check::Sources;
use merapi_diag::{Diagnostic, Severity};
use merapi_model::{ClassId, Model, Type};
use merapi_span::{FileId, SourceMap, TextSize};
use merapi_syntax::SyntaxKind::{
    ANNOTATION, CLASS_BODY, CLASS_TYPE, ENUM_BODY, EXTENDS_CLAUSE, IMPLEMENTS_CLAUSE,
};
use merapi_syntax::ast::{self, AstNode};
use rustc_hash::{FxHashMap, FxHashSet};

use super::{Config, bind, problem_for_template};

const DOCTYPE: &str = "<!DOCTYPE compiler PUBLIC \"-//Eclipse.org//DTD Eclipse JDT 3.2.006 Compiler//EN\" \"https://www.eclipse.org/jdt/core/compiler_32_006.dtd\">";
const LINES_PER_DOT: usize = 2000;

pub type Problem = (Diagnostic, String);

pub struct Written {
    pub file: FileId,
    pub name: String,
    pub path: PathBuf,
}

pub enum Event {
    Parse(FileId, usize),
    Read(String),
    Analyze(FileId),
}

type ClassUses = FxHashMap<FileId, Vec<(TextSize, ClassId)>>;

struct Loader<'a> {
    model: &'a Model,
    sources: &'a Sources,
    uses: ClassUses,
    loaded: FxHashSet<ClassId>,
    units: Vec<usize>,
    events: Vec<Event>,
}

impl Loader<'_> {
    fn accept(&mut self, file: usize) {
        if !self.units.contains(&file) {
            self.units.push(file);
            let of = self.units.len();
            self.events
                .push(Event::Parse(self.sources.files[file].file, of));
            self.headers(file);
        }
    }

    fn load(&mut self, class: ClassId) {
        if !self.loaded.insert(class) {
            return;
        }
        if let Some(index) = self.sources.class_index(class) {
            self.accept(self.sources.classes()[index].file);
            return;
        }
        let name = self.model.class_name(class);
        if let Some((outer, _)) = name.as_str().rsplit_once('$')
            && let Some(outer) = self.model.find(outer)
        {
            self.load(outer);
        }
        self.events.push(Event::Read(name.to_string()));
    }

    fn load_named(&mut self, name: &str) {
        if let Some(class) = self.model.find(name) {
            self.load(class);
        }
    }

    fn headers(&mut self, file: usize) {
        let sources = self.sources;
        let classes = &sources.files[file].classes;
        let id = sources.files[file].file;
        let mut annotations = Vec::new();
        for &index in classes {
            let Some(node) = sources.class_node(index) else {
                continue;
            };
            let bodies = node
                .children()
                .filter(|n| matches!(n.kind(), CLASS_BODY | ENUM_BODY));
            let end = bodies.map(|n| n.text_range().start()).next();
            let end = end.unwrap_or(node.text_range().end());
            let within =
                |&(pos, _): &(TextSize, ClassId)| pos >= node.text_range().start() && pos < end;
            let used: Vec<_> = self
                .uses
                .get(&id)
                .into_iter()
                .flatten()
                .copied()
                .filter(within)
                .collect();
            let kind = |pos: TextSize, kinds: &[merapi_syntax::SyntaxKind]| {
                let token = node.token_at_offset(pos).right_biased();
                let mut above = token.into_iter().flat_map(|t| t.parent_ancestors());
                above.find(|n| kinds.contains(&n.kind()))
            };
            for &(pos, class) in &used {
                if kind(pos, &[ANNOTATION]).is_none() && kind(pos, &[EXTENDS_CLAUSE]).is_some() {
                    self.load(class);
                }
            }
            self.load_named("java/lang/Object");
            for &(pos, class) in &used {
                if let Some(annotation) = kind(pos, &[ANNOTATION]) {
                    annotations.push((class, annotation.text().contains_char('(')));
                } else if kind(pos, &[IMPLEMENTS_CLAUSE]).is_some() {
                    self.load(class);
                }
            }
        }
        for (class, with_values) in annotations {
            self.load(class);
            if with_values && let Ok(info) = self.model.complete(class) {
                for method in info.methods.iter() {
                    let mut ty = &method.ret;
                    while let Type::Array(component) = ty {
                        ty = component;
                    }
                    if let Some(class) = ty.class_id() {
                        self.load(class);
                    }
                }
            }
        }
    }

    fn body(&mut self, file: usize) {
        let data = &self.sources.files[file];
        let root = merapi_syntax::SyntaxNode::new_root(data.green.clone());
        for import in root.children().filter_map(ast::ImportDecl::cast) {
            if import.is_on_demand() || import.is_static() || import.is_module() {
                continue;
            }
            let Some(name) = import.name() else {
                continue;
            };
            self.load_named(&dotted(name.syntax()).replace('.', "/"));
        }
        for (_, class) in self.uses.get(&data.file).cloned().unwrap_or_default() {
            self.load(class);
        }
    }
}

pub fn events(sources: &Sources, model: &Model) -> Vec<Event> {
    let mut uses = ClassUses::default();
    for (file, pos, class) in merapi_check::unused::class_uses(sources, model) {
        uses.entry(file).or_default().push((pos, class));
    }
    for data in &sources.files {
        let root = merapi_syntax::SyntaxNode::new_root(data.green.clone());
        for node in root.descendants().filter(|n| n.kind() == CLASS_TYPE) {
            let name = dotted(&node);
            let end = name.find(['<', '@']).unwrap_or(name.len());
            if let Some(class) = model.find(&name[..end].replace('.', "/"))
                && name[..end].contains('.')
            {
                let used = uses.entry(data.file).or_default();
                used.push((node.text_range().start(), class));
            }
        }
    }
    for used in uses.values_mut() {
        used.sort_by_key(|(pos, _)| *pos);
    }
    let explicit = sources.options.explicit_files.min(sources.files.len());
    let mut loader = Loader {
        model,
        sources,
        uses,
        loaded: FxHashSet::default(),
        units: (0..explicit).collect(),
        events: Vec::new(),
    };
    for data in &sources.files[..explicit] {
        loader.events.push(Event::Parse(data.file, explicit));
    }
    for file in 0..explicit {
        loader.headers(file);
    }
    let mut next = 0;
    loop {
        if next == loader.units.len() {
            let missing = (0..sources.files.len()).find(|file| !loader.units.contains(file));
            let Some(missing) = missing else {
                return loader.events;
            };
            loader.accept(missing);
        }
        let file = loader.units[next];
        loader.events.push(Event::Analyze(sources.files[file].file));
        loader.body(file);
        next += 1;
    }
}

fn is_xml(path: &str) -> bool {
    let extension = path.rfind('.').map(|dot| &path[dot..]);
    extension.is_some_and(|e| e.eq_ignore_ascii_case(".xml"))
}

fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '&' => out.push_str("&amp;"),
            c => out.push(c),
        }
    }
    out
}

struct Xml {
    text: String,
    depth: usize,
}

impl Xml {
    fn at(depth: usize) -> Xml {
        Xml {
            text: String::new(),
            depth,
        }
    }

    fn tag(&mut self, name: &str, parameters: &[(&str, String)], close: bool) {
        self.text.extend(std::iter::repeat_n('\t', self.depth));
        self.text.push_str(&format!("<{name}"));
        let parameters: BTreeMap<_, _> = parameters.iter().map(|(k, v)| (*k, v)).collect();
        for (key, value) in parameters {
            self.text
                .push_str(&format!(" {key}=\"{}\"", escaped(value)));
        }
        self.text.push_str(if close { "/>\n" } else { ">\n" });
        self.depth += usize::from(!close);
    }

    fn end(&mut self, name: &str) {
        self.depth -= 1;
        self.text.extend(std::iter::repeat_n('\t', self.depth));
        self.text.push_str(&format!("</{name}>\n"));
    }

    fn value(&mut self, name: &str, value: &str) {
        self.tag(name, &[("value", value.to_string())], true);
    }
}

fn timestamp() -> String {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH);
    let seconds = elapsed.map_or(0, |d| d.as_secs());
    let (days, time) = (seconds / 86400, seconds % 86400);
    let shifted = days + 719468;
    let era = shifted / 146097;
    let of_era = shifted % 146097;
    let year = (of_era - of_era / 1460 + of_era / 36524 - of_era / 146096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = year + era * 400 + u64::from(month <= 2);
    let (hours, minutes) = (time / 3600, time / 60 % 60);
    format!(
        "{year:04}-{month:02}-{day:02} {hours:02}:{minutes:02}:{:02} UTC",
        time % 60
    )
}

fn append(config: &Config, text: &str) {
    if let Some(log) = &config.log
        && let Ok(mut file) = std::fs::OpenOptions::new().append(true).open(log)
    {
        let _ = file.write_all(merapi_diag::platform_lines(text).as_bytes());
    }
}

impl Config {
    pub fn logs_xml(&self) -> bool {
        self.log.as_deref().is_some_and(is_xml)
    }

    pub fn reports_session(&self) -> bool {
        self.verbose || self.log.is_some()
    }
}

pub fn package(root: &merapi_syntax::SyntaxNode) -> String {
    let package = root.children().find_map(ast::PackageDecl::cast);
    let name = package.and_then(|package| package.name());
    name.map_or_else(String::new, |name| dotted(name.syntax()).replace('.', "/"))
}

fn dotted(name: &merapi_syntax::SyntaxNode) -> String {
    let tokens = name.descendants_with_tokens();
    let tokens = tokens.filter_map(|e| e.into_token());
    let tokens = tokens.filter(|t| !t.kind().is_trivia());
    tokens.map(|t| t.text().to_string()).collect()
}

pub fn log_text(config: &Config, text: &str) {
    if !config.logs_xml() {
        append(config, text);
    }
}

pub fn start(config: &Config) {
    let Some(log) = &config.log else {
        return;
    };
    if std::fs::write(log, "").is_err() {
        return;
    }
    let (name, version, copyright) = (
        bind("compiler.name", &[]),
        super::compiler_version(),
        bind("compiler.copyright", &[]),
    );
    if !config.logs_xml() {
        let shown = bind("misc.version", &[&name, &version, &copyright]);
        append(config, &format!("# {}\n# {shown}\n", timestamp()));
        return;
    }
    let text = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!-- {} -->\n{DOCTYPE}\n",
        timestamp()
    );
    let mut xml = Xml { text, depth: 0 };
    let compiler = [
        ("name", name),
        ("version", version),
        ("copyright", copyright),
    ];
    xml.tag("compiler", &compiler, false);
    xml.tag("command_line", &[], false);
    for argument in &config.arguments {
        xml.value("argument", argument);
    }
    xml.end("command_line");
    xml.tag("options", &[], false);
    for (key, value) in &config.settings {
        let parameters = [("key", key.clone()), ("value", value.clone())];
        xml.tag("option", &parameters, true);
    }
    xml.end("options");
    xml.tag("classpaths", &[], false);
    let home = crate::pipeline::find_java_home().unwrap_or_default();
    for entry in &config.search_path {
        let path = match entry.path.is_empty() {
            true => home.join("lib").join("jrt-fs.jar"),
            false => entry.absolute(),
        };
        let (id, separator) = match path.is_dir() {
            true => ("FOLDER", std::path::MAIN_SEPARATOR_STR),
            false if path.is_file() => ("JAR", ""),
            false => continue,
        };
        let path = format!("{}{separator}", path.display());
        xml.tag("classpath", &[("id", id.to_string()), ("path", path)], true);
    }
    xml.end("classpaths");
    for (tag, messages) in [
        ("warning", config.multiple_encodings.as_slice()),
        ("error", config.pending_errors.as_slice()),
    ] {
        for message in messages {
            xml.tag(tag, &[("message", message.clone())], true);
        }
    }
    append(config, &xml.text);
}

pub fn repetition(config: &Config, index: usize, out: &mut crate::Output<'_>) {
    if config.show_progress && config.log.is_some() && index == 0 {
        let text = format!("{}\n", bind("progress.compiling", &[]));
        let _ = write!(out.stdout, "{text}");
        log_text(config, &text);
    }
    if config.repetitions > 1 {
        let (index, count) = ((index + 1).to_string(), config.repetitions.to_string());
        let text = format!("{}\n", bind("compile.repetition", &[&index, &count]));
        let _ = write!(out.stdout, "{text}");
        log_text(config, &text);
    }
}

pub fn end(config: &Config, out: &mut crate::Output<'_>) {
    if config.show_progress && config.log.is_some() {
        let _ = writeln!(out.stdout);
    }
    if config.logs_xml() {
        append(config, "</compiler>\n");
    }
}

#[derive(Default)]
pub struct Session {
    pub written: Vec<Written>,
    pub unwritten: Vec<(FileId, String)>,
    pub events: Option<Vec<Event>>,
    pub outputs: FxHashMap<FileId, Option<String>>,
}

fn severity(d: &Diagnostic) -> &'static str {
    match d.severity {
        Severity::Error => "ERROR",
        Severity::Warning => "WARNING",
        _ => "INFO",
    }
}

fn is_task(d: &Diagnostic) -> bool {
    d.key == merapi_check::ecj_messages::TASK
}

fn units(sources: &str, range: std::ops::Range<usize>) -> usize {
    sources[range].encode_utf16().count()
}

fn problem(xml: &mut Xml, (d, message): &Problem, sources: &SourceMap) {
    let known = problem_for_template(d.key.ecj);
    let mut parameters = Vec::new();
    let task = is_task(d);
    if !task {
        parameters.push(("severity", severity(d).to_string()));
        if let Some(known) = known {
            parameters.push(("id", known.name.to_string()));
            parameters.push(("problemID", known.id.to_string()));
            parameters.push(("categoryID", known.category.to_string()));
        }
    }
    if let Some(option) = known.and_then(|p| p.option) {
        parameters.push(("optionKey", option.to_string()));
    }
    let span = d.primary.as_ref().map(|label| label.span);
    let source = span.map(|span| (sources.get(span.file), span.range));
    let text = source.as_ref().map_or("", |(file, _)| file.text());
    let (start, end) = span.map_or((0, 0), |span| {
        (
            u32::from(span.range.start()) as usize,
            u32::from(span.range.end()) as usize,
        )
    });
    let line = text[..start].bytes().filter(|b| *b == b'\n').count() + 1;
    let first = units(text, 0..start);
    let last = first as i64 + units(text, start..end) as i64 - 1;
    parameters.push(("line", line.to_string()));
    parameters.push(("charStart", first.to_string()));
    parameters.push(("charEnd", last.to_string()));
    xml.tag(if task { "task" } else { "problem" }, &parameters, false);
    xml.value("message", message);
    let begin = text[..start].rfind(['\n', '\r']).map_or(0, |at| at + 1);
    let stop = text[end..]
        .find(['\n', '\r'])
        .map_or(text.len(), |at| end + at);
    let shown = &text[begin..stop];
    let begin = begin + shown.len() - shown.trim_start_matches([' ', '\t']).len();
    let offset = units(text, begin.min(start)..start) as i64;
    let context = [
        ("value", shown.trim_matches([' ', '\t']).to_string()),
        ("sourceStart", offset.to_string()),
        ("sourceEnd", (offset + last - first as i64).to_string()),
    ];
    xml.tag("source_context", &context, true);
    let used = |index: &usize| d.key.ecj.contains(&format!("{{{index}}}"));
    let count = (0..d.args.len())
        .rev()
        .find(used)
        .map_or(0, |last| last + 1);
    if !task && count > 0 {
        xml.tag("arguments", &[], false);
        for argument in &d.args[..count] {
            xml.value("argument", argument);
        }
        xml.end("arguments");
    }
    xml.end(if task { "task" } else { "problem" });
}

impl Session {
    fn default_events(files: &[FileId]) -> Vec<Event> {
        let parsed = files.iter().map(|file| Event::Parse(*file, files.len()));
        parsed
            .chain(files.iter().map(|file| Event::Analyze(*file)))
            .collect()
    }

    fn verbose(&self, events: &[Event], sources: &SourceMap) -> String {
        let shown = |file: FileId| {
            let path = crate::pipeline::canonical(sources.get(file).path());
            merapi_diag::display_path(&path)
        };
        let mut out = String::new();
        let (mut total, mut analyzed, mut written) = (0usize, 0usize, 0usize);
        let mut current: Option<FileId> = None;
        let mut line = |text: String| {
            out.push_str(&text);
            out.push('\n');
        };
        let mut finish =
            |file: FileId, index: usize, total: usize, line: &mut dyn FnMut(String)| {
                for class in self.written.iter().filter(|w| w.file == file) {
                    written += 1;
                    line(format!("[writing    {}.class - #{written}]", class.name));
                }
                line(format!("[completed  {} - #{index}/{total}]", shown(file)));
            };
        for event in events {
            match event {
                Event::Parse(file, of) => {
                    total += 1;
                    line(format!("[parsing    {} - #{total}/{of}]", shown(*file)));
                }
                Event::Read(name) => line(format!("[reading    {name}.class]")),
                Event::Analyze(file) => {
                    if let Some(previous) = current.replace(*file) {
                        finish(previous, analyzed, total, &mut line);
                    }
                    analyzed += 1;
                    line(format!(
                        "[analyzing  {} - #{analyzed}/{total}]",
                        shown(*file)
                    ));
                }
            }
        }
        if let Some(last) = current {
            finish(last, analyzed, total, &mut line);
        }
        let unit = if total > 1 { "units" } else { "unit" };
        line(format!("[{total} {unit} compiled]"));
        out
    }

    pub fn finish(
        &self,
        config: &Config,
        sources: &SourceMap,
        problems: &[Problem],
        extra: &[Problem],
        files: &[(FileId, String, Option<String>)],
        out: &mut crate::Output<'_>,
    ) {
        let progress = config.show_progress && config.log.is_some();
        let fallback;
        let events = match &self.events {
            Some(events) => events,
            None => {
                let files: Vec<FileId> = files.iter().map(|(file, ..)| *file).collect();
                fallback = Session::default_events(&files);
                &fallback
            }
        };
        if config.verbose {
            let _ = write!(out.stdout, "{}", self.verbose(events, sources));
        }
        if progress {
            let mut lines = 0;
            for event in events {
                if let Event::Analyze(file) = event {
                    lines += sources
                        .get(*file)
                        .text()
                        .bytes()
                        .filter(|b| *b == b'\n')
                        .count();
                    if lines > LINES_PER_DOT {
                        let _ = write!(out.stdout, ".");
                        lines = 0;
                    }
                }
            }
        }
        let count = self.written.len();
        if config.logs_xml() {
            self.log(config, sources, problems, extra, files, events);
        }
        if count != 0 && (config.verbose || progress) {
            let text = match count {
                1 => bind("compile.oneClassFileGenerated", &[]),
                _ => bind("compile.severalClassFilesGenerated", &[&count.to_string()]),
            };
            let _ = writeln!(out.stdout, "{text}");
            log_text(config, &format!("{text}\n"));
        }
    }

    fn log(
        &self,
        config: &Config,
        sources: &SourceMap,
        problems: &[Problem],
        extra: &[Problem],
        files: &[(FileId, String, Option<String>)],
        events: &[Event],
    ) {
        let count = |list: &[&Problem], severity: Severity| {
            let list = list
                .iter()
                .filter(|(d, _)| !is_task(d) && d.severity == severity);
            list.count()
        };
        let summary = |list: &[&Problem], problems: usize| {
            vec![
                ("problems", problems.to_string()),
                ("errors", count(list, Severity::Error).to_string()),
                ("warnings", count(list, Severity::Warning).to_string()),
                ("infos", count(list, Severity::Info).to_string()),
            ]
        };
        let mut xml = Xml::at(1);
        xml.tag("sources", &[], false);
        for event in events {
            let Event::Analyze(id) = event else {
                continue;
            };
            let path = crate::pipeline::canonical(sources.get(*id).path());
            let mut parameters = vec![("path", merapi_diag::display_path(&path))];
            if let Some((_, package, output)) = files.iter().find(|(file, ..)| file == id) {
                if !package.is_empty() {
                    parameters.push(("package", package.clone()));
                }
                parameters.extend(output.clone().map(|output| ("output", output)));
            }
            xml.tag("source", &parameters, false);
            let here = |(d, _): &&Problem| d.primary.as_ref().is_some_and(|l| l.span.file == *id);
            let (tasks, others): (Vec<&Problem>, Vec<&Problem>) =
                problems.iter().filter(here).partition(|(d, _)| is_task(d));
            if !others.is_empty() {
                let shown = others.len() - count(&others, Severity::Info);
                xml.tag("problems", &summary(&others, shown), false);
                others.iter().for_each(|d| problem(&mut xml, d, sources));
                xml.end("problems");
            }
            if !tasks.is_empty() {
                xml.tag("tasks", &[("tasks", tasks.len().to_string())], false);
                tasks.iter().for_each(|d| problem(&mut xml, d, sources));
                xml.end("tasks");
            }
            for class in self.written.iter().filter(|class| class.file == *id) {
                let path = std::path::absolute(&class.path).unwrap_or_else(|_| class.path.clone());
                xml.tag("classfile", &[("path", path.display().to_string())], true);
            }
            for (_, message) in self.unwritten.iter().filter(|(file, _)| file == id) {
                xml.tag("error", &[("message", message.clone())], true);
            }
            xml.end("source");
        }
        xml.end("sources");
        if !extra.is_empty() {
            let count = [("problems", extra.len().to_string())];
            xml.tag("extra_problems", &count, false);
            for (d, message) in extra {
                xml.tag(
                    "extra_problem",
                    &[("severity", severity(d).to_string())],
                    false,
                );
                xml.value("message", message);
                xml.end("extra_problem");
            }
            xml.end("extra_problems");
        }
        xml.tag("stats", &[], false);
        let all: Vec<&Problem> = problems.iter().chain(extra).collect();
        if !all.is_empty() {
            let mut parameters = summary(&all, all.len());
            let tasks = all.iter().filter(|(d, _)| is_task(d)).count();
            parameters.push(("tasks", tasks.to_string()));
            xml.tag("problem_summary", &parameters, true);
        }
        if !self.written.is_empty() && (config.verbose || config.show_progress) {
            xml.value("number_of_classfiles", &self.written.len().to_string());
        }
        xml.end("stats");
        append(config, &xml.text);
    }
}
