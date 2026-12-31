use merapi_diag::Diagnostic;
use merapi_model::{
    ClassId, ExportsInfo, Flags, Model, ModuleId, ModuleInfo, ModuleKind, PackageAccess,
    ProvidesInfo, RequiresInfo,
};
use merapi_span::{FileId, Span, Symbol, TextRange, TextSize};
use merapi_syntax::SyntaxKind::{DOT, MODULE_KW, STATIC_KW, TRANSITIVE_KW};
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};

use crate::attr::ClassCx;
use crate::features::{Feature, Lang};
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
        flags: Flags(
            Flags::from_access(if md.is_open() { ACC_OPEN } else { 0 }).0
                | crate::enter::deprecation_flags(md.modifiers().as_ref()),
        ),
        version: None,
        requires: requires.into_boxed_slice(),
        exports: exports.into_boxed_slice(),
        opens: opens.into_boxed_slice(),
        uses: uses.into_boxed_slice(),
        provides: provides.into_boxed_slice(),
        packages: Box::new([]),
        main_class: None,
        resolution: 0,
        since: crate::ecj_deprecation::since_in(md.syntax()).map(|s| Symbol::intern(&s)),
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PackageSiteKind {
    Type,
    SingleImport,
    OnDemand,
    NameRef,
}

#[derive(Clone)]
pub struct PackageSite {
    pub kind: PackageSiteKind,
    pub full: String,
    pub ranges: Vec<TextRange>,
    pub file: FileId,
    pub west: Option<TextSize>,
    pub east: Option<TextSize>,
}

fn ecj_owner_declared(model: &Model, owner: ModuleId, subpackage: &str) -> bool {
    if owner == ModuleId::UNNAMED || model.module_kind(owner) == merapi_model::ModuleKind::Automatic
    {
        return true;
    }
    let Some(info) = model.module_info(owner).ok().flatten() else {
        return false;
    };
    let prefix = format!("{subpackage}/");
    let declared =
        |package: &Symbol| package.as_str() == subpackage || package.as_str().starts_with(&prefix);
    info.exports.iter().any(|e| declared(&e.package))
        || info.opens.iter().any(|e| declared(&e.package))
}

fn ecj_walk_fail(
    model: &Model,
    owner: ModuleId,
    segments: &[String],
    count: usize,
) -> Option<usize> {
    (0..count).find(|&j| !ecj_owner_declared(model, owner, &segments[..=j].join("/")))
}

fn ecj_candidate(
    model: &Model,
    from: ModuleId,
    segments: &[String],
    need_type: bool,
) -> Option<(usize, PackageAccess)> {
    for k in (1..segments.len()).rev() {
        if let Some(access) = model.package_access(from, &segments[..k].join("/"))
            && (!need_type
                || model
                    .find_in_any_module(&segments[..=k].join("/"))
                    .is_some())
        {
            return Some((k, access));
        }
    }
    None
}

fn ecj_invisible_package(model: &Model, from: ModuleId, site: &PackageSite) -> Option<Diagnostic> {
    let segments: Vec<String> = site.full.split('.').map(str::to_string).collect();
    let min_len = if site.kind == PackageSiteKind::OnDemand {
        1
    } else {
        2
    };
    if segments.len() < min_len || site.ranges.len() != segments.len() {
        return None;
    }
    let span_to = |j: usize| {
        let start = site.west.unwrap_or_else(|| site.ranges[0].start());
        let end = if j == segments.len() - 1 {
            site.east.unwrap_or_else(|| site.ranges[j].end())
        } else {
            site.ranges[j].end()
        };
        Span::new(site.file, TextRange::new(start, end))
    };
    let joined = |n: usize| segments[..n].join(".");
    let owner_of = |access: PackageAccess| match access {
        PackageAccess::DoesNotRead(owner)
        | PackageAccess::NotExported(owner)
        | PackageAccess::NotExportedTo(owner) => owner,
    };
    let type_not_found = |name: &str, j: usize| {
        Diagnostic::error(messages::CANT_RESOLVE_TYPE)
            .arg(name)
            .arg(String::new())
            .at(span_to(j))
    };
    let import_not_found = |name: &str, j: usize| {
        Diagnostic::error(messages::IMPORT_CANT_RESOLVE)
            .arg(name)
            .arg(String::new())
            .arg(name)
            .at(span_to(j))
    };
    let var_not_found = |name: &str, j: usize| {
        Diagnostic::error(messages::CANT_RESOLVE_VAR)
            .arg(name)
            .arg(String::new())
            .at(span_to(j))
    };
    let type_not_accessible = |name: &str, j: usize| {
        Diagnostic::error(messages::TYPE_NOT_ACCESSIBLE)
            .arg(name)
            .at(span_to(j))
    };
    let package_not_accessible = |name: &str, j: usize, owner: ModuleId| {
        Diagnostic::error(messages::PACKAGE_NOT_VISIBLE_NOT_EXPORTED)
            .arg(name)
            .arg(model.module_name(owner).to_string())
            .at(span_to(j))
    };
    let unnamed = from == ModuleId::UNNAMED;
    match site.kind {
        PackageSiteKind::OnDemand => {
            let access = model.package_access(from, &segments.join("/"))?;
            let owner = owner_of(access);
            if unnamed && matches!(access, PackageAccess::DoesNotRead(_)) {
                return Some(import_not_found(&segments[0], 0));
            }
            if unnamed && let Some(j) = ecj_walk_fail(model, owner, &segments, segments.len()) {
                return Some(import_not_found(&joined(j + 1), j));
            }
            Some(package_not_accessible(
                &joined(segments.len()),
                segments.len() - 1,
                owner,
            ))
        }
        PackageSiteKind::Type | PackageSiteKind::SingleImport => {
            let single = site.kind == PackageSiteKind::SingleImport;
            let not_found = |name: &str, j: usize| {
                if single {
                    import_not_found(name, j)
                } else {
                    type_not_found(name, j)
                }
            };
            let (k, access) = ecj_candidate(model, from, &segments, false)?;
            let owner = owner_of(access);
            let type_exists = model
                .find_in_any_module(&segments[..=k].join("/"))
                .is_some();
            if unnamed {
                if matches!(access, PackageAccess::DoesNotRead(_)) {
                    return Some(not_found(&segments[0], 0));
                }
                if let Some(j) = ecj_walk_fail(model, owner, &segments, k) {
                    return Some(not_found(&joined(j + 1), j));
                }
                if type_exists {
                    Some(type_not_accessible(&joined(k + 1), k))
                } else {
                    Some(not_found(&joined(k + 1), k))
                }
            } else if type_exists {
                Some(type_not_accessible(&joined(k + 1), k))
            } else if single {
                match ecj_walk_fail(model, owner, &segments, k) {
                    Some(j) if j >= 1 => Some(import_not_found(&joined(j + 1), j)),
                    _ => Some(package_not_accessible(&joined(k), k - 1, owner)),
                }
            } else {
                Some(type_not_found(&segments[0], 0))
            }
        }
        PackageSiteKind::NameRef => {
            let (k, access) = ecj_candidate(model, from, &segments, true)?;
            let owner = owner_of(access);
            if unnamed && matches!(access, PackageAccess::DoesNotRead(_)) {
                return Some(var_not_found(&segments[0], 0));
            }
            if let Some(j) = ecj_walk_fail(model, owner, &segments, k)
                && j >= 1
            {
                return Some(var_not_found(&joined(j + 1), j));
            }
            Some(
                Diagnostic::error(messages::TYPE_NOT_ACCESSIBLE)
                    .arg(site.full.clone())
                    .at(span_to(segments.len() - 1)),
            )
        }
    }
}

