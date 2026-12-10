use merapi_diag::Diagnostic;
use merapi_model::{
    ClassId, ExportsInfo, Flags, Model, ModuleId, ModuleInfo, PackageAccess, ProvidesInfo,
    RequiresInfo,
};
use merapi_span::{FileId, Span, Symbol, TextRange};
use merapi_syntax::SyntaxKind::DOT;
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};

use crate::attr::ClassCx;
use crate::ir::ModuleDirectives;
use crate::messages;

pub const ACC_OPEN: u16 = 0x0020;
pub const ACC_TRANSITIVE: u16 = 0x0020;
pub const ACC_STATIC_PHASE: u16 = 0x0040;
pub const ACC_MANDATED: u16 = 0x8000;

fn name_text(name: &ast::Name) -> String {
    name.segments()
        .map(|t| ast::token_name(&t).to_string())
        .collect::<Vec<_>>()
        .join(".")
}

fn name_segments(name: &ast::Name) -> Vec<String> {
    name.segments()
        .map(|t| ast::token_name(&t).to_string())
        .collect()
}

fn name_span(file: FileId, name: &ast::Name) -> Span {
    let node = name.syntax();
    let start = node
        .children_with_tokens()
        .filter_map(|e| e.into_token())
        .filter(|t| t.kind() == DOT)
        .last()
        .map(|t| t.text_range().start())
        .unwrap_or_else(|| node.text_range().start());
    Span::new(file, TextRange::new(start, node.text_range().end()))
}

pub fn effective_module_info(
    model: &Model,
    sources: &crate::enter::Sources,
    module: ModuleId,
) -> Option<std::sync::Arc<ModuleInfo>> {
    if module == ModuleId::UNNAMED {
        return None;
    }
    if let Some(cached) = sources.module_infos.lock().get(&module) {
        return cached.clone();
    }
    let info = match model.module_info(module) {
        Ok(Some(info)) => Some(info.clone()),
        _ => sources
            .files
            .iter()
            .filter(|f| f.module == module && f.path.ends_with("module-info.java"))
            .find_map(|f| {
                let root = SyntaxNode::new_root(f.green.clone());
                ast::CompilationUnit::cast(root).and_then(|cu| module_info_from_syntax(&cu))
            }),
    }
    .map(std::sync::Arc::new);
    sources.module_infos.lock().insert(module, info.clone());
    info
}

pub fn module_info_from_syntax(root: &ast::CompilationUnit) -> Option<ModuleInfo> {
    let md = root.module()?;
    let name = Symbol::intern(&name_text(&md.name()?));
    let mut requires = Vec::new();
    let mut exports = Vec::new();
    let mut opens = Vec::new();
    let mut uses = Vec::new();
    let mut provides = Vec::new();
    let targets = |names: Vec<ast::Name>| -> Option<(Symbol, Box<[Symbol]>)> {
        let mut it = names.into_iter();
        let package = Symbol::intern(&name_text(&it.next()?).replace('.', "/"));
        let to: Box<[Symbol]> = it.map(|n| Symbol::intern(&name_text(&n))).collect();
        Some((package, to))
    };
    for directive in md.directives() {
        match directive {
            ast::ModuleDirective::RequiresDirective(r) => {
                let Some(n) = r.name() else { continue };
                let mut flags = 0u16;
                if r.is_transitive() {
                    flags |= ACC_TRANSITIVE;
                }
                if r.is_static() {
                    flags |= ACC_STATIC_PHASE;
                }
                requires.push(RequiresInfo {
                    module: Symbol::intern(&name_text(&n)),
                    flags: Flags::from_access(flags),
                    version: None,
                });
            }
            ast::ModuleDirective::ExportsDirective(e) => {
                if let Some((package, to)) = targets(e.names().collect()) {
                    exports.push(ExportsInfo {
                        package,
                        flags: Flags::default(),
                        to,
                    });
                }
            }
            ast::ModuleDirective::OpensDirective(o) => {
                if let Some((package, to)) = targets(o.names().collect()) {
                    opens.push(ExportsInfo {
                        package,
                        flags: Flags::default(),
                        to,
                    });
                }
            }
            ast::ModuleDirective::UsesDirective(u) => {
                if let Some(n) = u.name() {
                    uses.push(Symbol::intern(&name_text(&n).replace('.', "/")));
                }
            }
            ast::ModuleDirective::ProvidesDirective(p) => {
                let mut names = p.names();
                let Some(service) = names.next() else {
                    continue;
                };
                provides.push(ProvidesInfo {
                    service: Symbol::intern(&name_text(&service).replace('.', "/")),
                    with: names
                        .map(|n| Symbol::intern(&name_text(&n).replace('.', "/")))
                        .collect(),
                });
            }
        }
    }
    Some(ModuleInfo {
        name,
        flags: Flags::from_access(if md.is_open() { ACC_OPEN } else { 0 }),
        version: None,
        requires: requires.into_boxed_slice(),
        exports: exports.into_boxed_slice(),
        opens: opens.into_boxed_slice(),
        uses: uses.into_boxed_slice(),
        provides: provides.into_boxed_slice(),
        packages: Box::new([]),
        main_class: None,
        resolution: 0,
    })
}

