use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Fixture {
    pub name: String,
    pub dir: PathBuf,
    pub sources: Vec<PathBuf>,
    pub options: Vec<String>,
    pub main: Option<String>,
    pub program_args: Vec<String>,
    pub min_jdk: Option<u32>,
    pub max_jdk: Option<u32>,
    pub exact_stderr: bool,
}

fn read_tokens(path: &Path) -> Vec<String> {
    std::fs::read_to_string(path)
        .map(|text| text.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default()
}

fn read_options(path: &Path) -> Vec<String> {
    let separator = if cfg!(windows) { ";" } else { ":" };
    read_tokens(path)
        .into_iter()
        .map(|option| option.replace("{pathsep}", separator))
        .collect()
}

fn collect_java(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_java(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "java") {
            out.push(path);
        }
    }
}

impl Fixture {
    pub fn load(root: &Path, dir: &Path) -> Option<Fixture> {
        let mut sources = Vec::new();
        collect_java(&dir.join("src"), &mut sources);
        if sources.is_empty() {
            return None;
        }
        sources.sort();
        let name = dir
            .strip_prefix(root)
            .unwrap_or(dir)
            .to_string_lossy()
            .replace('\\', "/");
        let main = read_tokens(&dir.join("main")).into_iter().next();
        Some(Fixture {
            name,
            dir: dir.to_path_buf(),
            sources,
            options: read_options(&dir.join("options")),
            main,
            program_args: read_tokens(&dir.join("args")),
            min_jdk: read_tokens(&dir.join("min-jdk"))
                .first()
                .and_then(|t| t.parse().ok()),
            max_jdk: read_tokens(&dir.join("max-jdk"))
                .first()
                .and_then(|t| t.parse().ok()),
            exact_stderr: dir.join("exact-stderr").is_file(),
        })
    }

    pub fn supports(&self, feature: u32) -> bool {
        self.min_jdk.is_none_or(|min| feature >= min)
            && self.max_jdk.is_none_or(|max| feature <= max)
    }

    pub fn discover(root: &Path) -> Vec<Fixture> {
        let root = std::path::absolute(root).unwrap_or_else(|_| root.to_path_buf());
        let root = root.as_path();
        let mut fixtures = Vec::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            if let Some(fixture) = Fixture::load(root, &dir) {
                fixtures.push(fixture);
                continue;
            }
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                if entry.path().is_dir() {
                    stack.push(entry.path());
                }
            }
        }
        fixtures.sort_by(|a, b| a.name.cmp(&b.name));
        fixtures
    }
}
