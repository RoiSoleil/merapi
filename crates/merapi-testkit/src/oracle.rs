use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use crate::fixture::Fixture;
use crate::jdk::Jdk;

#[derive(Clone, Debug)]
pub enum Compiler {
    Javac(Jdk),
    Merapi { exe: PathBuf, mode: &'static str },
    Ecj { jar: PathBuf, jdk: Jdk },
}

impl Compiler {
    pub fn name(&self) -> String {
        match self {
            Compiler::Javac(jdk) => format!("javac {}", jdk.version),
            Compiler::Merapi { mode, .. } => format!("merapi --mode={mode}"),
            Compiler::Ecj { .. } => "ecj".to_string(),
        }
    }

    pub fn command(&self) -> Command {
        match self {
            Compiler::Javac(jdk) => Command::new(jdk.javac()),
            Compiler::Merapi { exe, mode } => {
                let mut command = Command::new(exe);
                command.arg(format!("--mode={mode}"));
                if let Some(jdk) = crate::jdk::latest() {
                    command.env("JAVA_HOME", jdk.home);
                }
                command
            }
            Compiler::Ecj { jar, jdk } => {
                let mut command = Command::new(jdk.java());
                command.arg("-XX:-UsePerfData");
                command.arg("-jar").arg(jar);
                command
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct CompileOutcome {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
    pub elapsed: Duration,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RunOutcome {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

pub fn compile(
    compiler: &Compiler,
    fixture: &Fixture,
    out_dir: &Path,
) -> std::io::Result<CompileOutcome> {
    compile_with(compiler, fixture, out_dir, &[])
}

pub fn compile_with(
    compiler: &Compiler,
    fixture: &Fixture,
    out_dir: &Path,
    extra: &[&str],
) -> std::io::Result<CompileOutcome> {
    std::fs::create_dir_all(out_dir)?;
    let mut command = compiler.command();
    command
        .current_dir(&fixture.dir)
        .args(extra)
        .arg("-d")
        .arg(out_dir)
        .args(crate::processors::expand(&fixture.options))
        .args(&fixture.sources);
    let start = Instant::now();
    let output = command.output()?;
    Ok(CompileOutcome {
        success: output.status.success(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        elapsed: start.elapsed(),
    })
}

pub fn run(jdk: &Jdk, classes: &Path, fixture: &Fixture) -> std::io::Result<Option<RunOutcome>> {
    let Some(main) = &fixture.main else {
        return Ok(None);
    };
    let mut command = Command::new(jdk.java());
    command.arg("-XX:-UsePerfData");
    if fixture.options.iter().any(|o| o == "--enable-preview") {
        command.arg("--enable-preview");
    }
    let output = command
        .current_dir(&fixture.dir)
        .arg("-Xshare:auto")
        .arg("-Xverify:all")
        .arg("-cp")
        .arg(classes)
        .arg(main)
        .args(&fixture.program_args)
        .output()?;
    Ok(Some(RunOutcome {
        code: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }))
}

fn class_files(dir: &Path, base: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            class_files(&path, base, out);
        } else if path.extension().is_some_and(|ext| ext == "class") {
            out.push(path.strip_prefix(base).unwrap_or(&path).to_path_buf());
        }
    }
}

pub fn class_shapes(jdk: &Jdk, classes: &Path) -> std::io::Result<BTreeMap<String, String>> {
    let mut files = Vec::new();
    class_files(classes, classes, &mut files);
    files.sort();
    let mut shapes = BTreeMap::new();
    for file in files {
        let output = crate::toolserver::run(
            jdk,
            "javap",
            &[
                "-p".to_string(),
                "-s".to_string(),
                "-constants".to_string(),
                classes.join(&file).to_string_lossy().into_owned(),
            ],
        )?;
        let text = output.stdout;
        let mut shape: String = std::fs::read(classes.join(&file))
            .ok()
            .and_then(|bytes| bytes.get(4..6).map(|m| u16::from_be_bytes([m[0], m[1]])))
            .filter(|minor| *minor != 0)
            .map(|minor| format!("minor version: {minor}\n"))
            .unwrap_or_default();
        shape.extend(
            text.lines()
                .filter(|line| !line.starts_with("Compiled from"))
                .map(|line| format!("{line}\n")),
        );
        shapes.insert(file.to_string_lossy().replace('\\', "/"), shape);
    }
    Ok(shapes)
}

const ANNOTATION_ATTRIBUTES: &[&str] = &[
    "RuntimeVisibleAnnotations:",
    "RuntimeInvisibleAnnotations:",
    "RuntimeVisibleParameterAnnotations:",
    "RuntimeInvisibleParameterAnnotations:",
    "RuntimeVisibleTypeAnnotations:",
    "RuntimeInvisibleTypeAnnotations:",
    "AnnotationDefault:",
];

fn is_pool_reference(line: &str) -> bool {
    let rest = line.trim_start_matches(|c: char| c.is_ascii_digit());
    line.starts_with('#') || (rest.len() < line.len() && rest.starts_with(": #"))
}

fn strip_pool_indices(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '#' {
            while chars.peek().is_some_and(|d| d.is_ascii_digit()) {
                chars.next();
            }
        } else {
            out.push(c);
        }
    }
    out
}

pub fn annotation_lines(javap_verbose: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut member = String::from("<class>");
    let mut attribute: Option<(String, usize)> = None;
    for line in javap_verbose.lines() {
        let stripped = line.trim();
        let indent = line.len() - line.trim_start().len();
        if indent == 2 && stripped.ends_with(';') && !stripped.starts_with('#') {
            member = stripped.to_string();
            attribute = None;
            continue;
        }
        if let Some((name, at)) = &attribute {
            if indent > *at && !stripped.is_empty() {
                if !is_pool_reference(stripped) {
                    let text = if stripped.starts_with("default_value:") {
                        strip_pool_indices(stripped)
                    } else {
                        stripped.to_string()
                    };
                    out.push(format!("{member} | {name} {text}"));
                }
                continue;
            }
            attribute = None;
        }
        if ANNOTATION_ATTRIBUTES.contains(&stripped) {
            if indent == 0 {
                member = String::from("<class>");
            }
            attribute = Some((stripped.to_string(), indent));
            out.push(format!("{member} | {stripped}"));
        }
    }
    out.sort();
    out
}

pub fn class_annotations(jdk: &Jdk, classes: &Path) -> std::io::Result<BTreeMap<String, String>> {
    let mut files = Vec::new();
    class_files(classes, classes, &mut files);
    files.sort();
    let mut out = BTreeMap::new();
    if files.is_empty() {
        return Ok(out);
    }
    let mut args = vec!["-v".to_string(), "-p".to_string()];
    args.extend(
        files
            .iter()
            .map(|f| classes.join(f).to_string_lossy().into_owned()),
    );
    let text = crate::toolserver::run(jdk, "javap", &args)?.stdout;
    let mut sections: Vec<String> = Vec::new();
    for line in text.lines() {
        if line.starts_with("Classfile ") {
            sections.push(String::new());
        } else if let Some(current) = sections.last_mut() {
            current.push_str(line);
            current.push('\n');
        }
    }
    for (file, section) in files.iter().zip(sections) {
        let lines = annotation_lines(&section);
        if !lines.is_empty() {
            out.insert(file.to_string_lossy().replace('\\', "/"), lines.join("\n"));
        }
    }
    Ok(out)
}

pub fn javac_problems(stderr: &str) -> Vec<(String, u32, String)> {
    let mut problems = Vec::new();
    for line in stderr.lines() {
        for kind in ["error", "warning"] {
            let marker = format!(": {kind}: ");
            let Some(at) = line.find(&marker) else {
                continue;
            };
            let Some((path, number)) = line[..at].rsplit_once(':') else {
                continue;
            };
            let Ok(number) = number.parse::<u32>() else {
                continue;
            };
            let file = Path::new(path)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            problems.push((file, number, kind.to_string()));
        }
        if let Some(message) = line.strip_prefix("error: ") {
            problems.push((String::new(), 0, format!("error: {message}")));
        }
    }
    problems
}

#[derive(Clone, Debug, Default)]
pub struct Comparison {
    pub mismatches: Vec<String>,
    pub oracle_time: Duration,
    pub candidate_time: Duration,
}

impl Comparison {
    pub fn passed(&self) -> bool {
        self.mismatches.is_empty()
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct OracleResult {
    success: bool,
    stderr: String,
    shapes: BTreeMap<String, String>,
    annotations: BTreeMap<String, String>,
    run: Option<RunOutcome>,
}

const CACHE_FORMAT: u32 = 2;

fn hash_tree(dir: &Path, base: &Path, hasher: &mut impl std::hash::Hasher) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            hash_tree(&path, base, hasher);
        } else if let Ok(bytes) = std::fs::read(&path) {
            std::hash::Hash::hash(&path.strip_prefix(base).unwrap_or(&path), hasher);
            std::hash::Hash::hash(&bytes, hasher);
        }
    }
}

fn cache_key(oracle_jdk: &Jdk, oracle: &Compiler, fixture: &Fixture) -> String {
    let mut hasher = std::hash::DefaultHasher::new();
    std::hash::Hash::hash(&CACHE_FORMAT, &mut hasher);
    std::hash::Hash::hash(&oracle_jdk.home, &mut hasher);
    std::hash::Hash::hash(&oracle_jdk.version, &mut hasher);
    std::hash::Hash::hash(&oracle.name(), &mut hasher);
    std::hash::Hash::hash(&fixture.dir, &mut hasher);
    hash_tree(&fixture.dir, &fixture.dir, &mut hasher);
    if fixture
        .options
        .iter()
        .any(|o| o.contains(crate::processors::PLACEHOLDER))
    {
        let root = crate::processors::root();
        hash_tree(&root, &root, &mut hasher);
    }
    format!("{:016x}", std::hash::Hasher::finish(&hasher))
}

fn oracle_result(
    oracle_jdk: &Jdk,
    oracle: &Compiler,
    fixture: &Fixture,
    work: &Path,
    cache: Option<&Path>,
) -> std::io::Result<(OracleResult, Duration)> {
    let cached =
        cache.map(|dir| dir.join(format!("{}.json", cache_key(oracle_jdk, oracle, fixture))));
    if let Some(path) = &cached
        && let Ok(text) = std::fs::read_to_string(path)
        && let Ok(result) = serde_json::from_str::<OracleResult>(&text)
    {
        return Ok((result, Duration::ZERO));
    }
    let out = work.join("oracle");
    let compiled = compile(oracle, fixture, &out)?;
    let mut result = OracleResult {
        success: compiled.success,
        stderr: compiled.stderr,
        shapes: BTreeMap::new(),
        annotations: BTreeMap::new(),
        run: None,
    };
    if result.success {
        result.shapes = class_shapes(oracle_jdk, &out)?;
        result.annotations = class_annotations(oracle_jdk, &out)?;
        result.run = run(oracle_jdk, &out, fixture)?;
    }
    if let Some(path) = &cached {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        std::fs::write(
            &temp,
            serde_json::to_string(&result).map_err(std::io::Error::other)?,
        )?;
        std::fs::rename(&temp, path)?;
    }
    Ok((result, compiled.elapsed))
}

fn is_count_line(line: &str) -> bool {
    line.split_once(' ').is_some_and(|(count, noun)| {
        count.parse::<u32>().is_ok() && matches!(noun, "error" | "errors" | "warning" | "warnings")
    })
}

fn starts_plain_message(line: &str) -> bool {
    ["error: ", "warning: ", "Note: ", "WARNING: "]
        .iter()
        .any(|prefix| line.starts_with(prefix))
        || line.split_once(": ").is_some_and(|(position, rest)| {
            position
                .rsplit_once(':')
                .is_some_and(|(_, line)| line.parse::<u32>().is_ok())
                && (rest.starts_with("error: ") || rest.starts_with("warning: "))
        })
}

pub fn raw_diagnostic_lines(stderr: &str) -> Vec<String> {
    let mut diagnostics: Vec<String> = Vec::new();
    let mut open = false;
    for line in stderr.lines() {
        if line.starts_with("- compiler.") || line.contains(": compiler.") {
            diagnostics.push(line.to_string());
            open = true;
        } else if is_count_line(line) || starts_plain_message(line) {
            open = false;
        } else if open && let Some(last) = diagnostics.last_mut() {
            last.push('\n');
            last.push_str(line);
        }
    }
    diagnostics.sort();
    diagnostics
}

pub fn compare_raw(
    oracle_jdk: &Jdk,
    oracle: &Compiler,
    candidate: &Compiler,
    fixture: &Fixture,
    work: &Path,
    cache: Option<&Path>,
) -> std::io::Result<Comparison> {
    let cached = cache.map(|dir| {
        let key = cache_key(oracle_jdk, oracle, fixture);
        dir.join(format!("{key}.raw.txt"))
    });
    let (expected, oracle_time) = match cached
        .as_ref()
        .and_then(|path| std::fs::read_to_string(path).ok())
    {
        Some(text) => (text, Duration::ZERO),
        None => {
            let compiled = compile_with(
                oracle,
                fixture,
                &work.join("oracle"),
                &["-XDrawDiagnostics"],
            )?;
            if let Some(path) = &cached {
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let temp = path.with_extension(format!("{}.tmp", std::process::id()));
                std::fs::write(&temp, &compiled.stderr)?;
                std::fs::rename(&temp, path)?;
            }
            (compiled.stderr, compiled.elapsed)
        }
    };
    let actual = compile_with(
        candidate,
        fixture,
        &work.join("candidate"),
        &["-XDrawDiagnostics"],
    )?;
    let mut comparison = Comparison {
        oracle_time,
        candidate_time: actual.elapsed,
        ..Comparison::default()
    };
    let same = if fixture.exact_stderr {
        expected == actual.stderr
    } else {
        raw_diagnostic_lines(&expected) == raw_diagnostic_lines(&actual.stderr)
    };
    if !same {
        comparison.mismatches.push(format!(
            "raw diagnostics differ\n--- {} stderr\n{}--- {} stderr\n{}",
            oracle.name(),
            expected,
            candidate.name(),
            actual.stderr
        ));
    }
    Ok(comparison)
}

pub fn compare(
    oracle_jdk: &Jdk,
    oracle: &Compiler,
    candidate: &Compiler,
    fixture: &Fixture,
    work: &Path,
) -> std::io::Result<Comparison> {
    compare_cached(oracle_jdk, oracle, candidate, fixture, work, None)
}

pub fn compare_cached(
    oracle_jdk: &Jdk,
    oracle: &Compiler,
    candidate: &Compiler,
    fixture: &Fixture,
    work: &Path,
    cache: Option<&Path>,
) -> std::io::Result<Comparison> {
    let candidate_out = work.join("candidate");
    let (expected, oracle_time) = oracle_result(oracle_jdk, oracle, fixture, work, cache)?;
    let actual = compile(candidate, fixture, &candidate_out)?;
    let mut comparison = Comparison {
        oracle_time,
        candidate_time: actual.elapsed,
        ..Comparison::default()
    };
    if fixture.exact_stderr && expected.stderr != actual.stderr {
        comparison.mismatches.push(format!(
            "stderr differs\n--- {} stderr\n{}--- {} stderr\n{}",
            oracle.name(),
            expected.stderr,
            candidate.name(),
            actual.stderr
        ));
    }
    if expected.success != actual.success {
        comparison.mismatches.push(format!(
            "{} {}, {} {}\n--- {} stderr\n{}--- {} stderr\n{}",
            oracle.name(),
            if expected.success {
                "accepts"
            } else {
                "rejects"
            },
            candidate.name(),
            if actual.success { "accepts" } else { "rejects" },
            oracle.name(),
            expected.stderr,
            candidate.name(),
            actual.stderr
        ));
        return Ok(comparison);
    }
    if !expected.success {
        let expected_problems = javac_problems(&expected.stderr);
        let actual_problems = javac_problems(&actual.stderr);
        if expected_problems != actual_problems {
            comparison.mismatches.push(format!(
                "problems differ\n--- expected {expected_problems:?}\n{}--- actual {actual_problems:?}\n{}",
                expected.stderr, actual.stderr
            ));
        }
        return Ok(comparison);
    }
    let expected_shapes = expected.shapes.clone();
    let actual_shapes = class_shapes(oracle_jdk, &candidate_out)?;
    let names = |shapes: &BTreeMap<String, String>| shapes.keys().cloned().collect::<Vec<_>>();
    if names(&expected_shapes) != names(&actual_shapes) {
        comparison.mismatches.push(format!(
            "class files differ: expected {:?}, got {:?}",
            names(&expected_shapes),
            names(&actual_shapes)
        ));
    } else {
        for (file, shape) in &expected_shapes {
            if actual_shapes.get(file) != Some(shape) {
                comparison.mismatches.push(format!(
                    "shape of {file} differs\n--- expected\n{shape}--- actual\n{}",
                    actual_shapes.get(file).cloned().unwrap_or_default()
                ));
            }
        }
    }
    let expected_annotations = expected.annotations.clone();
    let actual_annotations = class_annotations(oracle_jdk, &candidate_out)?;
    if expected_annotations != actual_annotations {
        for (file, expected) in &expected_annotations {
            let actual = actual_annotations.get(file).cloned().unwrap_or_default();
            if &actual != expected {
                comparison.mismatches.push(format!(
                    "annotations of {file} differ\n--- expected\n{expected}\n--- actual\n{actual}"
                ));
            }
        }
        for file in actual_annotations.keys() {
            if !expected_annotations.contains_key(file) {
                comparison
                    .mismatches
                    .push(format!("unexpected annotations in {file}"));
            }
        }
    }
    let expected_run = expected.run.clone();
    let actual_run = run(oracle_jdk, &candidate_out, fixture)?;
    if expected_run != actual_run {
        comparison.mismatches.push(format!(
            "runtime differs\n--- expected\n{expected_run:?}\n--- actual\n{actual_run:?}"
        ));
    }
    Ok(comparison)
}