pub fn invisible_package(
    model: &Model,
    from: ModuleId,
    package: &str,
    at: Span,
    record: bool,
    ecj_site: Option<PackageSite>,
) -> Option<Diagnostic> {
    if !model.is_modular() {
        return None;
    }
    if let Some(site) = &ecj_site
        && let Some(diagnostic) = ecj_invisible_package(model, from, site)
    {
        return Some(diagnostic);
    }
    let access = model.package_access(from, package)?;
    let owner = match access {
        PackageAccess::DoesNotRead(owner)
        | PackageAccess::NotExported(owner)
        | PackageAccess::NotExportedTo(owner) => owner,
    };
    if record {
        model.note_recovered(from, owner);
    }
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

fn declared_packages(node: &SyntaxNode) -> Vec<String> {
    let module = node.ancestors().find_map(ast::ModuleDecl::cast);
    let directives = module.iter().flat_map(|m| m.directives());
    let first = directives.filter_map(|d| match d {
        ast::ModuleDirective::ExportsDirective(e) => e.names().next(),
        ast::ModuleDirective::OpensDirective(o) => o.names().next(),
        _ => None,
    });
    first.map(|n| name_text(&n).replace('.', "/")).collect()
}

fn resolve_name(
    cx: &ClassCx<'_>,
    module: ModuleId,
    name: &ast::Name,
    node: &SyntaxNode,
    implementation: bool,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<ClassId> {
    let segments = name_segments(name);
    if segments.is_empty() {
        return None;
    }
    if let Some(c) = cx.scope.resolve_dotted(&segments, node) {
        if let Some(d) = inaccessible_name(cx, name, c, implementation) {
            diagnostics.push(d);
            return None;
        }
        if !cx.sources.options.ecj.active {
            let mut attr = crate::attr::Attr::new(cx, false);
            let module = node.ancestors().find_map(ast::ModuleDecl::cast);
            attr.suppress |= crate::lint::suppressions(module.and_then(|m| m.modifiers()).as_ref());
            let at = name_span(cx.file, name);
            attr.warn_deprecated_class(c, at.range.start(), name.syntax());
            diagnostics.append(&mut attr.diags);
        }
        return Some(c);
    }
    let model = cx.model;
    let at = name_span(cx.file, name);
    let full_at = Span::new(
        cx.file,
        TextRange::new(
            name.syntax().text_range().start(),
            name.syntax().text_range().end(),
        ),
    );
    let last = segments.last().cloned().unwrap_or_default();
    if segments.len() == 1 {
        let d = match cx.sources.options.ecj.active {
            true => Diagnostic::error(messages::CANT_RESOLVE_TYPE)
                .arg(last)
                .arg(format!("module {}", model.module_name(module))),
            false => Diagnostic::error(messages::CANT_RESOLVE_TYPE_NO_LOCATION).arg(last),
        };
        diagnostics.push(d.at(at));
        return None;
    }
    let prefix = segments[..segments.len() - 1].join("/");
    let has_sources = cx
        .sources
        .files
        .iter()
        .any(|f| f.module == module && f.package.as_str() == prefix);
    let ecj_site = cx.sources.options.ecj.active.then(|| {
        let ranges = name
            .segments()
            .map(|token| token.text_range())
            .collect::<Vec<_>>();
        PackageSite {
            kind: PackageSiteKind::Type,
            full: segments.join("."),
            ranges,
            file: cx.file,
            west: None,
            east: None,
        }
    });
    if let Some(d) = invisible_package(model, module, &prefix, full_at, true, ecj_site) {
        diagnostics.push(d);
    } else if cx.sources.options.ecj.active {
        let known = |package: &str| {
            let below = |p: &str| {
                let rest = p.strip_prefix(package);
                rest.is_some_and(|r| r.is_empty() || r.starts_with('/'))
            };
            let mut files = cx.sources.files.iter().filter(|f| f.module == module);
            files.any(|f| below(f.package.as_str()))
                || declared_packages(node).iter().any(|p| below(p))
                || model.package_exists(model.lookup_package(module, package))
        };
        let unknown = (1..segments.len()).find(|&n| !known(&segments[..n].join("/")));
        let count = unknown.unwrap_or(segments.len());
        let tokens: Vec<_> = name.segments().collect();
        let end = tokens
            .get(count - 1)
            .map_or(at.range.end(), |t| t.text_range().end());
        let start = tokens
            .first()
            .map_or(at.range.start(), |t| t.text_range().start());
        diagnostics.push(
            Diagnostic::error(messages::CANT_RESOLVE_TYPE)
                .arg(segments[..count].join("."))
                .arg(String::new())
                .at(Span::new(cx.file, TextRange::new(start, end))),
        );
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

fn package_in_module(
    cx: &ClassCx<'_>,
    module: ModuleId,
    package: &str,
    resources: bool,
    ecj: bool,
) -> bool {
    let model = cx.model;
    cx.sources.files.iter().any(|f| {
        f.module == module
            && f.package.as_str() == package
            && !f.classes.is_empty()
            && (ecj
                || f.path
                    .file_name()
                    .is_none_or(|name| name != "package-info.java"))
    }) || model.package_exists(model.package(module, package))
        || resources
            && if ecj {
                model.package_has_files(module, package)
            } else {
                model.package_has_resources(module, package)
            }
}

fn dotted_name(model: &Model, class: ClassId) -> String {
    model.class_name(class).as_str().replace(['/', '$'], ".")
}

fn shown_class(cx: &ClassCx<'_>, class: ClassId) -> String {
    if cx.sources.options.ecj.active {
        dotted_name(cx.model, class)
    } else if cx.sources.syms.raw {
        cx.sources.canonical_name(cx.model, class)
    } else {
        cx.types.class_display(class)
    }
}

fn shown_location(cx: &ClassCx<'_>, class: ClassId) -> String {
    match cx.sources.outer_class(cx.model, class) {
        Some(outer) => shown_class(cx, outer),
        None => {
            let name = cx.model.class_name(class);
            match name.as_str().rsplit_once('/') {
                Some((package, _)) => package.replace('/', "."),
                None => "unnamed package".to_string(),
            }
        }
    }
}

fn inaccessible_name(
    cx: &ClassCx<'_>,
    name: &ast::Name,
    class: ClassId,
    implementation: bool,
) -> Option<Diagnostic> {
    let model = cx.model;
    let ecj = cx.sources.options.ecj.active;
    let module = cx.sources.files[cx.sources.classes()[cx.index].file].module;
    let segments: Vec<_> = name.segments().collect();
    let mut named = vec![class];
    let mut current = class;
    while named.len() < segments.len()
        && let Some(outer) = cx.sources.outer_class(model, current)
    {
        named.push(outer);
        current = outer;
    }
    for (depth, &c) in named.iter().enumerate().rev() {
        if implementation && !ecj && model.class_module(c) == module {
            continue;
        }
        let flags = cx.sources.type_access_flags(model, c)?;
        if flags.contains(Flags::PUBLIC) {
            continue;
        }
        let end = segments.len() - 1 - depth;
        if ecj {
            let shown: Vec<String> = segments[..=end]
                .iter()
                .map(|t| ast::token_name(t).to_string())
                .collect();
            let range = TextRange::new(
                segments[0].text_range().start(),
                segments[end].text_range().end(),
            );
            return Some(
                Diagnostic::error(messages::ECJ_TYPE_NOT_VISIBLE)
                    .arg(shown.join("."))
                    .at(Span::new(cx.file, range)),
            );
        }
        let key = if flags.contains(Flags::PRIVATE) {
            messages::PRIVATE_ACCESS
        } else if flags.contains(Flags::PROTECTED) {
            messages::PROTECTED_ACCESS
        } else {
            messages::CLASS_NOT_PUBLIC
        };
        let at = name
            .syntax()
            .children_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| {
                t.kind() == DOT && t.text_range().end() <= segments[end].text_range().start()
            })
            .last()
            .map_or(segments[end].text_range(), |t| t.text_range());
        return Some(
            Diagnostic::error(key)
                .arg(shown_class(cx, c))
                .arg(shown_location(cx, c))
                .at(Span::new(cx.file, at)),
        );
    }
    None
}

fn check_service(
    cx: &ClassCx<'_>,
    module: ModuleId,
    service: Option<ClassId>,
    implementation: ClassId,
    at: Span,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let model = cx.model;
    let ecj = cx.sources.options.ecj.active;
    let display = shown_class(cx, implementation);
    if ecj && model.class_module(implementation) != module {
        diagnostics.push(
            Diagnostic::error(messages::SERVICE_IMPLEMENTATION_NOT_IN_MODULE)
                .arg(display)
                .at(at),
        );
        return;
    }
    let Ok(info) = model.complete(implementation) else {
        return;
    };
    if !ecj
        && cx
            .sources
            .type_access_flags(model, implementation)
            .is_some_and(|flags| !flags.contains(Flags::PUBLIC))
    {
        diagnostics.push(
            Diagnostic::error(messages::NOT_DEF_PUBLIC)
                .arg(display.clone())
                .arg(shown_location(cx, implementation))
                .at(at),
        );
    }
    let inner = cx.sources.outer_class(model, implementation).is_some()
        && !cx.sources.static_member_type(model, implementation);
    if ecj && info.flags.contains(Flags::ENUM) {
        diagnostics.push(
            Diagnostic::error(crate::ecj_messages::INVALID_SERVICE_IMPL_TYPE)
                .arg(display)
                .at(at),
        );
        return;
    }
    if ecj && inner {
        diagnostics.push(
            Diagnostic::error(crate::ecj_messages::NESTED_SERVICE_IMPL)
                .arg(display)
                .at(at),
        );
        return;
    }
    let provider = info.methods.iter().find(|m| {
        m.name.as_str() == "provider"
            && m.params.is_empty()
            && m.flags.contains(Flags::PUBLIC)
            && m.flags.contains(Flags::STATIC)
    });
    let is_service =
        |class: ClassId| service.is_none_or(|s| class == s || cx.types.is_subclass(class, s));
    let shown_service = || service.map_or_else(String::new, |s| cx.types.class_display(s));
    if let Some(provider) = provider {
        let returned = cx.types.erasure(&provider.ret).class_id();
        if returned.is_some_and(is_service) {
            return;
        }
        diagnostics.push(
            Diagnostic::error(messages::SERVICE_PROVIDER_RETURN_NOT_SUBTYPE)
                .arg(cx.types.display(&provider.ret))
                .arg(shown_service())
                .at(at),
        );
        return;
    }
    if !is_service(implementation) {
        diagnostics.push(
            Diagnostic::error(messages::SERVICE_IMPLEMENTATION_NOT_SUBTYPE)
                .arg(cx.types.class_display(implementation))
                .arg(shown_service())
                .at(at),
        );
        if !ecj {
            return;
        }
    }
    if info.flags.contains(Flags::ABSTRACT) {
        let key = match ecj {
            true => crate::ecj_messages::ABSTRACT_SERVICE_IMPLEMENTATION,
            false => messages::SERVICE_IMPLEMENTATION_IS_ABSTRACT,
        };
        diagnostics.push(Diagnostic::error(key).arg(display).at(at));
        return;
    }
    if inner {
        diagnostics.push(
            Diagnostic::error(messages::SERVICE_IMPLEMENTATION_IS_INNER)
                .arg(display)
                .at(at),
        );
        return;
    }
    let constructor = info
        .methods
        .iter()
        .find(|m| m.name.as_str() == "<init>" && m.params.is_empty());
    let key = match constructor {
        Some(ctor) if ctor.flags.contains(Flags::PUBLIC) => return,
        Some(_) if ecj => crate::ecj_messages::SERVICE_IMPL_DEFAULT_CONSTRUCTOR_NOT_PUBLIC,
        Some(_) => messages::SERVICE_IMPLEMENTATION_CTOR_NOT_PUBLIC,
        None => messages::SERVICE_IMPLEMENTATION_NO_DEFAULT_CTOR,
    };
    diagnostics.push(Diagnostic::error(key).arg(display).at(at));
}

fn java_base_modifiers(
    file: FileId,
    directive: &ast::RequiresDirective,
    lang: Lang,
) -> Option<Diagnostic> {
    let transitive = directive.is_transitive();
    let is_static = directive.is_static();
    let range = directive.syntax().text_range();
    if lang.ecj {
        let key = if is_static {
            crate::ecj_messages::MODIFIER_ON_REQUIRES_JAVA_BASE
        } else if transitive && !Feature::JavaBaseTransitive.allowed_in(lang.source) {
            crate::ecj_messages::MODIFIER_TRANSITIVE_ON_REQUIRES_JAVA_BASE_BELOW_25
        } else {
            return None;
        };
        let start = directive
            .syntax()
            .children_with_tokens()
            .filter_map(|e| e.into_token())
            .find(|t| matches!(t.kind(), STATIC_KW | TRANSITIVE_KW))?;
        return Some(Diagnostic::error(key).at(Span::new(
            file,
            TextRange::new(
                start.text_range().start(),
                directive.name()?.syntax().text_range().end(),
            ),
        )));
    }
    if lang.source < 10 {
        return None;
    }
    let at = Span::new(file, TextRange::empty(range.start()));
    if is_static {
        return Some(
            Diagnostic::error(messages::MOD_NOT_ALLOWED_HERE)
                .arg("static")
                .at(at),
        );
    }
    if !transitive {
        return None;
    }
    if lang.javac < 23 {
        return Some(
            Diagnostic::error(messages::MODIFIER_NOT_ALLOWED_HERE_REQUIRES)
                .arg("transitive")
                .at(at),
        );
    }
    lang.check(Feature::JavaBaseTransitive, at)
}

fn requires_itself(
    model: &Model,
    module: ModuleId,
    required: ModuleId,
    cut: &[(ModuleId, ModuleId)],
    ecj: bool,
) -> bool {
    let mut seen = vec![required];
    let mut index = 0;
    while let Some(&current) = seen.get(index) {
        index += 1;
        if current == module {
            return true;
        }
        if ecj {
            for dep in model.added_reads(current) {
                if model.in_graph(dep) && !seen.contains(&dep) {
                    seen.push(dep);
                }
            }
        }
        if model.module_kind(current) == ModuleKind::Automatic {
            continue;
        }
        let Ok(Some(info)) = model.module_info(current) else {
            continue;
        };
        for r in &info.requires {
            if let Some(dep) = model.module(r.module.as_str())
                && model.in_graph(dep)
                && !cut.contains(&(current, dep))
                && !seen.contains(&dep)
            {
                seen.push(dep);
            }
        }
    }
    false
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
    let version = cx.sources.options.module_version.or_else(|| {
        (model.module_kind(module) == ModuleKind::Source)
            .then(|| {
                model
                    .module_info(module)
                    .ok()
                    .flatten()
                    .and_then(|i| i.version)
            })
            .flatten()
    });
    let module_version = |m: ModuleId| model.module_info(m).ok().flatten().and_then(|i| i.version);
    let ecj = cx.sources.options.ecj.active;
    let is_enum = |class: ClassId| {
        model
            .complete(class)
            .is_ok_and(|info| info.flags.contains(Flags::ENUM))
    };
    let type_span = |name: &ast::Name| match ecj {
        true => Span::new(file, name.syntax().text_range()),
        false => name_span(file, name),
    };
    let directive_start =
        |node: &SyntaxNode| Span::new(file, TextRange::empty(node.text_range().start()));
    let mut provided: Vec<(ClassId, ClassId, Span)> = Vec::new();
    let first = diagnostics.len();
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
                if cx.sources.options.ecj.active {
                    if let Some(dep) = dep {
                        let at = Span::new(file, crate::unused::trimmed_range(n.syntax()));
                        ecj_required_module(cx, dep, target, at, diagnostics);
                    }
                } else if let Some(d) = dep.and_then(|d| deprecated_module(cx, d, &md)) {
                    diagnostics.push(d.arg(target.as_str()).at(name_span(file, &n)));
                } else if dep
                    .is_some_and(|d| model.module_kind(d) == merapi_model::ModuleKind::Automatic)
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
                let Some(c) = resolve_name(cx, module, &n, u.syntax(), false, diagnostics) else {
                    continue;
                };
                if is_enum(c) {
                    diagnostics.push(
                        Diagnostic::error(messages::SERVICE_DEFINITION_IS_ENUM)
                            .arg(shown_class(cx, c))
                            .at(type_span(&n)),
                    );
                    if !ecj {
                        continue;
                    }
                }
                if out.uses.contains(&c) {
                    let at = match ecj {
                        true => type_span(&n),
                        false => directive_start(u.syntax()),
                    };
                    diagnostics.push(
                        Diagnostic::error(messages::DUPLICATE_USES)
                            .arg(shown_class(cx, c))
                            .at(at),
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
                let service =
                    resolve_name(cx, module, service_name, p.syntax(), false, diagnostics);
                if service.is_none() && ecj {
                    continue;
                }
                let repeated = service.filter(|s| out.provides.iter().any(|(srv, _)| srv == s));
                if let Some(s) = service
                    && ecj
                    && is_enum(s)
                {
                    diagnostics.push(
                        Diagnostic::error(messages::SERVICE_DEFINITION_IS_ENUM)
                            .arg(shown_class(cx, s))
                            .at(type_span(service_name)),
                    );
                }
                let repeated = repeated.map(|s| {
                    Diagnostic::error(messages::REPEATED_PROVIDES_FOR_SERVICE)
                        .arg(shown_class(cx, s))
                        .at(type_span(service_name))
                });
                let (before, after) = match ecj {
                    true => (None, repeated),
                    false => (repeated, None),
                };
                diagnostics.extend(before);
                let mut resolved = Vec::new();
                for n in impls {
                    let Some(c) = resolve_name(cx, module, n, p.syntax(), true, diagnostics) else {
                        continue;
                    };
                    let at = type_span(n);
                    let duplicate = resolved.contains(&c)
                        || !ecj
                            && out
                                .provides
                                .iter()
                                .any(|(srv, list): &(ClassId, Vec<ClassId>)| {
                                    Some(*srv) == service && list.contains(&c)
                                });
                    if !(duplicate && ecj) {
                        check_service(cx, module, service, c, at, diagnostics);
                    }
                    if duplicate {
                        let shown = service.map_or_else(String::new, |s| shown_class(cx, s));
                        diagnostics.push(
                            Diagnostic::error(messages::DUPLICATE_PROVIDES)
                                .arg(shown)
                                .arg(shown_class(cx, c))
                                .at(at),
                        );
                        continue;
                    }
                    resolved.push(c);
                }
                diagnostics.extend(after);
                if let Some(s) = service {
                    let start = directive_start(p.syntax());
                    provided.extend(resolved.iter().map(|&c| (s, c, start)));
                    match out.provides.iter_mut().find(|(srv, _)| *srv == s) {
                        Some((_, list)) => list.extend(resolved),
                        None => out.provides.push((s, resolved)),
                    }
                }
            }
        }
    }
    if !ecj {
        unused_services(cx, module, &out, &provided, diagnostics);
        if cx.sources.options.javac < 26 {
            diagnostics[first..].sort_by_key(|d| matches!(d.lint, Some("deprecation" | "removal")));
        }
        module_name_choice(cx, &md, diagnostics);
    }
    Some(out)
}

fn unused_services(
    cx: &ClassCx<'_>,
    module: ModuleId,
    directives: &ModuleDirectives,
    provided: &[(ClassId, ClassId, Span)],
    diagnostics: &mut Vec<Diagnostic>,
) {
    let model = cx.model;
    for &(service, implementation, at) in provided {
        if model.class_module(implementation) != module {
            diagnostics.push(
                Diagnostic::error(messages::SERVICE_IMPLEMENTATION_NOT_IN_MODULE)
                    .arg(
                        model
                            .module_name(model.class_module(implementation))
                            .to_string(),
                    )
                    .at(at),
            );
        }
        if model.class_module(service) != module || directives.uses.contains(&service) {
            continue;
        }
        let name = model.class_name(service);
        let package = name.as_str().rsplit_once('/').map_or("", |(p, _)| p);
        if directives
            .exports
            .iter()
            .any(|(exported, _, _)| exported.as_str() == package)
        {
            continue;
        }
        diagnostics.push(
            Diagnostic::warning(crate::lint_messages::SERVICE_PROVIDED_BUT_NOT_EXPORTED_OR_USED)
                .arg(shown_class(cx, service))
                .at(at),
        );
    }
}

fn module_name_choice(
    cx: &ClassCx<'_>,
    module: &ast::ModuleDecl,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(name) = module.name() else {
        return;
    };
    let mut attr = crate::attr::Attr::new(cx, false);
    attr.suppress |= crate::lint::suppressions(module.modifiers().as_ref());
    let mut dot = None;
    let mut components = Vec::new();
    for token in name.syntax().children_with_tokens() {
        let Some(token) = token.into_token().filter(|t| !t.kind().is_trivia()) else {
            continue;
        };
        if token.kind() == DOT {
            dot = Some(token.text_range().start());
            continue;
        }
        let at = dot.unwrap_or(token.text_range().start());
        components.push((ast::token_name(&token).to_string(), at));
    }
    for (component, at) in components.into_iter().rev() {
        if component.ends_with(|c: char| c.is_numeric()) {
            attr.warn(
                "module",
                crate::lint_messages::POOR_CHOICE_FOR_MODULE_NAME,
                Span::new(cx.file, TextRange::empty(at)),
                &[component],
            );
        }
    }
    diagnostics.append(&mut attr.diags);
}

fn deprecated_module(
    cx: &ClassCx<'_>,
    required: ModuleId,
    by: &ast::ModuleDecl,
) -> Option<Diagnostic> {
    use crate::lint_messages as lm;
    let flags = effective_module_info(cx.model, cx.sources, required)?.flags;
    let mods = by.modifiers();
    let (key, category) = if flags.contains(Flags::DEPRECATED_REMOVAL) {
        (lm::HAS_BEEN_DEPRECATED_FOR_REMOVAL_MODULE, "removal")
    } else if flags.contains(Flags::DEPRECATED)
        && !crate::enter::has_annotation(mods.as_ref(), "Deprecated")
    {
        (lm::HAS_BEEN_DEPRECATED_MODULE, "deprecation")
    } else {
        return None;
    };
    let bit = crate::lint::category_bit(category);
    let suppressed = crate::lint::suppressions(mods.as_ref()) & bit != 0;
    (!suppressed).then(|| Diagnostic::warning(key).lint(category))
}

fn ecj_required_module(
    cx: &ClassCx<'_>,
    required: ModuleId,
    name: Symbol,
    at: Span,
    diagnostics: &mut Vec<Diagnostic>,
) {
    use crate::ecj_messages as em;
    let model = cx.model;
    if model.is_named_after_file(required) {
        diagnostics.push(
            Diagnostic::warning(em::UNSTABLE_AUTOMATIC_MODULE)
                .arg(name.as_str())
                .at(at),
        );
    }
    let Some(info) = effective_module_info(model, cx.sources, required) else {
        return;
    };
    if !info.flags.contains(Flags::DEPRECATED) {
        return;
    }
    let since = info.since.filter(|_| cx.sources.options.source >= 9);
    let key = match (info.flags.contains(Flags::DEPRECATED_REMOVAL), since) {
        (false, None) => em::DEPRECATED_MODULE,
        (false, Some(_)) => em::DEPRECATED_MODULE_SINCE,
        (true, None) => em::REMOVED_MODULE,
        (true, Some(_)) => em::REMOVED_MODULE_SINCE,
    };
    let mut d = Diagnostic::warning(key).arg(name.as_str()).at(at);
    d.args.extend(since.map(|s| s.to_string()));
    diagnostics.push(d);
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
    if !package_in_module(
        cx,
        module,
        package.as_str(),
        opens || cx.sources.options.ecj.active,
        cx.sources.options.ecj.active,
    ) {
        let d = if opens {
            let enabled = {
                let module = package_name
                    .syntax()
                    .ancestors()
                    .find_map(ast::ModuleDecl::cast);
                let mods = module.and_then(|m| m.modifiers());
                let bit = crate::lint::category_bit("opens");
                cx.sources.options.lints & bit != 0
                    && crate::lint::suppressions(mods.as_ref()) & bit == 0
            };
            let ecj = cx.sources.options.ecj.active;
            let tagged = !ecj && cx.sources.options.javac >= 25;
            if !ecj && !tagged && !enabled {
                None
            } else {
                let key = if ecj {
                    messages::PACKAGE_EMPTY_OR_NOT_FOUND
                } else {
                    messages::WARN_PACKAGE_EMPTY_OR_NOT_FOUND
                };
                let d = Diagnostic::warning(key);
                Some(if tagged { d.lint("opens") } else { d })
            }
        } else {
            Some(Diagnostic::error(messages::PACKAGE_EMPTY_OR_NOT_FOUND))
        };
        diagnostics.extend(d.map(|d| d.arg(dotted).at(at)));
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
    lang: Lang,
    whole_graph: bool,
    cut: &mut Vec<(ModuleId, ModuleId)>,
) -> Vec<Diagnostic> {
    let parts = structure_diagnostics_parts(model, module, file, root, lang, whole_graph, cut);
    let mut out = parts.directives;
    out.extend(parts.unobservable);
    out.extend(parts.cycles);
    out.extend(parts.clashes);
    out
}

pub struct StructureParts {
    pub directives: Vec<Diagnostic>,
    pub unobservable: Vec<Diagnostic>,
    pub cycles: Vec<Diagnostic>,
    pub clashes: Vec<Diagnostic>,
}

pub fn structure_diagnostics_parts(
    model: &Model,
    module: ModuleId,
    file: FileId,
    root: &ast::CompilationUnit,
    lang: Lang,
    whole_graph: bool,
    cut: &mut Vec<(ModuleId, ModuleId)>,
) -> StructureParts {
    let ecj = lang.ecj;
    let mut out = Vec::new();
    let mut clashes = Vec::new();
    let Some(md) = root.module() else {
        return StructureParts {
            directives: out,
            unobservable: Vec::new(),
            cycles: Vec::new(),
            clashes,
        };
    };
    let mut requires: Vec<Symbol> = Vec::new();
    let mut exports: Vec<(Symbol, Vec<Symbol>)> = Vec::new();
    let mut opens: Vec<(Symbol, Vec<Symbol>)> = Vec::new();
    let mut unobservable: Vec<Symbol> = Vec::new();
    let mut cycles: Vec<Diagnostic> = Vec::new();
    let resolved = model.in_graph(module);
    if ecj
        && let Some(name) = md.name()
        && crate::enter::modifier_flags(md.modifiers().as_ref()).0 != 0
    {
        out.push(
            Diagnostic::error(crate::ecj_messages::ILLEGAL_MODIFIER_FOR_MODULE)
                .arg(name_text(&name))
                .at(Span::new(file, name.syntax().text_range())),
        );
    }
    for directive in md.directives() {
        match directive {
            ast::ModuleDirective::RequiresDirective(r) => {
                let Some(n) = r.name() else { continue };
                let target = Symbol::intern(&name_text(&n));
                let at = name_span(file, &n);
                if requires.contains(&target) && (ecj || model.module(target.as_str()).is_some()) {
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
                    Some(dep) => {
                        if ecj && resolved && !model.in_graph(dep) {
                            out.push(
                                Diagnostic::error(messages::REQUIRED_MODULE_NOT_FOUND)
                                    .arg(target.as_str())
                                    .at(at),
                            );
                            continue;
                        }
                        if target.as_str() == "java.base" {
                            out.extend(java_base_modifiers(file, &r, lang));
                        }
                        if !model.in_graph(dep) {
                            if resolved {
                                unobservable.push(target);
                            }
                        } else if requires_itself(model, module, dep, cut, ecj) {
                            let key = match ecj {
                                true => crate::ecj_messages::CYCLIC_MODULE_DEPENDENCY,
                                false => messages::CYCLIC_REQUIRES,
                            };
                            let mut d = Diagnostic::error(key);
                            if ecj {
                                cut.push((module, dep));
                                d = d.arg(model.module_name(module).to_string());
                            }
                            cycles.push(d.arg(target.as_str()).at(at));
                        }
                    }
                }
            }
            ast::ModuleDirective::ExportsDirective(e) => {
                let names: Vec<ast::Name> = e.names().collect();
                package_structure(model, file, &names, false, ecj, &mut exports, &mut out);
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
                    if ecj {
                        continue;
                    }
                }
                let names: Vec<ast::Name> = o.names().collect();
                package_structure(model, file, &names, true, ecj, &mut opens, &mut out);
            }
            _ => {}
        }
    }
    let mut unobservable_diagnostics = Vec::new();
    if let Some(keyword) = md
        .syntax()
        .children_with_tokens()
        .find(|e| e.kind() == MODULE_KW)
    {
        let at = Span::new(file, TextRange::empty(keyword.text_range().start()));
        unobservable_diagnostics.extend(unobservable.iter().map(|name| {
            Diagnostic::error(messages::REQUIRED_MODULE_NOT_FOUND)
                .arg(name.as_str())
                .at(at)
        }));
    }
    if ecj {
        let sets = model.visible_package_clash_sets(module);
        if !sets.is_empty() {
            for directive in md.directives() {
                let ast::ModuleDirective::RequiresDirective(r) = directive else {
                    continue;
                };
                let Some(n) = r.name() else { continue };
                let Some(target) = model.module(&name_text(&n)) else {
                    continue;
                };
                let mut candidates = vec![target];
                if r.is_transitive() {
                    candidates.extend(model.transitive_required_modules(target));
                }
                for candidate in candidates {
                    for (package, mods) in &sets {
                        if mods.contains(&candidate) {
                            clashes.push(
                                Diagnostic::error(
                                    crate::ecj_messages::CONFLICTING_PACKAGE_FROM_MODULES,
                                )
                                .arg(package.as_str().replace('/', "."))
                                .arg(
                                    mods.iter()
                                        .map(|m| model.module_name(*m).to_string())
                                        .collect::<Vec<_>>()
                                        .join(", "),
                                )
                                .at(Span::new(
                                    file,
                                    TextRange::new(
                                        r.syntax().text_range().start(),
                                        n.syntax().text_range().end(),
                                    ),
                                )),
                            );
                        }
                    }
                }
            }
        }
    } else {
        let start = md.syntax().text_range().start();
        for (package, first, second) in model.visible_package_clashes(module, whole_graph) {
            clashes.push(
                Diagnostic::error(messages::PACKAGE_CLASH_FROM_REQUIRES)
                    .arg(model.module_name(module).to_string())
                    .arg(package.as_str().replace('/', "."))
                    .arg(model.module_name(first).to_string())
                    .arg(model.module_name(second).to_string())
                    .at(Span::new(file, TextRange::empty(start))),
            );
        }
    }
    let resolved = out
        .iter()
        .chain(&unobservable_diagnostics)
        .chain(&cycles)
        .all(|d| d.severity == merapi_diag::Severity::Warning);
    if whole_graph && !ecj && !resolved {
        out.retain(|d| d.key != messages::TARGET_MODULE_NOT_FOUND);
    }
    StructureParts {
        directives: out,
        unobservable: unobservable_diagnostics,
        cycles,
        clashes,
    }
}

fn class_type_segments(ct: &ast::ClassType, out: &mut Vec<merapi_syntax::SyntaxToken>) {
    if let Some(q) = ct.qualifier() {
        class_type_segments(&q, out);
        if let Some(t) = ct.name() {
            out.push(t);
        }
    } else if let Some(n) = ct.syntax().children().find_map(ast::NameExpr::cast) {
        if let Some(t) = n.name() {
            out.push(t);
        }
    } else if let Some(t) = ct.name() {
        out.push(t);
    }
}

pub fn ecj_package_conflicts(
    model: &Model,
    module: ModuleId,
    file: FileId,
    root: &ast::CompilationUnit,
) -> Vec<Diagnostic> {
    let mut out: Vec<Diagnostic> = Vec::new();
    let package_name = |segments: &[merapi_syntax::SyntaxToken]| -> String {
        segments
            .iter()
            .map(|t| ast::token_name(t).to_string())
            .collect::<Vec<_>>()
            .join(".")
    };
    if let Some(package_decl) = root.package()
        && let Some(name) = package_decl.name()
    {
        let segments: Vec<merapi_syntax::SyntaxToken> = name.segments().collect();
        if !segments.is_empty() {
            let dotted = package_name(&segments);
            let internal = Symbol::intern(&dotted.replace('.', "/"));
            let others = model.accessible_exporters(module, internal);
            if !others.is_empty() {
                let range = TextRange::new(
                    segments[0].text_range().start(),
                    segments[segments.len() - 1].text_range().end(),
                );
                out.push(
                    Diagnostic::error(crate::ecj_messages::CONFLICTING_PACKAGE_FROM_OTHER_MODULES)
                        .arg(dotted)
                        .arg(
                            others
                                .iter()
                                .map(|m| model.module_name(*m).to_string())
                                .collect::<Vec<_>>()
                                .join(", "),
                        )
                        .at(Span::new(file, range)),
                );
            }
        }
    }
    out
}

pub fn ecj_clash_uses(
    model: &Model,
    module: ModuleId,
    file: FileId,
    root: &ast::CompilationUnit,
    clashes: &[(Symbol, Vec<ModuleId>)],
) -> Vec<Diagnostic> {
    let mut out: Vec<Diagnostic> = Vec::new();
    if !clashes.is_empty() {
        let by_package: std::collections::HashMap<String, String> = clashes
            .iter()
            .map(|(package, mods)| {
                (
                    package.as_str().to_string(),
                    mods.iter()
                        .map(|m| match *m {
                            ModuleId::UNNAMED => "<unnamed>".to_string(),
                            m => model.module_name(m).to_string(),
                        })
                        .collect::<Vec<_>>()
                        .join(", "),
                )
            })
            .collect();
        let clash_at = |segments: &[merapi_syntax::SyntaxToken],
                        limit: usize|
         -> Option<(String, String, TextRange)> {
            for k in (1..=limit.min(segments.len())).rev() {
                let internal = segments[..k]
                    .iter()
                    .map(|t| ast::token_name(t).to_string())
                    .collect::<Vec<_>>()
                    .join("/");
                if let Some(mods) = by_package.get(&internal) {
                    let range = TextRange::new(
                        segments[0].text_range().start(),
                        segments[k - 1].text_range().end(),
                    );
                    return Some((internal.replace('/', "."), mods.clone(), range));
                }
                if model.package_exists(model.lookup_package(module, &internal)) {
                    return None;
                }
            }
            None
        };
        for import in root.imports() {
            if import.is_module() {
                continue;
            }
            let Some(name) = import.name() else {
                continue;
            };
            let segments: Vec<merapi_syntax::SyntaxToken> = name.segments().collect();
            if segments.is_empty() {
                continue;
            }
            let limit = if import.is_on_demand() {
                segments.len()
            } else {
                segments.len() - 1
            };
            if let Some((dotted, mods, range)) = clash_at(&segments, limit) {
                let range = if import.is_on_demand() {
                    TextRange::new(
                        range.start(),
                        segments[segments.len() - 1].text_range().end(),
                    )
                } else {
                    range
                };
                out.push(
                    Diagnostic::error(crate::ecj_messages::CONFLICTING_PACKAGE_FROM_MODULES)
                        .arg(dotted)
                        .arg(mods)
                        .at(Span::new(file, range)),
                );
            }
        }
        for node in root.syntax().descendants() {
            if node.kind() != merapi_syntax::SyntaxKind::CLASS_TYPE {
                continue;
            }
            let Some(ct) = ast::ClassType::cast(node.clone()) else {
                continue;
            };
            if ct.qualifier().is_none()
                || std::iter::successors(Some(ct.clone()), |t| t.qualifier())
                    .any(|t| t.type_arguments().is_some())
            {
                continue;
            }
            if node
                .parent()
                .is_some_and(|p| p.kind() == merapi_syntax::SyntaxKind::CLASS_TYPE)
            {
                continue;
            }
            let mut segments = Vec::new();
            class_type_segments(&ct, &mut segments);
            if segments.len() < 2 {
                continue;
            }
            if let Some((dotted, mods, range)) = clash_at(&segments, segments.len() - 1) {
                out.push(
                    Diagnostic::error(crate::ecj_messages::CONFLICTING_PACKAGE_FROM_MODULES)
                        .arg(dotted)
                        .arg(mods)
                        .at(Span::new(file, range)),
                );
            }
        }
    }
    out.sort_by_key(|d| {
        d.primary
            .as_ref()
            .map(|l| l.span.range.start())
            .unwrap_or_default()
    });
    out
}

fn package_structure(
    model: &Model,
    file: FileId,
    names: &[ast::Name],
    opens: bool,
    ecj: bool,
    seen: &mut Vec<(Symbol, Vec<Symbol>)>,
    out: &mut Vec<Diagnostic>,
) {
    let Some((package_name, targets)) = names.split_first() else {
        return;
    };
    let dotted = name_text(package_name);
    let package = Symbol::intern(&dotted);
    let earlier = seen.iter().position(|(p, _)| *p == package);
    if earlier.is_some() {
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
        if ecj {
            return;
        }
    }
    let at = earlier.unwrap_or_else(|| {
        seen.push((package, Vec::new()));
        seen.len() - 1
    });
    let to = &mut seen[at].1;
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
