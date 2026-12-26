use std::path::{Path, PathBuf};

use crate::classpath::Entry;
use crate::symbols::ModuleInfo;

#[derive(Clone, Debug, Default)]
pub struct ModuleOptions {
    pub module_path: Vec<PathBuf>,
    pub upgrade_module_path: Vec<PathBuf>,
    pub no_system: bool,
    pub source_modules: Vec<SourceModule>,
    pub add_modules: Vec<String>,
    pub limit_modules: Vec<String>,
    pub add_exports: Vec<AddExports>,
    pub add_reads: Vec<AddReads>,
    pub patch: Vec<(String, Vec<PathBuf>)>,
    pub patch_module_infos: Vec<(String, PathBuf)>,
    pub patch_roots: Vec<String>,
    pub patch_output: Option<PathBuf>,
    pub unnamed_root: bool,
}

#[derive(Clone, Debug)]
pub struct SourceModule {
    pub name: String,
    pub info: ModuleInfo,
    pub source_dirs: Vec<PathBuf>,
    pub packages: Vec<String>,
    pub root: bool,
    pub output: Option<PathBuf>,
    pub info_from_class: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddExports {
    pub module: String,
    pub package: String,
    pub targets: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddReads {
    pub module: String,
    pub targets: Vec<String>,
}

pub const ALL_UNNAMED: &str = "ALL-UNNAMED";
pub const ALL_SYSTEM: &str = "ALL-SYSTEM";
pub const ALL_MODULE_PATH: &str = "ALL-MODULE-PATH";
pub const ALL_DEFAULT: &str = "ALL-DEFAULT";

pub(crate) enum Found {
    Explicit { info: ModuleInfo, entry: Entry },
    Automatic { name: String, entry: Entry },
}

impl Found {
    pub(crate) fn name(&self) -> &str {
        match self {
            Found::Explicit { info, .. } => info.name.as_str(),
            Found::Automatic { name, .. } => name,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModulePathError {
    Unnamed(PathBuf),
    Unreadable(PathBuf),
}

pub(crate) fn is_jmod(path: &Path, ecj: bool) -> bool {
    path.extension()
        .is_some_and(|e| e == "jmod" || ecj && e.eq_ignore_ascii_case("jmod"))
}

fn module_info_of(entry: &Entry) -> Option<ModuleInfo> {
    let bytes = entry.read("module-info").ok()??;
    crate::reader::read_module_info(&bytes).ok()
}

const KEYWORDS: &[&str] = &[
    "abstract",
    "assert",
    "boolean",
    "break",
    "byte",
    "case",
    "catch",
    "char",
    "class",
    "const",
    "continue",
    "default",
    "do",
    "double",
    "else",
    "enum",
    "extends",
    "final",
    "finally",
    "float",
    "for",
    "goto",
    "if",
    "implements",
    "import",
    "instanceof",
    "int",
    "interface",
    "long",
    "native",
    "new",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "short",
    "static",
    "strictfp",
    "super",
    "switch",
    "synchronized",
    "this",
    "throw",
    "throws",
    "transient",
    "try",
    "void",
    "volatile",
    "while",
    "true",
    "false",
    "null",
    "_",
];

pub fn is_module_name(name: &str) -> bool {
    name.split('.').all(|id| {
        let mut chars = id.chars();
        chars
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '_' || c == '$')
            && chars.all(|c| c.is_alphanumeric() || c == '_' || c == '$')
            && !KEYWORDS.contains(&id)
    })
}

fn has_jmod_magic(path: &Path) -> bool {
    let mut magic = [0u8; 4];
    std::fs::File::open(path)
        .and_then(|mut file| std::io::Read::read_exact(&mut file, &mut magic))
        .is_ok_and(|()| magic.starts_with(b"JM") && (magic[2] as i8, magic[3] as i8) <= (1, 0))
}

fn open_jmod(path: &Path, ecj: bool, errors: &mut Vec<ModulePathError>) -> Option<Found> {
    let entry = match ecj || has_jmod_magic(path) {
        true => Entry::open_jmod(path).ok(),
        false => None,
    };
    let found = entry.and_then(|entry| {
        let info = module_info_of(&entry)?;
        Some(Found::Explicit { info, entry })
    });
    if found.is_none() && path.exists() {
        errors.push(ModulePathError::Unreadable(path.to_path_buf()));
    }
    found
}

fn open_module(
    path: &Path,
    release: Option<u32>,
    ecj: bool,
    errors: &mut Vec<ModulePathError>,
) -> Option<Found> {
    if is_jmod(path, ecj) && !path.is_dir() {
        return open_jmod(path, ecj, errors);
    }
    let entry = Entry::open(path, release).ok()??;
    if let Some(info) = module_info_of(&entry) {
        return Some(Found::Explicit { info, entry });
    }
    match &entry {
        Entry::Jar(jar) => {
            let name = match jar.automatic_module_name() {
                Some(name) if is_module_name(&name) => Some(name),
                Some(_) => None,
                None => automatic_name(path),
            };
            let Some(name) = name else {
                errors.push(ModulePathError::Unnamed(path.to_path_buf()));
                return None;
            };
            Some(Found::Automatic { name, entry })
        }
        Entry::Directory(_) => None,
    }
}

pub(crate) fn scan_module_path(
    paths: &[PathBuf],
    release: Option<u32>,
    ecj: bool,
    errors: &mut Vec<ModulePathError>,
) -> Vec<Found> {
    use rayon::prelude::*;
    let mut candidates: Vec<PathBuf> = Vec::new();
    for path in paths {
        if path.is_dir() && crate::classpath::exact_file(path, "module-info.class").is_none() {
            let Ok(children) = std::fs::read_dir(path) else {
                continue;
            };
            let mut children: Vec<PathBuf> = children.flatten().map(|e| e.path()).collect();
            children.sort();
            candidates.extend(children.into_iter().filter(|child| {
                let is_jar = child.extension().is_some_and(|e| e == "jar");
                ((is_jar || is_jmod(child, ecj)) && child.is_file())
                    || crate::classpath::exact_file(child, "module-info.class").is_some()
            }));
            continue;
        }
        candidates.push(path.clone());
    }
    let opened: Vec<(Option<Found>, Vec<ModulePathError>)> = candidates
        .par_iter()
        .map(|path| {
            let mut failed = Vec::new();
            (open_module(path, release, ecj, &mut failed), failed)
        })
        .collect();
    let mut out: Vec<Found> = Vec::new();
    for (found, failed) in opened {
        errors.extend(failed);
        if let Some(found) = found
            && !out.iter().any(|f| f.name() == found.name())
        {
            out.push(found);
        }
    }
    out
}

pub fn automatic_name(path: &Path) -> Option<String> {
    let file = path.file_name()?.to_str()?;
    let mut name = file.strip_suffix(".jar").unwrap_or(file).to_string();
    let bytes = name.as_bytes();
    let mut cut = None;
    for i in 0..bytes.len() {
        if bytes[i] != b'-' {
            continue;
        }
        let digits = bytes[i + 1..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        let after = bytes.get(i + 1 + digits);
        if digits > 0 && after.is_none_or(|&b| b == b'.') {
            cut = Some(i);
            break;
        }
    }
    if let Some(i) = cut {
        name.truncate(i);
    }
    let mut cleaned = String::with_capacity(name.len());
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            cleaned.push(c);
        } else if !cleaned.ends_with('.') {
            cleaned.push('.');
        }
    }
    let cleaned = cleaned.trim_matches('.').to_string();
    (!cleaned.is_empty()).then_some(cleaned)
}

pub fn parse_add_exports(value: &str) -> Option<AddExports> {
    let (source, targets) = value.split_once('=')?;
    let (module, package) = source.split_once('/')?;
    let targets: Vec<String> = targets
        .split(',')
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect();
    if module.is_empty() || package.is_empty() || targets.is_empty() {
        return None;
    }
    Some(AddExports {
        module: module.to_string(),
        package: package.replace('.', "/"),
        targets,
    })
}

pub fn read_module_info(bytes: &[u8]) -> std::result::Result<ModuleInfo, String> {
    crate::reader::read_module_info(bytes).map_err(|e| e.message)
}

pub fn parse_add_reads(value: &str) -> Option<AddReads> {
    let (module, targets) = value.split_once('=')?;
    let targets: Vec<String> = targets
        .split(',')
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect();
    if module.is_empty() || targets.is_empty() {
        return None;
    }
    Some(AddReads {
        module: module.to_string(),
        targets,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_names() {
        let name = |s: &str| automatic_name(Path::new(s));
        assert_eq!(name("foo-bar-1.2.3.jar").as_deref(), Some("foo.bar"));
        assert_eq!(name("commons_lang3.jar").as_deref(), Some("commons.lang3"));
        assert_eq!(name("a..b--c.jar").as_deref(), Some("a.b.c"));
        assert_eq!(name("guava-33.0-jre.jar").as_deref(), Some("guava"));
    }

    #[test]
    fn option_values() {
        assert_eq!(
            parse_add_exports("java.base/jdk.internal.misc=ALL-UNNAMED,m"),
            Some(AddExports {
                module: "java.base".into(),
                package: "jdk/internal/misc".into(),
                targets: vec!["ALL-UNNAMED".into(), "m".into()],
            })
        );
        assert_eq!(parse_add_exports("java.base=x"), None);
        assert_eq!(
            parse_add_reads("m=n,,o"),
            Some(AddReads {
                module: "m".into(),
                targets: vec!["n".into(), "o".into()],
            })
        );
    }
}
