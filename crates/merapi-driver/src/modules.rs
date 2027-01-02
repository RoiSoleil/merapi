use std::path::{Path, PathBuf};

use rustc_hash::{FxHashMap, FxHashSet};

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
    pub unparsable: Option<Box<(ParsedFile, Vec<Diagnostic>)>>,
}

pub type Parse<'a> = dyn Fn(&Path) -> Result<(ParsedFile, Vec<Diagnostic>), Box<Diagnostic>> + 'a;

enum SingleModule {
    Found(ModuleInfo, bool),
    Unreadable(Diagnostic),
    Unparsable(Box<(ParsedFile, Vec<Diagnostic>)>),
}

fn module_specific(value: &str) -> Option<(&str, &str)> {
    let (name, paths) = value.split_once('=')?;
    let valid = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '$' | '_' | '.'));
    valid.then_some((name, paths))
}

fn matching_brace(value: &[char], offset: usize) -> Result<usize, String> {
    let mut depth = 1;
    for (i, &c) in value.iter().enumerate().skip(offset + 1) {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Ok(i);
                }
            }
            _ => {}
        }
    }
    Err("mismatched braces".to_string())
}

fn expand_braces(value: &str, results: &mut Vec<String>) -> Result<(), String> {
    let chars: Vec<char> = value.chars().collect();
    let text = |from: usize, to: usize| chars[from..to].iter().collect::<String>();
    let mut depth = 0;
    let mut start = 0;
    let mut prefix = String::new();
    let mut suffix = String::new();
    for i in 0..chars.len() {
        match chars[i] {
            '{' => {
                depth += 1;
                if depth == 1 {
                    prefix = text(0, i);
                    suffix = text(matching_brace(&chars, i)? + 1, chars.len());
                    start = i + 1;
                }
            }
            ',' if depth == 1 => {
                expand_braces(&format!("{prefix}{}{suffix}", text(start, i)), results)?;
                start = i + 1;
            }
            '}' => match depth {
                0 => return Err("mismatched braces".to_string()),
                1 => {
                    return expand_braces(&format!("{prefix}{}{suffix}", text(start, i)), results);
                }
                _ => depth -= 1,
            },
            _ => {}
        }
    }
    if depth > 0 {
        return Err("mismatched braces".to_string());
    }
    results.push(value.to_string());
    Ok(())
}

fn is_separator(c: char) -> bool {
    c == '/' || c == std::path::MAIN_SEPARATOR
}

fn add_pattern(map: &mut Vec<(String, Vec<PathBuf>)>, prefix: &Path, suffix: Option<&Path>) {
    let Ok(entries) = std::fs::read_dir(prefix) else {
        return;
    };
    let mut children: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    children.sort();
    for entry in children {
        let path = match suffix {
            Some(s) => entry.join(s),
            None => entry.clone(),
        };
        if !path.is_dir() {
            continue;
        }
        let Some(name) = entry.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        match map.iter_mut().find(|(n, _)| n == name) {
            Some((_, paths)) => paths.push(path),
            None => map.push((name.to_string(), vec![path])),
        }
    }
}

fn from_pattern(value: &str) -> Result<Vec<(String, Vec<PathBuf>)>, String> {
    let mut segments = Vec::new();
    for s in std::env::split_paths(value) {
        expand_braces(&s.to_string_lossy(), &mut segments)?;
    }
    let mut map: Vec<(String, Vec<PathBuf>)> = Vec::new();
    for seg in segments {
        let chars: Vec<char> = seg.chars().collect();
        let Some(mark) = chars.iter().position(|&c| c == '*') else {
            add_pattern(&mut map, Path::new(&seg), None);
            continue;
        };
        let illegal = || format!("illegal use of * in {seg}");
        if mark == 0 || !is_separator(chars[mark - 1]) {
            return Err(illegal());
        }
        let prefix: String = chars[..mark - 1].iter().collect();
        let end = mark + 1;
        let suffix = if end == chars.len() {
            None
        } else if !is_separator(chars[end]) || chars[end..].contains(&'*') {
            return Err(illegal());
        } else {
            Some(PathBuf::from(chars[end + 1..].iter().collect::<String>()))
        };
        add_pattern(&mut map, Path::new(&prefix), suffix.as_deref());
    }
    map.retain(|(_, paths)| {
        paths
            .iter()
            .any(|p| merapi_model::exact_file(p, "module-info.java").is_some())
    });
    Ok(map)
}

pub fn module_source_path(values: &[String]) -> Result<Vec<(String, Vec<PathBuf>)>, String> {
    let mut map = match values.iter().rfind(|v| module_specific(v).is_none()) {
        Some(pattern) => from_pattern(pattern)?,
        None => Vec::new(),
    };
    for (name, paths) in values.iter().filter_map(|v| module_specific(v)) {
        let paths: Vec<PathBuf> = std::env::split_paths(paths).collect();
        match map.iter_mut().find(|(n, _)| n == name) {
            Some((_, existing)) => *existing = paths,
            None => map.push((name.to_string(), paths)),
        }
    }
    Ok(map)
}

fn module_dirs(values: &[String]) -> Vec<(String, PathBuf)> {
    module_source_path(values)
        .unwrap_or_default()
        .into_iter()
        .flat_map(|(name, paths)| paths.into_iter().map(move |p| (name.clone(), p)))
        .collect()
}

fn ecj_module_dirs(options: &Options, values: &[String]) -> Vec<(String, PathBuf)> {
    let entries: Vec<String> = values
        .iter()
        .flat_map(|v| std::env::split_paths(v))
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    let java_modules = options
        .ecj
        .as_ref()
        .is_none_or(|c| c.compliance_level() >= 9);
    let mut dirs: Vec<(String, PathBuf)> =
        crate::ecj::cli::module_dirs_on_source_path(&entries, java_modules)
            .unwrap_or_default()
            .into_iter()
            .map(|(p, name)| (name, p))
            .collect();
    dirs.sort();
    dirs.dedup();
    dirs
}

fn absolute(path: &Path) -> PathBuf {
    std::fs::canonicalize(path)
        .or_else(|_| std::path::absolute(path))
        .unwrap_or_else(|_| path.to_path_buf())
}