pub fn invisible_package(
    model: &Model,
    from: ModuleId,
    package: &str,
    at: Span,
) -> Option<Diagnostic> {
    if !model.is_modular() {
        return None;
    }
    let access = model.package_access(from, package)?;
    let dotted = package.replace('/', ".");
    let unnamed = from == ModuleId::UNNAMED;
    let name = |m: ModuleId| model.module_name(m).to_string();
    let d = match access {
        PackageAccess::DoesNotRead(owner) if owner == ModuleId::UNNAMED => {
            Diagnostic::error(messages::PACKAGE_NOT_VISIBLE_UNNAMED)
                .arg(dotted)
                .arg(name(from))
        }
        PackageAccess::DoesNotRead(owner) if unnamed => {
            Diagnostic::error(messages::PACKAGE_NOT_VISIBLE_NOT_IN_GRAPH)
                .arg(dotted)
                .arg(name(owner))
        }
        PackageAccess::DoesNotRead(owner) => {
            Diagnostic::error(messages::PACKAGE_NOT_VISIBLE_DOES_NOT_READ)
                .arg(dotted)
                .arg(name(owner))
                .arg(name(from))
        }
        PackageAccess::NotExported(owner) => {
            Diagnostic::error(messages::PACKAGE_NOT_VISIBLE_NOT_EXPORTED)
                .arg(dotted)
                .arg(name(owner))
        }
        PackageAccess::NotExportedTo(owner) if unnamed => {
            Diagnostic::error(messages::PACKAGE_NOT_VISIBLE_NOT_EXPORTED_TO_UNNAMED)
                .arg(dotted)
                .arg(name(owner))
        }
        PackageAccess::NotExportedTo(owner) => {
            Diagnostic::error(messages::PACKAGE_NOT_VISIBLE_NOT_EXPORTED_TO)
                .arg(dotted)
                .arg(name(owner))
                .arg(name(from))
        }
    };
    Some(d.at(at))
}

