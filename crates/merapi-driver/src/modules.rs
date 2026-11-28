use std::path::{Path, PathBuf};

use merapi_check::ParsedFile;
use merapi_diag::{Diagnostic, messages};
use merapi_model::{ModuleInfo, ModuleOptions, SourceModule};
use merapi_span::{Span, Symbol, TextRange};
use merapi_syntax::ast::{self, AstNode};

use crate::options::Options;

pub struct Setup {
    pub options: ModuleOptions,
    pub file_modules: Vec<Option<String>>,
    pub multi: bool,
    pub diagnostics: Vec<Diagnostic>,
}

enum Spec {
    Pattern { prefix: PathBuf, suffix: PathBuf },
    Module { name: String, dirs: Vec<PathBuf> },
}

fn parse_specs(values: &[String]) -> Vec<Spec> {
    let mut out = Vec::new();
    for value in values {
        if let Some((name, paths)) = value.split_once('=')
            && !name.contains(['/', '\\', '*'])
        {
            out.push(Spec::Module {
                name: name.to_string(),
                dirs: std::env::split_paths(paths).collect(),
            });
            continue;
        }
        for path in std::env::split_paths(value) {
            let text = path.to_string_lossy().into_owned();
            match text.split_once('*') {
                Some((before, after)) => out.push(Spec::Pattern {
                    prefix: PathBuf::from(before.trim_end_matches(['/', '\\'])),
                    suffix: PathBuf::from(after.trim_start_matches(['/', '\\'])),
                }),
                None => out.push(Spec::Pattern {
                    prefix: path,
                    suffix: PathBuf::new(),
                }),
            }
        }
    }
    out
}

fn absolute(path: &Path) -> PathBuf {
    std::fs::canonicalize(path)
        .or_else(|_| std::path::absolute(path))
        .unwrap_or_else(|_| path.to_path_buf())
}

fn module_dirs(specs: &[Spec]) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    for spec in specs {
        match spec {
            Spec::Module { name, dirs } => {
                for d in dirs {
                    out.push((name.clone(), d.clone()));
                }
            }
            Spec::Pattern { prefix, suffix } => {
                let base = if prefix.as_os_str().is_empty() {
                    PathBuf::from(".")
                } else {
                    prefix.clone()
                };
                let Ok(entries) = std::fs::read_dir(&base) else {
                    continue;
                };
                let mut names: Vec<String> = entries
                    .flatten()
                    .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                    .filter_map(|e| e.file_name().into_string().ok())
                    .collect();
                names.sort();
                for name in names {
                    let dir = base.join(&name).join(suffix);
                    if dir.is_dir() && !out.iter().any(|(n, _)| *n == name) {
                        out.push((name, dir));
                    }
                }
            }
        }
    }
    out
}

fn parse_module_info(path: &Path) -> Option<ModuleInfo> {
    let text = std::fs::read_to_string(path).ok()?;
    let parse = merapi_syntax::parse_with(&text, merapi_syntax::ParseOptions::for_path(path));
    let (green, _, _) = parse.into_parts();
    let root = ast::CompilationUnit::cast_root(merapi_syntax::SyntaxNode::new_root(green));
    merapi_check::modules::module_info_from_syntax(&root)
}

fn is_module_info(unit: &ParsedFile) -> bool {
    unit.path
        .file_name()
        .is_some_and(|n| n == "module-info.java")
}

fn root(unit: &ParsedFile) -> ast::CompilationUnit {
    ast::CompilationUnit::cast_root(merapi_syntax::SyntaxNode::new_root(unit.green.clone()))
}

fn package_of(unit: &ParsedFile) -> Option<String> {
    let root = root(unit);
    let name = root.package()?.name()?;
    Some(
        name.segments()
            .map(|t| ast::token_name(&t).to_string())
            .collect::<Vec<_>>()
            .join("/"),
    )
}

fn first_token_span(unit: &ParsedFile) -> Span {
    let root = root(unit);
    let start = root
        .syntax()
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .find(|t| !t.kind().is_trivia())
        .map(|t| t.text_range().start())
        .unwrap_or_default();
    Span::new(unit.file, TextRange::empty(start))
}