pub(crate) fn parse_module_info(path: &Path) -> Option<ModuleInfo> {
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

fn declares_module(unit: &ParsedFile, ecj: bool) -> bool {
    is_module_info(unit)
        || !ecj
            && unit.green.children().any(|child| {
                child.as_node().is_some_and(|node| {
                    node.kind().0 == merapi_syntax::SyntaxKind::MODULE_DECL as u16
                })
            })
}

fn misnamed_module(unit: &ParsedFile) -> Option<Diagnostic> {
    if is_module_info(unit) || !declares_module(unit, false) {
        return None;
    }
    let module = root(unit).module()?;
    let keyword = module
        .syntax()
        .children_with_tokens()
        .find(|e| e.kind() == merapi_syntax::SyntaxKind::MODULE_KW)?;
    let at = TextRange::empty(keyword.text_range().start());
    Some(
        Diagnostic::error(merapi_check::messages::MODULE_DECL_SB_IN_MODULE_INFO)
            .at(Span::new(unit.file, at)),
    )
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

#[allow(clippy::too_many_arguments)]
pub fn setup(
    options: &Options,
    units: &[ParsedFile],
    explicit: usize,
    allowed: bool,
    warn_on_illegal_utf8: bool,
    raw_utf8_names: bool,
    max_major: u16,
    parse: &Parse<'_>,
    generated: &[PathBuf],
) -> Setup {
    let m = &options.modules;
    let mut out = ModuleOptions {
        module_path: m.module_path.clone().unwrap_or_default(),
        upgrade_module_path: m.upgrade_module_path.clone().unwrap_or_default(),
        no_system: m.system.as_deref() == Some("none"),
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
    let ecj = options.mode == merapi_diag::Mode::Ecj;
    let mut diagnostics = Vec::new();
    if !ecj && let Some(out_dir) = options.output_dir.as_deref() {
        if !m.module_source_path.is_empty() {
            if merapi_model::exact_file(out_dir, "module-info.class").is_some() {
                diagnostics.push(
                    Diagnostic::error(messages::MULTI_MODULE_OUTDIR_CANNOT_BE_EXPLODED_MODULE)
                        .arg(merapi_diag::display_path(out_dir)),
                );
            }
        } else if let Some(parent) = out_dir.parent()
            && merapi_model::exact_file(parent, "module-info.class").is_some()
        {
            diagnostics.push(
                Diagnostic::warning(messages::OUTDIR_IS_IN_EXPLODED_MODULE)
                    .arg(merapi_diag::display_path(out_dir)),
            );
        }
    }
    if !ecj {
        diagnostics.extend(units.iter().filter_map(misnamed_module));
    }
    let mut unparsable = None;
    let mut file_modules: Vec<Option<String>> = vec![None; units.len()];
    let version = options.module_version.as_deref().map(Symbol::intern);
    let patch_dirs: Vec<(String, PathBuf)> = out
        .patch
        .iter()
        .flat_map(|(name, dirs)| dirs.iter().map(move |d| (name.clone(), absolute(d))))
        .collect();
    let ecj_patches: Vec<(String, Vec<u8>)> = out
        .patch
        .iter()
        .filter(|_| ecj)
        .flat_map(|(name, dirs)| dirs.iter().map(move |d| (name.clone(), d)))
        .filter(|(_, dir)| !dir.as_os_str().is_empty())
        .map(|(name, dir)| (name, [dir.as_os_str().as_encoded_bytes(), b"/"].concat()))
        .collect();
    let multi = !m.module_source_path.is_empty();

    if multi {
        let dirs = if ecj {
            ecj_module_dirs(options, &m.module_source_path)
        } else {
            module_dirs(&m.module_source_path)
        };
        let absolute_dirs: Vec<(String, PathBuf)> =
            dirs.iter().map(|(n, d)| (n.clone(), absolute(d))).collect();
        let declared_names: Vec<Option<Symbol>> = units
            .iter()
            .map(|unit| {
                if ecj || !is_module_info(unit) {
                    None
                } else {
                    merapi_check::modules::module_info_from_syntax(&root(unit))
                        .map(|info| info.name)
                }
            })
            .collect();
        let mut roots: Vec<String> = Vec::new();
        let mut pending_mismatches: Vec<Diagnostic> = Vec::new();
        for (i, unit) in units.iter().enumerate() {
            let path = absolute(&unit.path);
            if let Some((name, _)) = patch_dirs.iter().find(|(_, d)| path.starts_with(d)) {
                file_modules[i] = Some(name.clone());
                if let Some((other, _)) = absolute_dirs
                    .iter()
                    .filter(|(_, d)| path.starts_with(d))
                    .max_by_key(|(_, d)| d.components().count())
                    && other != name
                {
                    diagnostics.push(
                        Diagnostic::error(merapi_check::messages::FILE_PATCHED_AND_MSP)
                            .arg(name.clone())
                            .arg(other.clone())
                            .at(first_token_span(unit)),
                    );
                }
                let on_msp = absolute_dirs.iter().any(|(n, _)| n == name);
                if i < explicit {
                    if on_msp && !roots.contains(name) {
                        roots.push(name.clone());
                    } else if !on_msp && !out.patch_roots.contains(name) {
                        out.patch_roots.push(name.clone());
                    }
                }
                continue;
            }
            let found = absolute_dirs
                .iter()
                .filter(|(_, d)| path.starts_with(d))
                .max_by_key(|(_, d)| d.components().count());
            match found {
                Some((name, dir)) => {
                    file_modules[i] = Some(name.clone());
                    if i < explicit && !roots.contains(name) {
                        roots.push(name.clone());
                    }
                    if !ecj
                        && is_module_info(unit)
                        && let Some(md) = root(unit).module()
                    {
                        if path.parent() != Some(absolute(dir).as_path()) {
                            diagnostics.push(
                                Diagnostic::error(
                                    merapi_check::messages::MODULE_NOT_FOUND_ON_MODULE_SOURCE_PATH,
                                )
                                .at(first_token_span(unit)),
                            );
                            continue;
                        }
                        if let Some(info) =
                            merapi_check::modules::module_info_from_syntax(&root(unit))
                        {
                            let duplicate = declared_names[..i].contains(&Some(info.name));
                            if duplicate {
                                diagnostics.push(
                                    Diagnostic::error(merapi_check::messages::DUPLICATE_MODULE)
                                        .arg(info.name.as_str())
                                        .at(first_token_span(unit)),
                                );
                            } else if info.name.as_str() != name {
                                let at = md
                                    .name()
                                    .map(|n| {
                                        Span::new(
                                            unit.file,
                                            TextRange::new(
                                                n.syntax().text_range().start(),
                                                n.syntax().text_range().end(),
                                            ),
                                        )
                                    })
                                    .unwrap_or_else(|| first_token_span(unit));
                                pending_mismatches.push(
                                    Diagnostic::error(merapi_check::messages::MODULE_NAME_MISMATCH)
                                        .arg(info.name.as_str())
                                        .arg(name.clone())
                                        .at(at),
                                );
                            }
                        }
                    }
                }
                None => {
                    if !ecj {
                        let root = root(unit);
                        let empty = root.package().is_none()
                            && root.module().is_none()
                            && root.type_decls().next().is_none();
                        if !empty {
                            let key = if root.module().is_some() {
                                merapi_check::messages::MODULE_NOT_FOUND_ON_MODULE_SOURCE_PATH
                            } else {
                                merapi_check::messages::NOT_IN_MODULE_ON_MODULE_SOURCE_PATH
                            };
                            diagnostics.push(Diagnostic::error(key).at(first_token_span(unit)));
                        }
                    } else {
                        diagnostics.push(
                            Diagnostic::error(
                                merapi_check::messages::NOT_IN_MODULE_ON_MODULE_SOURCE_PATH,
                            )
                            .at(first_token_span(unit)),
                        );
                    }
                }
            }
        }
        diagnostics.extend(pending_mismatches);
        let mut seen: Vec<String> = Vec::new();
        for (name, _) in &dirs {
            if seen.contains(name) {
                continue;
            }
            let mut info = units
                .iter()
                .enumerate()
                .find(|(i, u)| file_modules[*i].as_deref() == Some(name) && declares_module(u, ecj))
                .and_then(|(_, u)| merapi_check::modules::module_info_from_syntax(&root(u)))
                .or_else(|| {
                    dirs.iter().filter(|(n, _)| n == name).find_map(|(_, d)| {
                        parse_module_info(&merapi_model::exact_file(d, "module-info.java")?)
                    })
                });
            let mut info_from_class = false;
            if info.is_none() && ecj {
                info = dirs.iter().filter(|(n, _)| n == name).find_map(|(_, d)| {
                    if merapi_model::exact_file(d, "module-info.java").is_some() {
                        return None;
                    }
                    let bytes =
                        std::fs::read(merapi_model::exact_file(d, "module-info.class")?).ok()?;
                    merapi_model::read_module_info_with(&bytes, true, false, false)
                        .0
                        .ok()
                });
                info_from_class = info.is_some();
            }
            let Some(mut info) = info else {
                continue;
            };
            seen.push(name.clone());
            let is_root = roots.contains(name);
            if is_root && !info_from_class {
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
                .filter(|(_, u)| {
                    ecj || root(u).type_decls().next().is_some()
                        || u.path.file_name().is_some_and(|n| n == "package-info.java")
                })
                .filter_map(|(_, u)| package_of(u))
                .collect();
            let output_name = if ecj && info_from_class {
                source_dirs
                    .iter()
                    .find_map(|d| d.file_name().and_then(|n| n.to_str()))
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| name.clone())
            } else {
                name.clone()
            };
            out.source_modules.push(SourceModule {
                name: name.clone(),
                info,
                source_dirs,
                packages,
                root: is_root,
                output: options.output_dir.as_ref().map(|d| d.join(&output_name)),
                info_from_class,
            });
        }
        return Setup {
            options: out,
            file_modules,
            multi,
            diagnostics,
            unparsable: None,
        };
    }
    let declared: Vec<usize> = units
        .iter()
        .enumerate()
        .filter(|(i, u)| *i < explicit && declares_module(u, ecj) && root(u).module().is_some())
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
            diagnostics.extend(check_source_location(options, units, &patch_dirs, &info));
            single_module(
                options,
                units,
                info,
                false,
                &patch_dirs,
                &mut out,
                &mut file_modules,
            );
        }
    } else if let Some(found) = (allowed && !ecj)
        .then(|| {
            find_single_module(
                options,
                max_major,
                warn_on_illegal_utf8,
                raw_utf8_names,
                parse,
                &mut diagnostics,
            )
        })
        .flatten()
    {
        match found {
            SingleModule::Found(mut info, from_class) => {
                if !from_class {
                    info.version = version;
                }
                diagnostics.extend(check_source_location(options, units, &patch_dirs, &info));
                single_module(
                    options,
                    units,
                    info,
                    from_class,
                    &patch_dirs,
                    &mut out,
                    &mut file_modules,
                );
            }
            SingleModule::Unreadable(diagnostic) => diagnostics.push(diagnostic),
            SingleModule::Unparsable(parsed) => unparsable = Some(parsed),
        }
    } else if !patch_dirs.is_empty() {
        let generated: FxHashSet<&PathBuf> = generated.iter().collect();
        let mut generated_units = vec![false; units.len()];
        for (i, unit) in units.iter().enumerate() {
            let path = absolute(&unit.path);
            let patched = match ecj {
                true => ecj_patches
                    .iter()
                    .find(|(_, d)| unit.path.as_os_str().as_encoded_bytes().starts_with(d))
                    .map(|(name, _)| name),
                false => patch_dirs
                    .iter()
                    .find(|(_, d)| path.starts_with(d))
                    .map(|(name, _)| name),
            };
            generated_units[i] = patched.is_none()
                && !generated.is_empty()
                && generated.contains(&crate::pipeline::canonical(&unit.path));
            match patched {
                Some(name) => {
                    file_modules[i] = Some(name.clone());
                    if i < explicit && !out.patch_roots.contains(name) {
                        out.patch_roots.push(name.clone());
                    }
                }
                None if i < explicit && !generated_units[i] => out.unnamed_root = true,
                None => {}
            }
        }
        if let [_] = out.patch_roots.as_slice() {
            out.patch_output = options.output_dir.clone();
        }
        if out.patch_roots.len() > 1 && options.mode != merapi_diag::Mode::Ecj {
            diagnostics.push(
                Diagnostic::error(merapi_check::messages::TOO_MANY_PATCHED_MODULES)
                    .arg(out.patch_roots.join(",")),
            );
        }
        if let [root] = out.patch_roots.as_slice()
            && !out.unnamed_root
        {
            for (i, module) in file_modules.iter_mut().enumerate() {
                if module.is_none() && generated_units[i] {
                    *module = Some(root.clone());
                }
            }
        }
        if allowed && options.mode != merapi_diag::Mode::Ecj && out.patch_roots.len() == 1 {
            let prefer_source = options.flags.iter().any(|f| f == "-Xprefer:source");
            let emit_implicit = options.implicit != Some(crate::options::Implicit::None);
            for name in out.patch_roots.clone() {
                let dirs = out
                    .patch
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, d)| d.clone())
                    .unwrap_or_default();
                let Some(source) = dirs
                    .iter()
                    .find_map(|d| merapi_model::exact_file(d, "module-info.java"))
                else {
                    continue;
                };
                let patch_class = dirs
                    .iter()
                    .find_map(|d| merapi_model::exact_file(d, "module-info.class"));
                let output_class = (out.patch_roots.as_slice() == [name.as_str()])
                    .then(|| {
                        options
                            .output_dir
                            .as_deref()
                            .and_then(|d| merapi_model::exact_file(d, "module-info.class"))
                    })
                    .flatten();
                let chosen_class = match (patch_class, output_class) {
                    (Some(p), Some(o)) => Some(if modified(&p) > modified(&o) { p } else { o }),
                    (Some(p), None) => Some(p),
                    (None, o) => o,
                };
                if !prefer_source
                    && chosen_class
                        .as_ref()
                        .is_some_and(|c| modified(&source) <= modified(c))
                {
                    continue;
                }
                match parse(&source) {
                    Ok((unit, parse_diagnostics)) => {
                        if parse_diagnostics
                            .iter()
                            .any(|d| d.severity == merapi_diag::Severity::Error)
                        {
                            unparsable = Some(Box::new((unit, parse_diagnostics)));
                            break;
                        }
                        match merapi_check::modules::module_info_from_syntax(&root(&unit)) {
                            Some(info) if info.name.as_str() == name => {
                                if emit_implicit {
                                    out.patch_module_infos.push((name.clone(), source));
                                }
                            }
                            Some(info) => {
                                diagnostics.push(
                                    Diagnostic::error(merapi_check::messages::MODULE_NAME_MISMATCH)
                                        .arg(info.name.as_str())
                                        .arg(name.clone())
                                        .at(first_token_span(&unit)),
                                );
                                diagnostics.push(
                                    Diagnostic::error(
                                        merapi_check::messages::CANT_ACCESS_COMPLETION_FAILURE,
                                    )
                                    .arg("module-info")
                                    .arg("")
                                    .arg("cannot resolve modules")
                                    .arg(format!("{name}.module-info"))
                                    .arg("(compiler.misc.cant.resolve.modules)"),
                                );
                            }
                            None => diagnostics.push(
                                Diagnostic::error(messages::BAD_SOURCE_NO_MODULE)
                                    .arg("module-info")
                                    .arg(merapi_diag::display_path(&source)),
                            ),
                        }
                    }
                    Err(d) => diagnostics.push(*d),
                }
            }
        }
    }
    Setup {
        options: out,
        file_modules,
        multi,
        diagnostics,
        unparsable,
    }
}

