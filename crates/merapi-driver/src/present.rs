use std::collections::{HashMap, HashSet};

use merapi_check::annotate::{ClassAnnotations, TypeTarget};
use merapi_check::ir::ClassUnit;
use merapi_check::{NestKind, Sources};
use merapi_model::{ClassId, Flags, Model, ModuleId};
use merapi_span::FileId;
use merapi_syntax::SyntaxKind;

struct Scan<'a> {
    model: &'a Model,
    sources: &'a Sources,
    units: &'a HashMap<ClassId, &'a ClassUnit>,
    found: Vec<ClassId>,
    seen: HashSet<ClassId>,
    binary: HashMap<ClassId, Option<Vec<ClassId>>>,
}

impl Scan<'_> {
    fn add(&mut self, class: ClassId) {
        if self.seen.insert(class) {
            self.found.push(class);
        }
    }

    fn declared(&mut self, class: ClassId) -> Option<Vec<ClassId>> {
        if let Some(unit) = self.units.get(&class) {
            return Some(unit.annotations.class.iter().map(|c| c.ty).collect());
        }
        if self.sources.class_index(class).is_some() {
            return None;
        }
        if let Some(known) = self.binary.get(&class) {
            return known.clone();
        }
        let module = self.model.class_module(class);
        let read = self
            .model
            .class_file_annotation_types(class)
            .and_then(|names| {
                names
                    .iter()
                    .map(|n| self.model.find_class(module, n.as_str()))
                    .collect::<Option<Vec<ClassId>>>()
            });
        self.binary.insert(class, read.clone());
        read
    }

    fn plain_class(&self, class: ClassId) -> Option<bool> {
        let flags = self.model.complete(class).ok()?.flags;
        Some(
            !flags.contains(Flags::INTERFACE) && !flags.contains(Flags::ENUM) && {
                !flags.contains(Flags::RECORD)
            },
        )
    }

    fn inherited(&self, annotation: ClassId) -> Option<bool> {
        Some(
            self.model
                .complete(annotation)
                .ok()?
                .annotation_meta
                .inherited,
        )
    }

    fn all_annotation_mirrors(&mut self, class: ClassId, own: &[ClassId]) -> Option<Vec<ClassId>> {
        let mut annotations = own.to_vec();
        let mut current = class;
        let object = self.model.object_class();
        while self.plain_class(current)? {
            let Some(superclass) = self
                .model
                .complete(current)
                .ok()?
                .superclass
                .as_ref()
                .map(|t| t.class_id())
            else {
                break;
            };
            let superclass = superclass?;
            if superclass == object {
                break;
            }
            let before = annotations.clone();
            for annotation in self.declared(superclass)? {
                if self.inherited(annotation)? && !before.contains(&annotation) {
                    annotations.insert(0, annotation);
                }
            }
            current = superclass;
        }
        Some(annotations)
    }

    fn type_parameters(&mut self, types: &[merapi_check::annotate::TypeCompound], method: bool) {
        let mut on_parameters: Vec<(u8, ClassId)> = types
            .iter()
            .filter(|t| t.path.is_empty())
            .filter_map(|t| match t.target {
                TypeTarget::ClassTypeParameter(i) if !method => Some((i, t.anno.ty)),
                TypeTarget::MethodTypeParameter(i) if method => Some((i, t.anno.ty)),
                _ => None,
            })
            .collect();
        on_parameters.sort_by_key(|(i, _)| *i);
        for (_, annotation) in on_parameters {
            self.add(annotation);
        }
    }

    fn class(&mut self, index: usize) -> Option<()> {
        let class = &self.sources.classes()[index];
        let unit = *self.units.get(&class.id)?;
        let own: Vec<ClassId> = unit.annotations.class.iter().map(|c| c.ty).collect();
        for annotation in self.all_annotation_mirrors(class.id, &own)? {
            self.add(annotation);
        }
        let annotations: &ClassAnnotations = &unit.annotations;
        self.type_parameters(&annotations.class_types, false);
        for component in &annotations.components {
            for annotation in &component.decl {
                self.add(annotation.ty);
            }
        }
        for &member in &class.members {
            if self.sources.classes()[member].kind == NestKind::Member {
                self.class(member)?;
            }
        }
        let mut members: Vec<_> = annotations.members.iter().collect();
        members.sort_by_key(|m| m.pos);
        for member in members {
            for annotation in &member.decl {
                self.add(annotation.ty);
            }
            if !member.field {
                self.type_parameters(&member.types, true);
                for parameter in &member.params {
                    for annotation in parameter {
                        self.add(annotation.ty);
                    }
                }
            }
        }
        Some(())
    }
}

pub(crate) fn compute(
    model: &Model,
    sources: &Sources,
    units: &HashMap<ClassId, &ClassUnit>,
    roots: &[FileId],
    modules: bool,
) -> Option<Vec<String>> {
    let mut scan = Scan {
        model,
        sources,
        units,
        found: Vec::new(),
        seen: HashSet::new(),
        binary: HashMap::new(),
    };
    let mut files: Vec<usize> = Vec::with_capacity(roots.len());
    for root in roots {
        files.push(sources.files.iter().position(|f| f.file == *root)?);
    }
    let mut packages = Vec::new();
    let mut guard = Vec::new();
    let mut guarded = HashSet::new();
    for &file in &files {
        let data = &sources.files[file];
        let mut tops: Vec<usize> = data
            .classes
            .iter()
            .copied()
            .filter(|&i| sources.classes()[i].kind == NestKind::Top)
            .collect();
        tops.sort_by_key(|&i| sources.classes()[i].node.range.start());
        let package = data.package.as_str().replace('/', ".");
        for index in tops {
            let class = &sources.classes()[index];
            match class.node.kind {
                SyntaxKind::PACKAGE_DECL => packages.push(class.id),
                SyntaxKind::MODULE_DECL => return None,
                _ => {
                    if !class.supported {
                        return None;
                    }
                    let name = class.simple_name.as_str();
                    guard.push(if package.is_empty() {
                        format!("C:{name}")
                    } else {
                        format!("C:{package}.{name}")
                    });
                    scan.class(index)?;
                }
            }
        }
        if !package.is_empty() && guarded.insert(package.clone()) {
            guard.push(format!("P:{package}"));
        }
    }
    for package in packages {
        let unit = units.get(&package)?;
        for annotation in &unit.annotations.class {
            scan.add(annotation.ty);
        }
    }
    let mut out = vec![scan.found.len().to_string()];
    for annotation in scan.found {
        let name = sources.canonical_name(model, annotation);
        if !name.contains('.') {
            return None;
        }
        let module = model.class_module(annotation);
        out.push(if !modules || module == ModuleId::UNNAMED {
            String::new()
        } else {
            model.module_name(module).as_str().to_string()
        });
        out.push(name);
    }
    out.extend(guard);
    Some(out)
}