pub fn setup(options: &Options, units: &[ParsedFile], explicit: usize) -> Setup {
    let m = &options.modules;
    let mut out = ModuleOptions {
        module_path: m.module_path.clone().unwrap_or_default(),
        add_modules: m.add_modules.clone(),
        limit_modules: m.limit_modules.clone(),
        add_exports: m
            .add_exports
            .iter()
            .filter_map(|v| merapi_model::parse_add_exports(v))
            .collect(),
        add_reads: m
            .add_reads
            .iter()
            .filter_map(|v| merapi_model::parse_add_reads(v))
            .collect(),
        patch: m
            .patch_module
            .iter()
            .filter_map(|v| {
                let (name, paths) = v.split_once('=')?;
                Some((name.to_string(), std::env::split_paths(paths).collect()))
            })
            .collect(),
        ..ModuleOptions::default()
    };
    let mut diagnostics = Vec::new();
    let mut file_modules: Vec<Option<String>> = vec![None; units.len()];
    let version = options.module_version.as_deref().map(Symbol::intern);
    let patch_dirs: Vec<(String, PathBuf)> = out
        .patch
        .iter()
        .flat_map(|(name, dirs)| dirs.iter().map(move |d| (name.clone(), absolute(d))))
        .collect();
    let multi = !m.module_source_path.is_empty();
    if multi {
        let dirs = module_dirs(&parse_specs(&m.module_source_path));
        let absolute_dirs: Vec<(String, PathBuf)> =
            dirs.iter().map(|(n, d)| (n.clone(), absolute(d))).collect();
        let mut roots: Vec<String> = Vec::new();
        for (i, unit) in units.iter().enumerate() {
            let path = absolute(&unit.path);
            let found = absolute_dirs
                .iter()
                .filter(|(_, d)| path.starts_with(d))
                .max_by_key(|(_, d)| d.components().count());
            match found {
                Some((name, _)) => {
                    file_modules[i] = Some(name.clone());
                    if i < explicit && !roots.contains(name) {
                        roots.push(name.clone());
                    }
                }
                None => diagnostics.push(
                    Diagnostic::error(merapi_check::messages::NOT_IN_MODULE_ON_MODULE_SOURCE_PATH)
                        .at(first_token_span(unit)),
                ),
            }
        }
        let mut seen: Vec<String> = Vec::new();
        for (name, dir) in &dirs {
            if seen.contains(name) {
                continue;
            }
            let info = units
                .iter()
                .enumerate()
                .find(|(i, u)| file_modules[*i].as_deref() == Some(name) && is_module_info(u))
                .and_then(|(_, u)| merapi_check::modules::module_info_from_syntax(&root(u)))
                .or_else(|| parse_module_info(&dir.join("module-info.java")));
            let Some(mut info) = info else {
                continue;
            };
            seen.push(name.clone());
            let is_root = roots.contains(name);
            if is_root {
                info.version = version;
            }
            let source_dirs: Vec<PathBuf> = dirs
                .iter()
                .filter(|(n, _)| n == name)
                .map(|(_, d)| d.clone())
                .collect();
            let packages = units
                .iter()
                .enumerate()
                .filter(|(i, _)| file_modules[*i].as_deref() == Some(name))
                .filter_map(|(_, u)| package_of(u))
                .collect();
            out.source_modules.push(SourceModule {
                name: name.clone(),
                info,
                source_dirs,
                packages,
                root: is_root,
            });
        }
        return Setup {
            options: out,
            file_modules,
            multi,
            diagnostics,
        };
    }
    let declared: Vec<usize> = units
        .iter()
        .enumerate()
        .filter(|(_, u)| is_module_info(u) && root(u).module().is_some())
        .map(|(i, _)| i)
        .collect();
    if let Some(&first) = declared.first() {
        for &extra in &declared[1..] {
            let at = root(&units[extra])
                .module()
                .map(|md| md.syntax().text_range())
                .unwrap_or_default();
            diagnostics.push(
                Diagnostic::error(merapi_check::messages::TOO_MANY_MODULES)
                    .at(Span::new(units[extra].file, TextRange::empty(at.start()))),
            );
        }
        if let Some(mut info) = merapi_check::modules::module_info_from_syntax(&root(&units[first]))
        {
            info.version = version;
            let name = info.name.as_str().to_string();
            let packages = units.iter().filter_map(package_of).collect();
            out.source_modules.push(SourceModule {
                name: name.clone(),
                info,
                source_dirs: options.source_path.clone().unwrap_or_default(),
                packages,
                root: true,
            });
            for module in file_modules.iter_mut() {
                *module = Some(name.clone());
            }
        }
    } else if !patch_dirs.is_empty() {
        for (i, unit) in units.iter().enumerate() {
            let path = absolute(&unit.path);
            if let Some((name, _)) = patch_dirs.iter().find(|(_, d)| path.starts_with(d)) {
                file_modules[i] = Some(name.clone());
            }
        }
    }
    Setup {
        options: out,
        file_modules,
        multi,
        diagnostics,
    }
}