fn single_module(
    options: &Options,
    units: &[ParsedFile],
    info: ModuleInfo,
    info_from_class: bool,
    patch_dirs: &[(String, PathBuf)],
    out: &mut ModuleOptions,
    file_modules: &mut [Option<String>],
) {
    let name = info.name.as_str().to_string();
    let patched = |u: &ParsedFile| {
        if patch_dirs.is_empty() {
            return None;
        }
        let path = absolute(&u.path);
        patch_dirs
            .iter()
            .find(|(_, d)| path.starts_with(d))
            .map(|(n, _)| n.clone())
    };
    out.source_modules.push(SourceModule {
        name: name.clone(),
        info,
        source_dirs: options.source_path.clone().unwrap_or_default(),
        packages: units
            .iter()
            .filter(|u| patch_dirs.is_empty() || patched(u).is_none())
            .filter(|u| {
                options.mode == merapi_diag::Mode::Ecj
                    || root(u).type_decls().next().is_some()
                    || u.path.file_name().is_some_and(|n| n == "package-info.java")
            })
            .filter_map(package_of)
            .collect(),
        root: true,
        output: options.output_dir.clone(),
        info_from_class,
    });
    if patch_dirs.is_empty() {
        for module in file_modules.iter_mut() {
            *module = Some(name.clone());
        }
    } else {
        for (i, unit) in units.iter().enumerate() {
            file_modules[i] = Some(patched(unit).unwrap_or_else(|| name.clone()));
        }
    }
}