const DECLARATIONS: &[SyntaxKind] = &[
    SyntaxKind::PACKAGE_DECL,
    SyntaxKind::MODIFIERS,
    SyntaxKind::CLASS_DECL,
    SyntaxKind::INTERFACE_DECL,
    SyntaxKind::ENUM_DECL,
    SyntaxKind::RECORD_DECL,
    SyntaxKind::ANNOTATION_TYPE_DECL,
    SyntaxKind::CLASS_BODY,
    SyntaxKind::ENUM_BODY,
    SyntaxKind::ENUM_CONSTANT,
    SyntaxKind::RECORD_HEADER,
    SyntaxKind::RECORD_COMPONENT,
    SyntaxKind::FIELD_DECL,
    SyntaxKind::METHOD_DECL,
    SyntaxKind::CONSTRUCTOR_DECL,
    SyntaxKind::COMPACT_CONSTRUCTOR_DECL,
    SyntaxKind::PARAMETER_LIST,
    SyntaxKind::PARAMETER,
    SyntaxKind::TYPE_PARAMETERS,
    SyntaxKind::TYPE_PARAMETER,
];

fn file_mentions(unit: &merapi_check::ParsedFile) -> Vec<String> {
    use merapi_syntax::ast::AstNode;
    let root = merapi_syntax::SyntaxNode::new_root(unit.green.clone());
    let tree = merapi_syntax::ast::CompilationUnit::cast_root(root);
    let package = tree.package().and_then(|p| p.name()).map(|n| n.text());
    let mut single = Vec::new();
    let mut demand = Vec::new();
    for import in tree.imports() {
        if import.is_static() || import.is_module() {
            continue;
        }
        let Some(name) = import.name() else {
            continue;
        };
        if import.is_on_demand() {
            demand.push(name.text());
        } else {
            single.push(name.text());
        }
    }
    let mut out = Vec::new();
    let mut stack = vec![(
        &*unit.green,
        SyntaxKind::COMPILATION_UNIT,
        SyntaxKind::COMPILATION_UNIT,
    )];
    while let Some((node, kind, owner)) = stack.pop() {
        for child in node.children() {
            let Some(child) = child.into_node() else {
                continue;
            };
            let child_kind = SyntaxKind::from_raw(child.kind().0);
            if child_kind != SyntaxKind::ANNOTATION {
                if DECLARATIONS.contains(&child_kind)
                    && !(kind == SyntaxKind::ENUM_CONSTANT && child_kind == SyntaxKind::CLASS_BODY)
                {
                    stack.push((child, child_kind, kind));
                }
                continue;
            }
            if !matches!(
                kind,
                SyntaxKind::MODIFIERS
                    | SyntaxKind::TYPE_PARAMETER
                    | SyntaxKind::ENUM_CONSTANT
                    | SyntaxKind::PACKAGE_DECL
            ) {
                continue;
            }
            let Some(name) = merapi_syntax::ast::Annotation::cast(
                merapi_syntax::SyntaxNode::new_root(child.to_owned()),
            )
            .and_then(|a| a.name()) else {
                continue;
            };
            let certain = kind == SyntaxKind::TYPE_PARAMETER
                || kind == SyntaxKind::MODIFIERS
                    && matches!(
                        owner,
                        SyntaxKind::CLASS_DECL
                            | SyntaxKind::INTERFACE_DECL
                            | SyntaxKind::ENUM_DECL
                            | SyntaxKind::RECORD_DECL
                            | SyntaxKind::ANNOTATION_TYPE_DECL
                    );
            let mark = if certain { "+" } else { "" };
            let text = name.text();
            let (first, rest) = match text.split_once('.') {
                Some((first, rest)) => (first, Some(rest)),
                None => (text.as_str(), None),
            };
            let mut add = |prefix: &str| {
                let head = if prefix.is_empty() {
                    first.to_string()
                } else {
                    format!("{prefix}.{first}")
                };
                out.push(match rest {
                    Some(rest) => format!("{mark}{head}.{rest}"),
                    None => format!("{mark}{head}"),
                });
            };
            add("");
            add(package.as_deref().unwrap_or_default());
            add("java.lang");
            for import in &single {
                if let Some(prefix) = import.strip_suffix(first)
                    && let Some(prefix) = prefix.strip_suffix('.')
                {
                    add(prefix);
                }
            }
            for import in &demand {
                add(import);
            }
        }
    }
    out
}

pub(crate) fn mentions(units: &[merapi_check::ParsedFile]) -> Vec<String> {
    use rayon::prelude::*;
    let all: HashSet<String> = units.par_iter().flat_map_iter(file_mentions).collect();
    all.into_iter().collect()
}