pub fn graph_diagnostics(
    options: &Options,
    model: &merapi_model::Model,
    units: &[ParsedFile],
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    if !model.is_modular() {
        return out;
    }
    let graph = model.graph();
    let mut incubating: Vec<String> = graph
        .modules
        .iter()
        .filter(|&&m| {
            model
                .module_info(m)
                .ok()
                .flatten()
                .is_some_and(|i| i.resolution & 8 != 0)
        })
        .map(|&m| model.module_name(m).to_string())
        .collect();
    incubating.sort();
    if !incubating.is_empty() {
        out.push(
            Diagnostic::warning(merapi_check::messages::INCUBATING_MODULES)
                .arg(incubating.join(","))
                .lint("incubating"),
        );
    }
    let required: Vec<Symbol> = units
        .iter()
        .filter(|u| is_module_info(u))
        .filter_map(|u| merapi_check::modules::module_info_from_syntax(&root(u)))
        .flat_map(|info| info.requires.iter().map(|r| r.module).collect::<Vec<_>>())
        .collect();
    for missing in &graph.missing {
        if !required.contains(missing) {
            out.push(Diagnostic::error(messages::MODULE_OPTION_NOT_FOUND).arg(missing.as_str()));
        }
    }
    let not_found = |option: &str, name: &str| {
        Diagnostic::warning(messages::MODULE_FOR_OPTION_NOT_FOUND)
            .arg(option)
            .arg(name)
            .lint("options")
    };
    let known = |name: &str| model.module(name).is_some_and(|m| model.in_graph(m));
    let system = |name: &str| {
        model
            .module(name)
            .is_some_and(|m| model.module_kind(m) == merapi_model::ModuleKind::Platform)
    };
    let release = options.release.is_some();
    let mut unknown: Vec<String> = Vec::new();
    for value in &options.modules.add_exports {
        let Some(e) = merapi_model::parse_add_exports(value) else {
            continue;
        };
        if !known(&e.module) {
            if !unknown.contains(&e.module) {
                out.push(not_found("--add-exports", &e.module));
                unknown.push(e.module.clone());
            }
            continue;
        }
        if release && system(&e.module) {
            out.push(Diagnostic::error(messages::ADD_EXPORTS_WITH_RELEASE).arg(e.module.clone()));
            continue;
        }
        for t in &e.targets {
            if t != merapi_model::ALL_UNNAMED && !known(t) && !unknown.contains(t) {
                out.push(not_found("--add-exports", t));
                unknown.push(t.clone());
            }
        }
    }
    for value in &options.modules.add_reads {
        let Some(r) = merapi_model::parse_add_reads(value) else {
            continue;
        };
        if !known(&r.module) {
            out.push(not_found("--add-reads", &r.module));
            continue;
        }
        if release && system(&r.module) {
            out.push(Diagnostic::error(messages::ADD_READS_WITH_RELEASE).arg(r.module.clone()));
            continue;
        }
        for t in &r.targets {
            if t != merapi_model::ALL_UNNAMED && !known(t) {
                out.push(not_found("--add-reads", t));
            }
        }
    }
    out
}

pub fn structure_diagnostics(model: &merapi_model::Model, units: &[ParsedFile]) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for unit in units.iter().filter(|u| is_module_info(u)) {
        if unit.module == merapi_model::ModuleId::UNNAMED {
            continue;
        }
        out.extend(merapi_check::modules::structure_diagnostics(
            model,
            unit.module,
            unit.file,
            &root(unit),
        ));
    }
    out
}

fn collect_java(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_java(&path, out);
        } else if path.extension().is_some_and(|e| e == "java") {
            out.push(path);
        }
    }
}

pub fn module_sources(options: &Options, modules: &str) -> Result<Vec<PathBuf>, Box<Diagnostic>> {
    if options.output_dir.is_none() {
        return Err(Box::new(Diagnostic::error(
            messages::OUTPUT_DIR_REQUIRED_WITH_MODULE,
        )));
    }
    if options.modules.module_source_path.is_empty() {
        return Err(Box::new(Diagnostic::error(
            messages::MODULE_SOURCE_PATH_REQUIRED_WITH_MODULE,
        )));
    }
    let dirs = module_dirs(&parse_specs(&options.modules.module_source_path));
    let mut out = Vec::new();
    for name in modules.split(',').filter(|m| !m.is_empty()) {
        let found: Vec<&PathBuf> = dirs
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, d)| d)
            .collect();
        if found.is_empty() {
            return Err(Box::new(
                Diagnostic::error(messages::MODULE_NOT_FOUND_IN_MODULE_SOURCE_PATH).arg(name),
            ));
        }
        for dir in found {
            collect_java(dir, &mut out);
        }
    }
    Ok(out)
}