fn modified(path: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

enum Version {
    Supported,
    Newer(u16),
    Preview(u16),
    Bad(String),
}

fn class_version(bytes: &[u8], max_major: u16, preview: bool) -> Version {
    if !bytes.starts_with(&[0xCA, 0xFE, 0xBA, 0xBE]) {
        return Version::Bad("illegal start of class file".to_string());
    }
    if bytes.len() < 8 {
        return Version::Bad(format!("class file truncated at offset {}", bytes.len()));
    }
    let minor = u16::from_be_bytes([bytes[4], bytes[5]]);
    let major = u16::from_be_bytes([bytes[6], bytes[7]]);
    let preview_file = minor == 0xFFFF;
    if major > max_major || u32::from(major) * 1000 + u32::from(minor) < 45_003 {
        if major == max_major + 1 && !preview_file {
            return Version::Newer(major);
        }
        return Version::Bad(format!(
            "class file has wrong version {major}.{minor}, should be {max_major}.0"
        ));
    }
    if major < 53 {
        return Version::Bad(format!(
            "module declaration found in version {major}.{minor} classfile"
        ));
    }
    if preview_file && !preview {
        return Version::Preview(major);
    }
    Version::Supported
}

fn find_single_module(
    options: &Options,
    max_major: u16,
    warn_on_illegal_utf8: bool,
    raw_utf8_names: bool,
    parse: &Parse<'_>,
    warnings: &mut Vec<Diagnostic>,
) -> Option<SingleModule> {
    let source = options
        .source_path
        .iter()
        .flatten()
        .find_map(|d| merapi_model::exact_file(d, "module-info.java"));
    let class = options
        .output_dir
        .as_deref()
        .and_then(|d| merapi_model::exact_file(d, "module-info.class"));
    let from_class = match (&source, &class) {
        (None, None) => return None,
        (Some(_), None) => false,
        (None, Some(_)) => true,
        (Some(s), Some(c)) => {
            !options.flags.iter().any(|f| f == "-Xprefer:source") && modified(s) <= modified(c)
        }
    };
    let shown = |path: &Path| merapi_diag::display_path(path);
    let unreadable = |path: &Path, error: std::io::Error| {
        Some(SingleModule::Unreadable(
            Diagnostic::error(messages::ERROR_READING_FILE)
                .arg(shown(path))
                .arg(error.to_string()),
        ))
    };
    if from_class {
        let class = class?;
        let bytes = match std::fs::read(&class) {
            Ok(bytes) => bytes,
            Err(e) => return unreadable(&class, e),
        };
        let preview = options.flags.iter().any(|f| f == "--enable-preview");
        let newer = match class_version(&bytes, max_major, preview) {
            Version::Bad(reason) => {
                return Some(SingleModule::Unreadable(
                    Diagnostic::error(messages::BAD_CLASS_FILE)
                        .arg("module-info")
                        .arg(shown(&class))
                        .arg(reason),
                ));
            }
            Version::Newer(major) => Some(major),
            Version::Preview(major) => {
                warnings.push(
                    Diagnostic::error(messages::PREVIEW_DISABLED_CLASSFILE)
                        .arg(shown(&class))
                        .arg((major - 44).to_string()),
                );
                None
            }
            Version::Supported => None,
        };
        let (result, utf8_warnings) = merapi_model::read_module_info_with(
            &bytes,
            options.ecj.is_some(),
            warn_on_illegal_utf8,
            raw_utf8_names,
        );
        for at in utf8_warnings {
            warnings.push(
                Diagnostic::warning(messages::INVALID_UTF8_IN_CLASSFILE)
                    .arg(shown(&class))
                    .arg(at.to_string()),
            );
        }
        let reason = match result {
            Ok(info) => {
                if let Some(major) = newer {
                    warnings.push(
                        Diagnostic::warning(messages::BIG_MAJOR_VERSION)
                            .arg(shown(&class))
                            .arg(major.to_string())
                            .arg(max_major.to_string()),
                    );
                }
                return Some(SingleModule::Found(info, true));
            }
            Err(error) => error,
        };
        let diagnostic = if options.ecj.is_some() {
            Diagnostic::error(messages::BAD_CLASS_FILE)
                .arg("module-info")
                .arg(shown(&class))
                .arg(reason.to_string())
        } else {
            match &reason.detail {
                Some(detail) => {
                    Diagnostic::error(merapi_check::messages::CANT_ACCESS_BAD_CLASS_FILE)
                        .arg("module-info")
                        .arg(shown(&class))
                        .arg(detail.text.clone())
                        .arg("<error>.module-info")
                        .arg(detail.raw.clone())
                }
                None => Diagnostic::error(messages::BAD_CLASS_FILE)
                    .arg("module-info")
                    .arg(shown(&class))
                    .arg(reason.to_string()),
            }
        };
        return Some(SingleModule::Unreadable(diagnostic));
    }
    let source = source?;
    let (unit, diagnostics) = match parse(&source) {
        Ok(parsed) => parsed,
        Err(diagnostic) => return Some(SingleModule::Unreadable(*diagnostic)),
    };
    if diagnostics
        .iter()
        .any(|d| d.severity == merapi_diag::Severity::Error)
    {
        return Some(SingleModule::Unparsable(Box::new((unit, diagnostics))));
    }
    let root = ast::CompilationUnit::cast_root(merapi_syntax::SyntaxNode::new_root(unit.green));
    Some(
        match merapi_check::modules::module_info_from_syntax(&root) {
            Some(info) => SingleModule::Found(info, false),
            None => SingleModule::Unreadable(
                Diagnostic::error(messages::BAD_SOURCE_NO_MODULE)
                    .arg("module-info")
                    .arg(shown(&source)),
            ),
        },
    )
}

fn check_source_location(
    options: &Options,
    units: &[ParsedFile],
    patch_dirs: &[(String, PathBuf)],
    info: &ModuleInfo,
) -> Vec<Diagnostic> {
    let Some(source_path) = &options.source_path else {
        return Vec::new();
    };
    let mut allowed: Vec<PathBuf> = source_path.iter().map(|d| absolute(d)).collect();
    allowed.extend(
        patch_dirs
            .iter()
            .filter(|(name, _)| name == info.name.as_str())
            .map(|(_, d)| d.clone()),
    );
    allowed.extend(
        options
            .source_output
            .as_ref()
            .or(options.output_dir.as_ref())
            .map(|d| absolute(d)),
    );
    units
        .iter()
        .filter(|u| {
            let path = absolute(&u.path);
            !allowed.iter().any(|d| path.starts_with(d))
        })
        .map(|u| {
            Diagnostic::error(merapi_check::messages::FILE_SB_ON_SOURCE_OR_PATCH_PATH_FOR_MODULE)
                .at(first_token_span(u))
        })
        .collect()
}

pub fn graph_diagnostics(
    options: &Options,
    model: &merapi_model::Model,
    units: &[ParsedFile],
    javac: u32,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    if !model.is_modular() {
        return out;
    }
    if options.mode != merapi_diag::Mode::Ecj
        && options
            .modules
            .add_modules
            .iter()
            .flat_map(|a| a.split(','))
            .any(|a| a == merapi_model::ALL_MODULE_PATH)
        && units
            .iter()
            .any(|u| u.module != merapi_model::ModuleId::UNNAMED)
        && !units.iter().any(|u| {
            model.module_kind(u.module) == merapi_model::ModuleKind::Automatic
                && options.modules.patch_module.iter().any(|p| {
                    p.split_once('=').is_some_and(|(name, dirs)| {
                        name == model.module_name(u.module).as_str()
                            && std::env::split_paths(dirs)
                                .any(|d| absolute(&u.path).starts_with(absolute(&d)))
                    })
                })
        })
    {
        out.push(Diagnostic::error(
            merapi_check::messages::ADD_MODS_ALL_MODULE_PATH_INVALID,
        ));
    }
    if options.mode != merapi_diag::Mode::Ecj && model.unnamed_is_root() {
        for (package, first, second) in
            model.visible_package_clashes(merapi_model::ModuleId::UNNAMED, false)
        {
            out.push(
                Diagnostic::error(merapi_check::messages::PACKAGE_CLASH_FROM_REQUIRES_IN_UNNAMED)
                    .arg(package.as_str().replace('/', "."))
                    .arg(model.module_name(first).to_string())
                    .arg(model.module_name(second).to_string()),
            );
        }
    }
    let ecj = options.mode == merapi_diag::Mode::Ecj;
    let deferred: Vec<&merapi_model::ModulePathError> = if ecj {
        Vec::new()
    } else {
        model
            .deferred_module_errors()
            .iter()
            .filter(|error| {
                error.system
                    || model
                        .module(&error.module)
                        .is_some_and(|module| model.in_graph(module))
            })
            .map(|error| &error.error)
            .collect()
    };
    let errors = model.module_path_errors().iter().chain(deferred);
    for error in errors {
        match error {
            merapi_model::ModulePathError::Unnamed(jar) => {
                out.push(
                    Diagnostic::error(messages::CANT_GET_MODULE_NAME_FOR_JAR)
                        .arg(merapi_diag::display_path(jar)),
                );
            }
            merapi_model::ModulePathError::Unreadable(_) if ecj => {}
            merapi_model::ModulePathError::Unreadable(path) => {
                out.push(
                    Diagnostic::error(messages::CANT_READ_MODULE_FILE)
                        .arg(merapi_diag::display_path(path)),
                );
            }
            merapi_model::ModulePathError::BadModuleInfo(_) if ecj => {}
            merapi_model::ModulePathError::BadModuleInfo(path) => {
                out.push(
                    Diagnostic::error(messages::BAD_MODULE_INFO)
                        .arg(merapi_diag::display_path(path)),
                );
            }
            merapi_model::ModulePathError::AnachronisticModuleInfo { .. } if ecj => {}
            merapi_model::ModulePathError::AnachronisticModuleInfo {
                module,
                path,
                major,
                minor,
            } => {
                let qualified = format!("{module}.module-info");
                out.push(
                    Diagnostic::error(merapi_check::messages::CANT_ACCESS_BAD_CLASS_FILE)
                        .arg("module-info")
                        .arg(merapi_diag::display_path(path))
                        .arg(format!(
                            "module declaration found in version {major}.{minor} classfile"
                        ))
                        .arg(qualified)
                        .arg(format!(
                            "(compiler.misc.anachronistic.module.info: {major}, {minor})"
                        )),
                );
            }
            merapi_model::ModulePathError::BadOpenModule { .. } if ecj => {}
            merapi_model::ModulePathError::BadOpenModule { module, path } => {
                let qualified = format!("{module}.module-info");
                out.push(
                    Diagnostic::error(merapi_check::messages::CANT_ACCESS_BAD_CLASS_FILE)
                        .arg("module-info")
                        .arg(merapi_diag::display_path(path))
                        .arg(format!("open module {module} has non-zero opens_count"))
                        .arg(qualified)
                        .arg(format!("(compiler.misc.module.non.zero.opens: {module})")),
                );
            }
            merapi_model::ModulePathError::InvalidModuleInfo { .. } if ecj => {}
            merapi_model::ModulePathError::InvalidModuleInfo {
                module,
                path,
                reason,
            } => {
                let qualified = format!("{module}.module-info");
                let (text, nested) = match reason {
                    merapi_model::BadModuleInfoReason::IllegalStart => (
                        "illegal start of class file".to_string(),
                        "(compiler.misc.illegal.start.of.class.file)".to_string(),
                    ),
                    merapi_model::BadModuleInfoReason::NameMismatch { actual, expected } => (
                        format!("module name {actual} does not match expected name {expected}"),
                        format!("(compiler.misc.module.name.mismatch: {actual}, {expected})"),
                    ),
                };
                out.push(
                    Diagnostic::error(merapi_check::messages::CANT_ACCESS_BAD_CLASS_FILE)
                        .arg("module-info")
                        .arg(merapi_diag::display_path(path))
                        .arg(text)
                        .arg(qualified)
                        .arg(nested),
                );
            }
            merapi_model::ModulePathError::Duplicate { .. } if ecj => {}
            merapi_model::ModulePathError::Duplicate { name, system } => {
                let key = if *system {
                    messages::DUPLICATE_MODULE_ON_UPGRADE_PATH
                } else {
                    messages::DUPLICATE_MODULE_ON_PATH
                };
                out.push(Diagnostic::error(key).arg(name));
            }
        }
    }
    let untagged = javac < 25 && options.mode != merapi_diag::Mode::Ecj;
    let options_disabled = options
        .flags
        .iter()
        .filter_map(|flag| flag.strip_prefix("-Xlint:"))
        .any(|keys| keys.split(',').any(|key| key == "-options"));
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
        let d = Diagnostic::warning(merapi_check::messages::INCUBATING_MODULES)
            .arg(incubating.join(","));
        out.push(if untagged { d } else { d.lint("incubating") });
    }
    let required: Vec<Symbol> = units
        .iter()
        .filter(|u| declares_module(u, options.mode == merapi_diag::Mode::Ecj))
        .filter_map(|u| merapi_check::modules::module_info_from_syntax(&root(u)))
        .flat_map(|info| info.requires.iter().map(|r| r.module).collect::<Vec<_>>())
        .collect();
    let failed_names: rustc_hash::FxHashSet<&str> = model
        .module_path_errors()
        .iter()
        .chain(
            model
                .deferred_module_errors()
                .iter()
                .map(|error| &error.error),
        )
        .filter_map(|error| match error {
            merapi_model::ModulePathError::BadOpenModule { module, .. }
            | merapi_model::ModulePathError::Duplicate { name: module, .. } => {
                Some(module.as_str())
            }
            merapi_model::ModulePathError::AnachronisticModuleInfo { module, .. }
            | merapi_model::ModulePathError::InvalidModuleInfo { module, .. } => {
                Some(module.as_str())
            }
            _ => None,
        })
        .collect();
    for missing in &graph.missing {
        if !required.contains(missing) {
            let added = options
                .modules
                .add_modules
                .iter()
                .flat_map(|value| value.split(','))
                .any(|name| name == missing.as_str());
            if added && failed_names.contains(missing.as_str()) {
                continue;
            }
            out.push(Diagnostic::error(messages::MODULE_OPTION_NOT_FOUND).arg(missing.as_str()));
        }
    }
    let has_module_source = units.iter().any(|u| {
        u.path.file_name().is_some_and(|n| n == "module-info.java") && root(u).module().is_some()
    });
    if options.mode != merapi_diag::Mode::Ecj && !has_module_source {
        let mut patched_missing: Vec<String> = Vec::new();
        for value in &options.modules.patch_module {
            let Some((name, dirs)) = value.split_once('=') else {
                continue;
            };
            if patched_missing.iter().any(|n| n.as_str() == name) || model.module(name).is_some() {
                continue;
            }
            let dirs: Vec<PathBuf> = std::env::split_paths(dirs).collect();
            if units.iter().any(|u| {
                dirs.iter()
                    .any(|d| absolute(&u.path).starts_with(absolute(d)))
            }) {
                out.push(Diagnostic::error(messages::MODULE_OPTION_NOT_FOUND).arg(name));
                patched_missing.push(name.to_string());
            }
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
    let bad_name = |option: &str, name: &str| {
        Diagnostic::warning(messages::WARN_BAD_NAME_FOR_OPTION)
            .arg(option)
            .arg(name)
    };
    let ecj = options.mode == merapi_diag::Mode::Ecj;
    if !ecj {
        for value in &options.modules.add_exports {
            let Some((source, targets)) = value.split_once('=') else {
                continue;
            };
            let Some((module, package)) = source.split_once('/') else {
                continue;
            };
            if !crate::options::is_name(module) {
                out.push(bad_name("--add-exports", module));
            }
            if !crate::options::is_name(package) {
                out.push(bad_name("--add-exports", package));
            }
            for target in targets.split(',') {
                if target.is_empty() || target == merapi_model::ALL_UNNAMED {
                    continue;
                }
                if !crate::options::is_name(target) {
                    out.push(bad_name("--add-exports", target));
                }
            }
        }
        for value in &options.modules.add_reads {
            let Some((module, targets)) = value.split_once('=') else {
                continue;
            };
            if !crate::options::is_name(module) {
                out.push(bad_name("--add-reads", module));
            }
            for target in targets.split(',') {
                if target.is_empty() || target == merapi_model::ALL_UNNAMED {
                    continue;
                }
                if !crate::options::is_name(target) {
                    out.push(bad_name("--add-reads", target));
                }
            }
        }
    }
    let release = options.release.is_some();
    for value in &options.modules.add_reads {
        let Some(r) = merapi_model::parse_add_reads(value) else {
            continue;
        };
        if !ecj && !crate::options::is_name(&r.module) {
            continue;
        }
        if !known(&r.module) {
            let mut d = not_found("--add-reads", &r.module);
            if untagged {
                d.lint = None;
            }
            if !(untagged && options_disabled) {
                out.push(d);
            }
            continue;
        }
        if release && system(&r.module) && options.mode != merapi_diag::Mode::Ecj {
            out.push(Diagnostic::error(messages::ADD_READS_WITH_RELEASE).arg(r.module.clone()));
            continue;
        }
        for t in &r.targets {
            if t != merapi_model::ALL_UNNAMED && (ecj || crate::options::is_name(t)) && !known(t) {
                out.push(not_found("--add-reads", t));
            }
        }
    }
    let mut unknown: Vec<String> = Vec::new();
    for value in &options.modules.add_exports {
        let Some(e) = merapi_model::parse_add_exports(value) else {
            continue;
        };
        if !ecj && !crate::options::is_name(&e.module) {
            continue;
        }
        if !known(&e.module) {
            if !unknown.contains(&e.module) {
                out.push(not_found("--add-exports", &e.module));
                unknown.push(e.module.clone());
            }
            continue;
        }
        if release && system(&e.module) && options.mode != merapi_diag::Mode::Ecj {
            out.push(Diagnostic::error(messages::ADD_EXPORTS_WITH_RELEASE).arg(e.module.clone()));
            continue;
        }
        for t in &e.targets {
            if t != merapi_model::ALL_UNNAMED
                && (ecj || crate::options::is_name(t))
                && !known(t)
                && !unknown.contains(t)
            {
                out.push(not_found("--add-exports", t));
                unknown.push(t.clone());
            }
        }
    }
    out
}

pub(crate) fn clash_roots(
    model: &merapi_model::Model,
    units: &[ParsedFile],
) -> (Vec<merapi_model::ModuleId>, Vec<merapi_model::ModuleId>) {
    let mut roots: Vec<merapi_model::ModuleId> = Vec::new();
    for unit in units {
        if unit.module != merapi_model::ModuleId::UNNAMED && !roots.contains(&unit.module) {
            roots.push(unit.module);
        }
    }
    if model.unnamed_is_root() {
        roots.push(merapi_model::ModuleId::UNNAMED);
    }
    let spanned: Vec<merapi_model::ModuleId> = units
        .iter()
        .filter(|u| is_module_info(u))
        .map(|u| u.module)
        .collect();
    (roots, spanned)
}

pub(crate) fn insert_recovered_clashes(
    model: &merapi_model::Model,
    diagnostics: &mut Vec<Diagnostic>,
    clashes: &mut Vec<Diagnostic>,
) {
    use merapi_check::messages as cm;

    if clashes.is_empty() {
        return;
    }
    let mut ordered = Vec::with_capacity(diagnostics.len() + clashes.len());
    for diagnostic in diagnostics.drain(..) {
        if !clashes.is_empty()
            && matches!(
                diagnostic.key,
                cm::PACKAGE_NOT_VISIBLE_DOES_NOT_READ
                    | cm::PACKAGE_NOT_VISIBLE_NOT_IN_GRAPH
                    | cm::PACKAGE_NOT_VISIBLE_NOT_EXPORTED
                    | cm::PACKAGE_NOT_VISIBLE_NOT_EXPORTED_TO
                    | cm::PACKAGE_NOT_VISIBLE_NOT_EXPORTED_TO_UNNAMED
            )
            && let Some(owner) = diagnostic.args.get(1).and_then(|name| model.module(name))
        {
            for module in model.completed_modules(&[owner], false) {
                let name = model.module_name(module);
                ordered.extend(clashes.extract_if(.., |d| {
                    d.args.first().is_some_and(|arg| arg == name.as_str())
                }));
            }
        }
        ordered.push(diagnostic);
    }
    *diagnostics = ordered;
}

pub fn recovered_module_clash_diagnostics(
    options: &Options,
    model: &merapi_model::Model,
    roots: &[merapi_model::ModuleId],
    spanned: &[merapi_model::ModuleId],
    whole_graph: bool,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    if !model.is_modular() || options.mode == merapi_diag::Mode::Ecj {
        return out;
    }
    for module in model.recovered_completed_modules(roots, whole_graph) {
        if module == merapi_model::ModuleId::UNNAMED
            || spanned.contains(&module)
            || model.module_kind(module) == merapi_model::ModuleKind::Automatic
        {
            continue;
        }
        for (package, first, second) in model.visible_package_clashes(module, whole_graph) {
            out.push(
                Diagnostic::error(merapi_check::messages::PACKAGE_CLASH_FROM_REQUIRES)
                    .arg(model.module_name(module).to_string())
                    .arg(package.as_str().replace('/', "."))
                    .arg(model.module_name(first).to_string())
                    .arg(model.module_name(second).to_string()),
            );
        }
    }
    out
}

fn completed_clash_diagnostics_for(
    model: &merapi_model::Model,
    module: merapi_model::ModuleId,
    whole_graph: bool,
    out: &mut Vec<Diagnostic>,
) {
    for (package, first, second) in model.visible_package_clashes(module, whole_graph) {
        out.push(
            Diagnostic::error(merapi_check::messages::PACKAGE_CLASH_FROM_REQUIRES)
                .arg(model.module_name(module).to_string())
                .arg(package.as_str().replace('/', "."))
                .arg(model.module_name(first).to_string())
                .arg(model.module_name(second).to_string()),
        );
    }
}

fn completion_deps(
    options: &Options,
    model: &merapi_model::Model,
    module: merapi_model::ModuleId,
) -> Vec<merapi_model::ModuleId> {
    if module == merapi_model::ModuleId::UNNAMED {
        let mut all: Vec<merapi_model::ModuleId> = model.graph().modules.iter().copied().collect();
        all.sort_by(|&a, &b| {
            model
                .module_name(a)
                .as_str()
                .cmp(model.module_name(b).as_str())
        });
        return all;
    }
    if model.module_kind(module) == merapi_model::ModuleKind::Automatic {
        return Vec::new();
    }
    let mut deps: Vec<merapi_model::ModuleId> = Vec::new();
    if let Ok(Some(info)) = model.module_info(module) {
        deps = info
            .requires
            .iter()
            .filter_map(|r| model.module(r.module.as_str()))
            .collect();
        if info.name.as_str() != "java.base"
            && let Some(base) = model.module("java.base")
            && !deps.contains(&base)
        {
            deps.insert(0, base);
        }
    }
    let mut reads_unnamed = false;
    for added in options
        .modules
        .add_reads
        .iter()
        .filter_map(|value| merapi_model::parse_add_reads(value))
    {
        if added.module.as_str() != model.module_name(module).as_str() {
            continue;
        }
        for target in &added.targets {
            if target.as_str() == merapi_model::ALL_UNNAMED {
                reads_unnamed = true;
            } else if let Some(dep) = model.module(target)
                && !deps.contains(&dep)
            {
                deps.push(dep);
            }
        }
    }
    if reads_unnamed {
        deps.push(merapi_model::ModuleId::UNNAMED);
    }
    deps
}

struct CompletionPart {
    module: merapi_model::ModuleId,
    directives: Vec<Diagnostic>,
    unobservable: Vec<Diagnostic>,
    clashes: Vec<Diagnostic>,
    cycles: Vec<Diagnostic>,
}

struct CompletionWalk<'a> {
    options: &'a Options,
    model: &'a merapi_model::Model,
    parts: &'a mut Vec<CompletionPart>,
    first: &'a FxHashMap<merapi_model::ModuleId, usize>,
    taken: &'a mut Vec<bool>,
    seen: FxHashSet<merapi_model::ModuleId>,
    completed: &'a FxHashSet<merapi_model::ModuleId>,
    whole_graph: bool,
    out: Vec<Diagnostic>,
}

impl CompletionWalk<'_> {
    fn visit(&mut self, module: merapi_model::ModuleId) {
        if !self.seen.insert(module) {
            return;
        }
        if let Some(&index) = self.first.get(&module)
            && !self.taken[index]
        {
            self.taken[index] = true;
            let directives = std::mem::take(&mut self.parts[index].directives);
            self.out.extend(directives);
            let unobservable = std::mem::take(&mut self.parts[index].unobservable);
            self.out.extend(unobservable);
        }
        for dep in completion_deps(self.options, self.model, module) {
            if dep == merapi_model::ModuleId::UNNAMED || self.model.in_graph(dep) {
                self.visit(dep);
            }
        }
        if let Some(&index) = self.first.get(&module) {
            let clashes = std::mem::take(&mut self.parts[index].clashes);
            self.out.extend(clashes);
        } else if module != merapi_model::ModuleId::UNNAMED
            && self.completed.contains(&module)
            && self.model.module_kind(module) != merapi_model::ModuleKind::Automatic
        {
            completed_clash_diagnostics_for(self.model, module, self.whole_graph, &mut self.out);
        }
    }
}