fn resolve_name(
    cx: &ClassCx<'_>,
    module: ModuleId,
    name: &ast::Name,
    node: &SyntaxNode,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<ClassId> {
    let segments = name_segments(name);
    if let Some(c) = cx.scope.resolve_dotted(&segments, node) {
        return Some(c);
    }
    let model = cx.model;
    let at = name_span(cx.file, name);
    let last = segments.last().cloned().unwrap_or_default();
    if segments.len() == 1 {
        diagnostics.push(
            Diagnostic::error(messages::CANT_RESOLVE_TYPE)
                .arg(last)
                .arg(format!("module {}", model.module_name(module)))
                .at(at),
        );
        return None;
    }
    let prefix = segments[..segments.len() - 1].join("/");
    let has_sources = cx
        .sources
        .files
        .iter()
        .any(|f| f.module == module && f.package.as_str() == prefix);
    if let Some(d) = invisible_package(model, module, &prefix, at) {
        diagnostics.push(d);
    } else if has_sources || model.package_exists(model.lookup_package(module, &prefix)) {
        diagnostics.push(
            Diagnostic::error(messages::CANT_RESOLVE_TYPE)
                .arg(last)
                .arg(format!("package {}", prefix.replace('/', ".")))
                .at(at),
        );
    } else {
        diagnostics.push(
            Diagnostic::error(messages::PACKAGE_DOES_NOT_EXIST)
                .arg(prefix.replace('/', "."))
                .at(at),
        );
    }
    None
}

fn package_in_module(cx: &ClassCx<'_>, module: ModuleId, package: &str) -> bool {
    let model = cx.model;
    cx.sources
        .files
        .iter()
        .any(|f| f.module == module && f.package.as_str() == package && !f.classes.is_empty())
        || model.package_exists(model.package(module, package))
        || model.package_has_resources(module, package)
}

fn check_service(
    cx: &ClassCx<'_>,
    module: ModuleId,
    service: ClassId,
    implementation: ClassId,
    at: Span,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let model = cx.model;
    let display = model
        .class_name(implementation)
        .as_str()
        .rsplit(['/', '$'])
        .next()
        .unwrap_or_default()
        .to_string();
    if model.class_module(implementation) != module {
        diagnostics.push(Diagnostic::error(messages::SERVICE_IMPLEMENTATION_NOT_IN_MODULE).at(at));
        return;
    }
    let Ok(info) = model.complete(implementation) else {
        return;
    };
    let has_provider = info.methods.iter().any(|m| {
        m.name.as_str() == "provider"
            && m.params.is_empty()
            && m.flags.contains(Flags::PUBLIC)
            && m.flags.contains(Flags::STATIC)
    });
    if has_provider {
        return;
    }
    if info.flags.contains(Flags::ABSTRACT) {
        diagnostics.push(
            Diagnostic::error(messages::SERVICE_IMPLEMENTATION_IS_ABSTRACT)
                .arg(display)
                .at(at),
        );
        return;
    }
    let inner = cx
        .sources
        .class_index(implementation)
        .map(|i| cx.sources.classes()[i].has_outer_this)
        .unwrap_or(false);
    if inner {
        diagnostics.push(
            Diagnostic::error(messages::SERVICE_IMPLEMENTATION_IS_INNER)
                .arg(display)
                .at(at),
        );
        return;
    }
    if !cx.types.is_subclass(implementation, service) {
        diagnostics.push(Diagnostic::error(messages::SERVICE_IMPLEMENTATION_NOT_SUBTYPE).at(at));
        return;
    }
    match info
        .methods
        .iter()
        .find(|m| m.name.as_str() == "<init>" && m.params.is_empty())
    {
        None => diagnostics.push(
            Diagnostic::error(messages::SERVICE_IMPLEMENTATION_NO_DEFAULT_CTOR)
                .arg(display)
                .at(at),
        ),
        Some(ctor) if !ctor.flags.contains(Flags::PUBLIC) => diagnostics.push(
            Diagnostic::error(messages::SERVICE_IMPLEMENTATION_CTOR_NOT_PUBLIC)
                .arg(display)
                .at(at),
        ),
        Some(_) => {}
    }
}

pub fn directives(
    cx: &ClassCx<'_>,
    node: &SyntaxNode,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<ModuleDirectives> {
    let md = ast::ModuleDecl::cast(node.clone())?;
    let model = cx.model;
    let file = cx.file;
    let class = &cx.sources.classes()[cx.index];
    let module = cx.sources.files[class.file].module;
    let name = Symbol::intern(&name_text(&md.name()?));
    let version = model
        .module_info(module)
        .ok()
        .flatten()
        .and_then(|i| i.version);
    let module_version = |m: ModuleId| model.module_info(m).ok().flatten().and_then(|i| i.version);
    let mut out = ModuleDirectives {
        name,
        flags: if md.is_open() { ACC_OPEN } else { 0 },
        version,
        requires: Vec::new(),
        exports: Vec::new(),
        opens: Vec::new(),
        uses: Vec::new(),
        provides: Vec::new(),
    };
    let explicit_base = md.directives().iter().any(|d| {
        matches!(d, ast::ModuleDirective::RequiresDirective(r)
            if r.name().is_some_and(|n| name_text(&n) == "java.base"))
    });
    if name.as_str() != "java.base" && !explicit_base {
        let base = model.module("java.base");
        out.requires.push((
            Symbol::intern("java.base"),
            ACC_MANDATED,
            base.and_then(module_version),
        ));
    }
    for directive in md.directives() {
        match directive {
            ast::ModuleDirective::RequiresDirective(r) => {
                let Some(n) = r.name() else { continue };
                let target = Symbol::intern(&name_text(&n));
                if out.requires.iter().any(|(m, _, _)| *m == target) {
                    continue;
                }
                let mut flags = 0u16;
                if r.is_transitive() {
                    flags |= ACC_TRANSITIVE;
                }
                if r.is_static() {
                    flags |= ACC_STATIC_PHASE;
                }
                let dep = model.module(target.as_str());
                if dep.is_some_and(|d| model.module_kind(d) == merapi_model::ModuleKind::Automatic)
                {
                    let module_suppress = crate::lint::suppressions(md.modifiers().as_ref());
                    let enabled = |name: &str| {
                        let bit = crate::lint::category_bit(name);
                        cx.sources.options.lints & bit != 0 && module_suppress & bit == 0
                    };
                    let transitive = r.is_transitive() && enabled("requires-transitive-automatic");
                    let (key, lint) = if transitive {
                        (
                            crate::lint_messages::REQUIRES_TRANSITIVE_AUTOMATIC,
                            "requires-transitive-automatic",
                        )
                    } else {
                        (
                            crate::lint_messages::REQUIRES_AUTOMATIC,
                            "requires-automatic",
                        )
                    };
                    let options = &cx.sources.options;
                    let d = Diagnostic::warning(key).at(name_span(file, &n));
                    if options.javac >= 25 {
                        diagnostics.push(d.lint(lint));
                    } else if enabled(lint) {
                        diagnostics.push(d);
                    }
                }
                out.requires
                    .push((target, flags, dep.and_then(module_version)));
            }
            ast::ModuleDirective::ExportsDirective(e) => {
                let names: Vec<ast::Name> = e.names().collect();
                if let Some(entry) =
                    package_directive(cx, module, &names, false, &out.exports, diagnostics)
                {
                    out.exports.push(entry);
                }
            }
            ast::ModuleDirective::OpensDirective(o) => {
                if md.is_open() {
                    continue;
                }
                let names: Vec<ast::Name> = o.names().collect();
                if let Some(entry) =
                    package_directive(cx, module, &names, true, &out.opens, diagnostics)
                {
                    out.opens.push(entry);
                }
            }
            ast::ModuleDirective::UsesDirective(u) => {
                let Some(n) = u.name() else { continue };
                let Some(c) = resolve_name(cx, module, &n, u.syntax(), diagnostics) else {
                    continue;
                };
                if out.uses.contains(&c) {
                    diagnostics.push(
                        Diagnostic::error(messages::DUPLICATE_USES)
                            .arg(model.class_name(c).as_str().replace(['/', '$'], "."))
                            .at(name_span(file, &n)),
                    );
                    continue;
                }
                out.uses.push(c);
            }
            ast::ModuleDirective::ProvidesDirective(p) => {
                let names: Vec<ast::Name> = p.names().collect();
                let Some((service_name, impls)) = names.split_first() else {
                    continue;
                };
                let service = resolve_name(cx, module, service_name, p.syntax(), diagnostics);
                let mut resolved = Vec::new();
                for n in impls {
                    let Some(c) = resolve_name(cx, module, n, p.syntax(), diagnostics) else {
                        continue;
                    };
                    let at = name_span(file, n);
                    if let Some(s) = service {
                        let duplicate = resolved.contains(&c)
                            || out
                                .provides
                                .iter()
                                .any(|(srv, list): &(ClassId, Vec<ClassId>)| {
                                    *srv == s && list.contains(&c)
                                });
                        if duplicate {
                            diagnostics.push(
                                Diagnostic::error(messages::DUPLICATE_PROVIDES)
                                    .arg(model.class_name(s).as_str().replace(['/', '$'], "."))
                                    .arg(model.class_name(c).as_str().replace(['/', '$'], "."))
                                    .at(at),
                            );
                            continue;
                        }
                        check_service(cx, module, s, c, at, diagnostics);
                    }
                    resolved.push(c);
                }
                if let Some(s) = service {
                    match out.provides.iter_mut().find(|(srv, _)| *srv == s) {
                        Some((_, list)) => list.extend(resolved),
                        None => out.provides.push((s, resolved)),
                    }
                }
            }
        }
    }
    Some(out)
}

fn package_directive(
    cx: &ClassCx<'_>,
    module: ModuleId,
    names: &[ast::Name],
    opens: bool,
    previous: &[(Symbol, u16, Vec<Symbol>)],
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<(Symbol, u16, Vec<Symbol>)> {
    let file = cx.file;
    let (package_name, targets) = names.split_first()?;
    let dotted = name_text(package_name);
    let package = Symbol::intern(&dotted.replace('.', "/"));
    let at = name_span(file, package_name);
    if previous.iter().any(|(p, _, _)| *p == package) {
        return None;
    }
    if !package_in_module(cx, module, package.as_str()) {
        let d = if opens {
            Diagnostic::warning(messages::PACKAGE_EMPTY_OR_NOT_FOUND).lint("opens")
        } else {
            Diagnostic::error(messages::PACKAGE_EMPTY_OR_NOT_FOUND)
        };
        diagnostics.push(d.arg(dotted).at(at));
    }
    let mut to = Vec::new();
    for t in targets {
        let target = Symbol::intern(&name_text(t));
        if !to.contains(&target) {
            to.push(target);
        }
    }
    let _ = opens;
    Some((package, 0, to))
}

pub fn structure_diagnostics(
    model: &Model,
    module: ModuleId,
    file: FileId,
    root: &ast::CompilationUnit,
    ecj: bool,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let Some(md) = root.module() else {
        return out;
    };
    let mut requires: Vec<Symbol> = Vec::new();
    let mut exports: Vec<Symbol> = Vec::new();
    let mut opens: Vec<Symbol> = Vec::new();
    for directive in md.directives() {
        match directive {
            ast::ModuleDirective::RequiresDirective(r) => {
                let Some(n) = r.name() else { continue };
                let target = Symbol::intern(&name_text(&n));
                let at = name_span(file, &n);
                if requires.contains(&target) {
                    out.push(
                        Diagnostic::error(messages::DUPLICATE_REQUIRES)
                            .arg(target.as_str())
                            .at(at),
                    );
                    continue;
                }
                requires.push(target);
                match model.module(target.as_str()) {
                    None => out.push(
                        Diagnostic::error(messages::REQUIRED_MODULE_NOT_FOUND)
                            .arg(target.as_str())
                            .at(at),
                    ),
                    Some(dep) if dep == module => out.push(
                        Diagnostic::error(messages::CYCLIC_REQUIRES)
                            .arg(target.as_str())
                            .at(at),
                    ),
                    Some(_) => {}
                }
            }
            ast::ModuleDirective::ExportsDirective(e) => {
                let names: Vec<ast::Name> = e.names().collect();
                package_structure(model, file, &names, false, &mut exports, &mut out);
            }
            ast::ModuleDirective::OpensDirective(o) => {
                if md.is_open() {
                    out.push(
                        Diagnostic::error(messages::NO_OPENS_UNLESS_STRONG)
                            .arg(md.name().map(|n| name_text(&n)).unwrap_or_default())
                            .at(Span::new(
                                file,
                                TextRange::empty(o.syntax().text_range().start()),
                            )),
                    );
                    continue;
                }
                let names: Vec<ast::Name> = o.names().collect();
                package_structure(model, file, &names, true, &mut opens, &mut out);
            }
            _ => {}
        }
    }
    if !ecj {
        let start = md.syntax().text_range().start();
        for (package, first, second) in model.visible_package_clashes(module) {
            out.push(
                Diagnostic::error(messages::PACKAGE_CLASH_FROM_REQUIRES)
                    .arg(model.module_name(module).to_string())
                    .arg(package.as_str().replace('/', "."))
                    .arg(model.module_name(first).to_string())
                    .arg(model.module_name(second).to_string())
                    .at(Span::new(file, TextRange::empty(start))),
            );
        }
    }
    out
}

fn package_structure(
    model: &Model,
    file: FileId,
    names: &[ast::Name],
    opens: bool,
    seen: &mut Vec<Symbol>,
    out: &mut Vec<Diagnostic>,
) {
    let Some((package_name, targets)) = names.split_first() else {
        return;
    };
    let dotted = name_text(package_name);
    let package = Symbol::intern(&dotted);
    if seen.contains(&package) {
        let key = if opens {
            messages::CONFLICTING_OPENS
        } else {
            messages::CONFLICTING_EXPORTS
        };
        out.push(
            Diagnostic::error(key)
                .arg(dotted)
                .at(name_span(file, package_name)),
        );
        return;
    }
    seen.push(package);
    let mut to: Vec<Symbol> = Vec::new();
    for t in targets {
        let target = Symbol::intern(&name_text(t));
        let at = name_span(file, t);
        if to.contains(&target) {
            let key = if opens {
                messages::CONFLICTING_OPENS_TO_MODULE
            } else {
                messages::CONFLICTING_EXPORTS_TO_MODULE
            };
            out.push(Diagnostic::error(key).arg(target.as_str()).at(at));
            continue;
        }
        to.push(target);
        if model.module(target.as_str()).is_none() {
            out.push(
                Diagnostic::warning(messages::TARGET_MODULE_NOT_FOUND)
                    .arg(target.as_str())
                    .at(at)
                    .lint("module"),
            );
        }
    }
}

pub fn participates_in_preview(
    model: &merapi_model::Model,
    preview: merapi_model::ClassId,
    using: merapi_model::ModuleId,
) -> bool {
    if model.class_module(preview) == using {
        return true;
    }
    model.module("java.base").is_some_and(|base| {
        base != using
            && model.exports(
                base,
                merapi_span::Symbol::intern("jdk/internal/javac"),
                using,
            )
    })
}
