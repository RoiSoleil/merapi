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

#[derive(Clone, Debug, PartialEq, Eq)]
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
    std::fs::create_dir_all(out_dir)?;
    let mut command = compiler.command();
    command
        .current_dir(&fixture.dir)
        .arg("-d")
        .arg(out_dir)
        .args(&fixture.options)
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
    let output = Command::new(jdk.java())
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
        let output = Command::new(jdk.javap())
            .arg("-p")
            .arg("-s")
            .arg("-constants")
            .arg(classes.join(&file))
            .output()?;
        let text = String::from_utf8_lossy(&output.stdout);
        let shape: String = text
            .lines()
            .filter(|line| !line.starts_with("Compiled from"))
            .map(|line| format!("{line}\n"))
            .collect();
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
    let output = Command::new(jdk.javap())
        .arg("-v")
        .arg("-p")
        .args(files.iter().map(|f| classes.join(f)))
        .output()?;
    let text = String::from_utf8_lossy(&output.stdout);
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

pub const LAMBDA_NAMING_JDK: u32 = 27;

pub fn normalize_lambda_members(shape: &str) -> String {
    let mut out = String::new();
    let mut skip_descriptor = false;
    for line in shape.lines() {
        if skip_descriptor && line.trim_start().starts_with("descriptor:") {
            skip_descriptor = false;
            continue;
        }
        skip_descriptor = false;
        if line.trim().is_empty() {
            continue;
        }
        if line.contains("lambda$") || line.contains("$deserializeLambda$") {
            skip_descriptor = true;
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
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

pub fn compare(
    oracle_jdk: &Jdk,
    oracle: &Compiler,
    candidate: &Compiler,
    fixture: &Fixture,
    work: &Path,
) -> std::io::Result<Comparison> {
    let oracle_out = work.join("oracle");
    let candidate_out = work.join("candidate");
    let expected = compile(oracle, fixture, &oracle_out)?;
    let actual = compile(candidate, fixture, &candidate_out)?;
    let mut comparison = Comparison {
        oracle_time: expected.elapsed,
        candidate_time: actual.elapsed,
        ..Comparison::default()
    };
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
    let mut expected_shapes = class_shapes(oracle_jdk, &oracle_out)?;
    let mut actual_shapes = class_shapes(oracle_jdk, &candidate_out)?;
    if oracle_jdk.feature < LAMBDA_NAMING_JDK {
        for shapes in [&mut expected_shapes, &mut actual_shapes] {
            for shape in shapes.values_mut() {
                *shape = normalize_lambda_members(shape);
            }
        }
    }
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
    let expected_annotations = class_annotations(oracle_jdk, &oracle_out)?;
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
    let expected_run = run(oracle_jdk, &oracle_out, fixture)?;
    let actual_run = run(oracle_jdk, &candidate_out, fixture)?;
    if expected_run != actual_run {
        comparison.mismatches.push(format!(
            "runtime differs\n--- expected\n{expected_run:?}\n--- actual\n{actual_run:?}"
        ));
    }
    Ok(comparison)
}