fn directive_requires(
    model: &merapi_model::Model,
    module: merapi_model::ModuleId,
) -> Vec<merapi_model::ModuleId> {
    let mut deps = Vec::new();
    if let Ok(Some(info)) = model.module_info(module) {
        for required in &info.requires {
            if let Some(dep) = model.module(required.module.as_str())
                && !deps.contains(&dep)
            {
                deps.push(dep);
            }
        }
    }
    deps
}

fn cycle_requires(
    model: &merapi_model::Model,
    module: merapi_model::ModuleId,
) -> Vec<merapi_model::ModuleId> {
    let mut deps = directive_requires(model, module);
    if let Ok(Some(info)) = model.module_info(module)
        && info.name.as_str() != "java.base"
        && let Some(base) = model.module("java.base")
        && !deps.contains(&base)
    {
        deps.insert(0, base);
    }
    deps
}

fn emit_phase_one_diagnostics(
    model: &merapi_model::Model,
    roots: &[merapi_model::ModuleId],
    parts: &mut [CompletionPart],
    first: &FxHashMap<merapi_model::ModuleId, usize>,
    out: &mut Vec<Diagnostic>,
) {
    let mut cycles: FxHashMap<merapi_model::ModuleId, std::collections::VecDeque<Diagnostic>> =
        FxHashMap::default();
    for part in parts.iter_mut() {
        if !part.cycles.is_empty() {
            cycles
                .entry(part.module)
                .or_default()
                .extend(std::mem::take(&mut part.cycles));
        }
    }
    if cycles.is_empty() {
        return;
    }
    fn complete(
        model: &merapi_model::Model,
        module: merapi_model::ModuleId,
        first: &FxHashMap<merapi_model::ModuleId, usize>,
        parts: &mut [CompletionPart],
        started: &mut FxHashSet<merapi_model::ModuleId>,
        cycles: &mut FxHashMap<merapi_model::ModuleId, std::collections::VecDeque<Diagnostic>>,
        out: &mut Vec<Diagnostic>,
    ) {
        if !started.insert(module) {
            return;
        }
        let Some(&index) = first.get(&module) else {
            return;
        };
        let directives = std::mem::take(&mut parts[index].directives);
        out.extend(directives);
        for target in directive_requires(model, module) {
            let mut deps: FxHashSet<merapi_model::ModuleId> = FxHashSet::default();
            let mut queue: std::collections::VecDeque<merapi_model::ModuleId> =
                std::collections::VecDeque::new();
            queue.push_front(target);
            while let Some(current) = queue.pop_front() {
                if !deps.insert(current) {
                    continue;
                }
                complete(model, current, first, parts, started, cycles, out);
                if model.module_kind(current) == merapi_model::ModuleKind::Automatic {
                    continue;
                }
                for dep in cycle_requires(model, current) {
                    queue.push_front(dep);
                }
            }
            let target_name = model.module_name(target);
            if deps.contains(&module)
                && let Some(list) = cycles.get_mut(&module)
                && list.front().is_some_and(|d| {
                    d.args
                        .first()
                        .is_some_and(|arg| arg == target_name.as_str())
                })
                && let Some(diagnostic) = list.pop_front()
            {
                out.push(diagnostic);
            }
        }
    }
    let mut started = FxHashSet::default();
    for &root in roots.iter().rev() {
        if root != merapi_model::ModuleId::UNNAMED {
            complete(model, root, first, parts, &mut started, &mut cycles, out);
        }
    }
}

pub fn structure_and_completed_diagnostics(
    options: &Options,
    model: &merapi_model::Model,
    units: &[ParsedFile],
    lang: merapi_check::features::Lang,
    whole_graph: bool,
) -> Vec<Diagnostic> {
    if !model.is_modular() || options.mode == merapi_diag::Mode::Ecj {
        return Vec::new();
    }
    let mut parts: Vec<CompletionPart> = Vec::new();
    for unit in units {
        if declares_module(unit, false) && unit.module != merapi_model::ModuleId::UNNAMED {
            let structure = merapi_check::modules::structure_diagnostics_parts(
                model,
                unit.module,
                unit.file,
                &root(unit),
                lang,
                whole_graph,
                &mut Vec::new(),
            );
            parts.push(CompletionPart {
                module: unit.module,
                directives: structure.directives,
                unobservable: structure.unobservable,
                clashes: structure.clashes,
                cycles: structure.cycles,
            });
        }
    }
    let mut roots: Vec<merapi_model::ModuleId> = Vec::new();
    for unit in units {
        if unit.module != merapi_model::ModuleId::UNNAMED && !roots.contains(&unit.module) {
            roots.push(unit.module);
        }
    }
    if model.unnamed_is_root() {
        roots.push(merapi_model::ModuleId::UNNAMED);
    }
    let completed_order = model.completed_modules(&roots, whole_graph);
    let completed: FxHashSet<merapi_model::ModuleId> = completed_order.iter().copied().collect();
    let mut first: FxHashMap<merapi_model::ModuleId, usize> = FxHashMap::default();
    for (index, part) in parts.iter().enumerate() {
        first.entry(part.module).or_insert(index);
    }
    let spanned: FxHashSet<merapi_model::ModuleId> = parts.iter().map(|part| part.module).collect();
    let mut taken = vec![false; parts.len()];
    let walk_roots: Vec<merapi_model::ModuleId> =
        if whole_graph && !roots.contains(&merapi_model::ModuleId::UNNAMED) {
            model.completion_order(&roots)
        } else if whole_graph || roots.contains(&merapi_model::ModuleId::UNNAMED) {
            completion_deps(options, model, merapi_model::ModuleId::UNNAMED)
        } else {
            roots.clone()
        };
    let mut out = Vec::new();
    emit_phase_one_diagnostics(model, &roots, &mut parts, &first, &mut out);
    let (walk_out, seen) = {
        let mut walk = CompletionWalk {
            options,
            model,
            parts: &mut parts,
            first: &first,
            taken: &mut taken,
            seen: FxHashSet::default(),
            completed: &completed,
            whole_graph,
            out: Vec::new(),
        };
        for root in &walk_roots {
            walk.visit(*root);
        }
        let CompletionWalk { out, seen, .. } = walk;
        (out, seen)
    };
    out.extend(walk_out);
    for (index, part) in parts.iter_mut().enumerate() {
        if !taken[index] {
            out.extend(std::mem::take(&mut part.directives));
            out.extend(std::mem::take(&mut part.unobservable));
            out.extend(std::mem::take(&mut part.clashes));
        }
    }
    for module in completed_order {
        if !seen.contains(&module)
            && module != merapi_model::ModuleId::UNNAMED
            && !spanned.contains(&module)
            && model.module_kind(module) != merapi_model::ModuleKind::Automatic
        {
            completed_clash_diagnostics_for(model, module, whole_graph, &mut out);
        }
    }
    out
}

pub fn structure_diagnostics(
    model: &merapi_model::Model,
    units: &[ParsedFile],
    lang: merapi_check::features::Lang,
    whole_graph: bool,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let mut cut = Vec::new();
    for unit in units {
        if is_module_info(unit) && unit.module != merapi_model::ModuleId::UNNAMED {
            out.extend(merapi_check::modules::structure_diagnostics(
                model,
                unit.module,
                unit.file,
                &root(unit),
                lang,
                whole_graph,
                &mut cut,
            ));
        }
    }
    if lang.ecj {
        for unit in units {
            out.extend(merapi_check::modules::ecj_package_conflicts(
                model,
                unit.module,
                unit.file,
                &root(unit),
            ));
        }
        let mut clashes: FxHashMap<merapi_model::ModuleId, _> = FxHashMap::default();
        for unit in units {
            let clashes = clashes
                .entry(unit.module)
                .or_insert_with(|| model.package_clashes(unit.module));
            out.extend(merapi_check::modules::ecj_clash_uses(
                model,
                unit.module,
                unit.file,
                &root(unit),
                clashes,
            ));
        }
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
    let dirs = module_dirs(&options.modules.module_source_path);
    let ecj = options.mode == merapi_diag::Mode::Ecj;
    let mut out = if ecj {
        options.sources.clone()
    } else {
        Vec::new()
    };
    let mut seen = FxHashSet::default();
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
            if ecj {
                collect_java(dir, &mut out);
                continue;
            }
            let root = absolute(dir);
            let mut discovered = Vec::new();
            collect_java(dir, &mut discovered);
            out.extend(discovered.into_iter().filter(|path| {
                path.strip_prefix(dir)
                    .ok()
                    .is_none_or(|relative| seen.insert(root.join(relative)))
            }));
        }
    }
    if !ecj {
        for path in &options.sources {
            if !path.is_file()
                || std::fs::canonicalize(path)
                    .ok()
                    .is_none_or(|key| seen.insert(key))
            {
                out.push(path.clone());
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::expand_braces;

    #[test]
    fn braces() {
        let mut out = Vec::new();
        expand_braces("a/{b,c/{d,e}}/f", &mut out).unwrap();
        assert_eq!(out, ["a/b/f", "a/c/d/f", "a/c/e/f"]);
        assert!(expand_braces("a/{b", &mut Vec::new()).is_err());
        assert!(expand_braces("a/b}", &mut Vec::new()).is_err());
    }
}
