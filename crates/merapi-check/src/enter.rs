use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use merapi_diag::{Diagnostic, messages as diag_messages};
use merapi_model::{
    ClassId, ClassInfo, ClassSource, Error, ErrorKind, FieldInfo, Flags, MethodId, MethodInfo,
    Model, ModuleId, Nesting, ParameterInfo, PrimitiveType, Result, SourceCompleter, Type,
    TypeContext, TypeVarId, TypeVarInfo, TypeVarOwner, Wildcard,
};
use merapi_span::{FileId, Span, Symbol, TextRange, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::ast::{self, AstNode};
use merapi_syntax::{SyntaxNode, SyntaxToken};
use rustc_hash::FxHashMap;

use crate::ir::Const;
use crate::messages;
use crate::types::{Symtab, Types};

thread_local! {
    static SUPERS: std::cell::RefCell<Vec<usize>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub struct ParsedFile {
    pub file: FileId,
    pub path: PathBuf,
    pub green: rowan::GreenNode,
}

#[derive(Clone, Copy, Debug)]
pub struct CheckOptions {
    pub major_version: u16,
}

pub struct FileData {
    pub file: FileId,
    pub path: PathBuf,
    pub green: rowan::GreenNode,
    pub package: Symbol,
    pub classes: Vec<usize>,
    scope: OnceLock<FileScope>,
}

#[derive(Default)]
pub struct FileScope {
    pub single: FxHashMap<Symbol, ClassId>,
    pub on_demand: Vec<Symbol>,
    pub static_single: Vec<(ClassId, Symbol)>,
    pub static_on_demand: Vec<ClassId>,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MethodSource {
    Declared { member: usize },
    DefaultConstructor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldSource {
    pub member: usize,
    pub declarator: usize,
}

pub struct Header {
    pub methods: Vec<MethodSource>,
    pub fields: Vec<FieldSource>,
    pub diagnostics: Vec<Diagnostic>,
}

pub struct Supers {
    pub superclass: Option<Type>,
    pub interfaces: Vec<Type>,
    pub diagnostics: Vec<Diagnostic>,
}

pub struct SourceClass {
    pub id: ClassId,
    pub file: usize,
    pub decl: usize,
    pub simple_name: Symbol,
    pub is_interface: bool,
    pub supported: bool,
    supers: OnceLock<Supers>,
    header: OnceLock<Header>,
    constants: OnceLock<Vec<OnceLock<Option<Const>>>>,
    class_vars: OnceLock<Vec<(Symbol, TypeVarId)>>,
}

pub struct Sources {
    pub files: Vec<FileData>,
    classes: OnceLock<Vec<SourceClass>>,
    pub syms: Symtab,
    pub options: CheckOptions,
}

pub struct Entered {
    pub sources: Arc<Sources>,
    pub diagnostics: Vec<Diagnostic>,
}

struct Completer {
    sources: Arc<Sources>,
    index: usize,
}

impl SourceCompleter for Completer {
    fn complete(&self, model: &Model, class: ClassId) -> Result<ClassInfo> {
        self.sources.complete_class(model, self.index, class)
    }
}

pub fn span(file: FileId, start: TextSize, end: TextSize) -> Span {
    Span::new(file, TextRange::new(start, end.max(start)))
}

pub fn node_span(file: FileId, pos: TextSize, node: &SyntaxNode) -> Span {
    span(file, pos, node.text_range().end())
}

pub fn token_span(file: FileId, token: &SyntaxToken) -> Span {
    Span::new(file, token.text_range())
}

pub fn first_token(node: &SyntaxNode, kind: merapi_syntax::SyntaxKind) -> Option<SyntaxToken> {
    node.children_with_tokens()
        .filter_map(|e| e.into_token())
        .find(|t| t.kind() == kind)
}

pub fn not_implemented(file: FileId, node: &SyntaxNode, what: &str) -> Diagnostic {
    Diagnostic::error(diag_messages::NOT_IMPLEMENTED)
        .arg(what)
        .at(node_span(file, node.text_range().start(), node))
}

fn package_of(cu: &ast::CompilationUnit) -> String {
    cu.package()
        .and_then(|p| p.name())
        .map(|n| n.text().replace('.', "/"))
        .unwrap_or_default()
}

fn decl_name(decl: &ast::TypeDecl) -> Option<SyntaxToken> {
    match decl {
        ast::TypeDecl::ClassDecl(d) => d.name(),
        ast::TypeDecl::InterfaceDecl(d) => d.name(),
        ast::TypeDecl::EnumDecl(d) => d.name(),
        ast::TypeDecl::RecordDecl(d) => d.name(),
        ast::TypeDecl::AnnotationTypeDecl(d) => d.name(),
    }
}

pub fn decl_modifiers(decl: &ast::TypeDecl) -> Option<ast::Modifiers> {
    match decl {
        ast::TypeDecl::ClassDecl(d) => d.modifiers(),
        ast::TypeDecl::InterfaceDecl(d) => d.modifiers(),
        ast::TypeDecl::EnumDecl(d) => d.modifiers(),
        ast::TypeDecl::RecordDecl(d) => d.modifiers(),
        ast::TypeDecl::AnnotationTypeDecl(d) => d.modifiers(),
    }
}

pub fn decl_keyword_pos(decl: &ast::TypeDecl) -> TextSize {
    let node = decl.syntax();
    node.children_with_tokens()
        .filter_map(|e| e.into_token())
        .find(|t| matches!(t.kind(), CLASS_KW | INTERFACE_KW | ENUM_KW | RECORD_KW | AT))
        .map(|t| t.text_range().start())
        .unwrap_or_else(|| node.text_range().start())
}

pub fn modifier_flags(mods: Option<&ast::Modifiers>) -> Flags {
    let mut flags = 0u32;
    if let Some(mods) = mods {
        for kw in mods.keywords() {
            flags |= match kw.kind() {
                PUBLIC_KW => Flags::PUBLIC.0,
                PRIVATE_KW => Flags::PRIVATE.0,
                PROTECTED_KW => Flags::PROTECTED.0,
                STATIC_KW => Flags::STATIC.0,
                FINAL_KW => Flags::FINAL.0,
                ABSTRACT_KW => Flags::ABSTRACT.0,
                NATIVE_KW => Flags::NATIVE.0,
                SYNCHRONIZED_KW => Flags::SYNCHRONIZED.0,
                TRANSIENT_KW => Flags::TRANSIENT.0,
                VOLATILE_KW => Flags::VOLATILE.0,
                DEFAULT_KW => Flags::DEFAULT.0,
                STRICTFP_KW => Flags::STRICT.0,
                _ => 0,
            };
        }
    }
    Flags(flags)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ModTarget {
    TopClass,
    Field { iface: bool },
    Ctor,
    Method { iface: bool },
}

const FLAG_NAMES: [(u32, &str); 13] = [
    (Flags::PUBLIC.0, "public"),
    (Flags::PRIVATE.0, "private"),
    (Flags::PROTECTED.0, "protected"),
    (Flags::STATIC.0, "static"),
    (Flags::FINAL.0, "final"),
    (Flags::SYNCHRONIZED.0, "synchronized"),
    (Flags::VOLATILE.0, "volatile"),
    (Flags::TRANSIENT.0, "transient"),
    (Flags::NATIVE.0, "native"),
    (Flags::INTERFACE.0, "interface"),
    (Flags::ABSTRACT.0, "abstract"),
    (Flags::STRICT.0, "strictfp"),
    (Flags::DEFAULT.0, "default"),
];

fn flag_set(flags: u32) -> String {
    FLAG_NAMES
        .iter()
        .filter(|(f, _)| flags & f != 0)
        .map(|(_, n)| *n)
        .collect::<Vec<_>>()
        .join(",")
}

fn first_flag(flags: u32) -> &'static str {
    FLAG_NAMES
        .iter()
        .find(|(f, _)| flags & f != 0)
        .map(|(_, n)| *n)
        .unwrap_or("")
}

pub fn strictfp_warning(flags: Flags, at: Span, major_version: u16) -> Option<Diagnostic> {
    (flags.contains(Flags::STRICT) && major_version >= 61).then(|| {
        Diagnostic::warning(messages::STRICTFP)
            .lint("strictfp")
            .at(at)
    })
}

pub fn check_flags(target: ModTarget, flags: Flags, at: Span) -> Option<Diagnostic> {
    let access = Flags::PUBLIC.0 | Flags::PRIVATE.0 | Flags::PROTECTED.0;
    let f = flags.0;
    let mask = match target {
        ModTarget::TopClass => {
            Flags::PUBLIC.0
                | Flags::FINAL.0
                | Flags::ABSTRACT.0
                | Flags::STRICT.0
                | Flags::INTERFACE.0
        }
        ModTarget::Field { iface: false } => {
            access | Flags::FINAL.0 | Flags::STATIC.0 | Flags::VOLATILE.0 | Flags::TRANSIENT.0
        }
        ModTarget::Field { iface: true } => Flags::FINAL.0 | Flags::STATIC.0 | Flags::PUBLIC.0,
        ModTarget::Ctor => access,
        ModTarget::Method { iface: false } => {
            access
                | Flags::ABSTRACT.0
                | Flags::STATIC.0
                | Flags::NATIVE.0
                | Flags::SYNCHRONIZED.0
                | Flags::FINAL.0
                | Flags::STRICT.0
        }
        ModTarget::Method { iface: true } => {
            if f & (Flags::DEFAULT.0 | Flags::STATIC.0 | Flags::PRIVATE.0) != 0 {
                Flags::ABSTRACT.0
                    | Flags::PRIVATE.0
                    | Flags::STATIC.0
                    | Flags::PUBLIC.0
                    | Flags::STRICT.0
                    | Flags::DEFAULT.0
            } else {
                Flags::ABSTRACT.0 | Flags::PUBLIC.0
            }
        }
    };
    let illegal = f & !mask;
    if illegal != 0 {
        return Some(
            Diagnostic::error(messages::MOD_NOT_ALLOWED_HERE)
                .arg(flag_set(illegal))
                .at(at),
        );
    }
    let disjoint: [(u32, u32); 6] = [
        (
            Flags::ABSTRACT.0,
            Flags::PRIVATE.0 | Flags::STATIC.0 | Flags::DEFAULT.0,
        ),
        (Flags::STATIC.0 | Flags::PRIVATE.0, Flags::DEFAULT.0),
        (
            Flags::ABSTRACT.0 | Flags::INTERFACE.0,
            Flags::FINAL.0 | Flags::NATIVE.0 | Flags::SYNCHRONIZED.0,
        ),
        (Flags::PUBLIC.0, Flags::PRIVATE.0 | Flags::PROTECTED.0),
        (Flags::PRIVATE.0, Flags::PUBLIC.0 | Flags::PROTECTED.0),
        (Flags::FINAL.0, Flags::VOLATILE.0),
    ];
    for (i, (a, b)) in disjoint.iter().enumerate() {
        if i == 0 && target == ModTarget::TopClass {
            continue;
        }
        if f & a != 0 && f & b != 0 {
            return Some(
                Diagnostic::error(messages::ILLEGAL_COMBINATION_OF_MODIFIERS)
                    .arg(first_flag(f & a))
                    .arg(first_flag(f & b))
                    .at(at),
            );
        }
    }
    if target != ModTarget::TopClass
        && f & (Flags::ABSTRACT.0 | Flags::NATIVE.0) != 0
        && f & Flags::STRICT.0 != 0
    {
        return Some(
            Diagnostic::error(messages::ILLEGAL_COMBINATION_OF_MODIFIERS)
                .arg(first_flag(f & (Flags::ABSTRACT.0 | Flags::NATIVE.0)))
                .arg("strictfp")
                .at(at),
        );
    }
    None
}

pub fn enter(model: &Model, units: Vec<ParsedFile>, options: CheckOptions) -> Entered {
    let mut diagnostics = Vec::new();
    let mut files = Vec::new();
    let mut classes = Vec::new();
    let mut seen: FxHashMap<Symbol, ()> = FxHashMap::default();
    let mut pending = Vec::new();
    for (file_index, unit) in units.into_iter().enumerate() {
        let root = ast::CompilationUnit::cast_root(SyntaxNode::new_root(unit.green.clone()));
        let package = package_of(&root);
        let mut file_classes = Vec::new();
        for (decl_index, decl) in root.type_decls().enumerate() {
            let Some(name) = decl_name(&decl) else {
                continue;
            };
            let simple = ast::token_name(&name).to_string();
            let internal = if package.is_empty() {
                simple.clone()
            } else {
                format!("{package}/{simple}")
            };
            let pos = decl_keyword_pos(&decl);
            let decl_span = node_span(unit.file, pos, decl.syntax());
            let flags = modifier_flags(decl_modifiers(&decl).as_ref());
            let checked = if matches!(decl, ast::TypeDecl::InterfaceDecl(_)) {
                Flags(flags.0 | Flags::INTERFACE.0)
            } else {
                flags
            };
            if matches!(
                decl,
                ast::TypeDecl::ClassDecl(_) | ast::TypeDecl::InterfaceDecl(_)
            ) {
                diagnostics.extend(strictfp_warning(flags, decl_span, options.major_version));
                diagnostics.extend(check_flags(ModTarget::TopClass, checked, decl_span));
            }
            if flags.contains(Flags::PUBLIC) {
                let stem = unit
                    .path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if stem != simple {
                    let kind = match decl {
                        ast::TypeDecl::InterfaceDecl(_) => "interface",
                        ast::TypeDecl::EnumDecl(_) => "enum",
                        ast::TypeDecl::RecordDecl(_) => "record",
                        _ => "class",
                    };
                    diagnostics.push(
                        Diagnostic::error(messages::CLASS_PUBLIC_IN_FILE)
                            .arg(kind)
                            .arg(simple.clone())
                            .at(decl_span),
                    );
                }
            }
            let key = Symbol::intern(&internal);
            if seen.insert(key, ()).is_some() {
                diagnostics.push(
                    Diagnostic::error(messages::DUPLICATE_CLASS)
                        .arg(internal.replace('/', "."))
                        .at(decl_span),
                );
                continue;
            }
            let supported = matches!(
                decl,
                ast::TypeDecl::ClassDecl(_) | ast::TypeDecl::InterfaceDecl(_)
            );
            let index = classes.len();
            file_classes.push(index);
            pending.push((index, internal, decl_span, supported, decl.syntax().clone()));
            classes.push(SourceClass {
                id: model.object_class(),
                file: file_index,
                decl: decl_index,
                simple_name: Symbol::intern(&simple),
                is_interface: matches!(decl, ast::TypeDecl::InterfaceDecl(_)),
                supported,
                supers: OnceLock::new(),
                header: OnceLock::new(),
                constants: OnceLock::new(),
                class_vars: OnceLock::new(),
            });
        }
        files.push(FileData {
            file: unit.file,
            path: unit.path,
            green: unit.green,
            package: Symbol::intern(&package),
            classes: file_classes,
            scope: OnceLock::new(),
        });
    }
    let sources = Arc::new(Sources {
        files,
        classes: OnceLock::new(),
        syms: Symtab::new(model),
        options,
    });
    let mut kept = Vec::with_capacity(classes.len());
    for ((index, internal, decl_span, supported, node), mut class) in
        pending.into_iter().zip(classes)
    {
        let completer = Completer {
            sources: sources.clone(),
            index,
        };
        match model.define_class(
            ModuleId::UNNAMED,
            &internal,
            ClassSource::Source(Arc::new(completer)),
        ) {
            Ok(id) => {
                class.id = id;
                if !supported {
                    let what = match node.kind() {
                        ENUM_DECL => "enum declarations",
                        RECORD_DECL => "record declarations",
                        _ => "annotation type declarations",
                    };
                    diagnostics.push(not_implemented(sources.files[class.file].file, &node, what));
                }
            }
            Err(_) => {
                diagnostics.push(
                    Diagnostic::error(messages::DUPLICATE_CLASS)
                        .arg(internal.replace('/', "."))
                        .at(decl_span),
                );
                class.supported = false;
            }
        }
        kept.push(class);
    }
    let _ = sources.classes.set(kept);
    Entered {
        sources,
        diagnostics,
    }
}

impl Sources {
    pub fn classes(&self) -> &[SourceClass] {
        self.classes.get().map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn class_index(&self, id: ClassId) -> Option<usize> {
        self.classes().iter().position(|c| c.id == id)
    }

    pub fn root(&self, file: usize) -> ast::CompilationUnit {
        ast::CompilationUnit::cast_root(SyntaxNode::new_root(self.files[file].green.clone()))
    }

    pub fn class_visible(&self, model: &Model, class: ClassId, from_package: Symbol) -> bool {
        if model.class_package(class)
            == model.lookup_package(ModuleId::UNNAMED, from_package.as_str())
        {
            return true;
        }
        if let Some(i) = self.class_index(class) {
            return self
                .decl(i)
                .and_then(|d| d.syntax().children().find_map(ast::Modifiers::cast))
                .is_some_and(|m| m.has(PUBLIC_KW));
        }
        model
            .complete(class)
            .map(|i| i.flags.contains(Flags::PUBLIC))
            .unwrap_or(true)
    }

    pub fn decl(&self, index: usize) -> Option<ast::TypeDecl> {
        let class = &self.classes()[index];
        self.root(class.file).type_decls().nth(class.decl)
    }

    pub fn decl_type_params(&self, index: usize) -> Option<ast::TypeParameters> {
        match self.decl(index)? {
            ast::TypeDecl::ClassDecl(d) => d.type_parameters(),
            ast::TypeDecl::InterfaceDecl(d) => d.type_parameters(),
            _ => None,
        }
    }

    pub fn class_vars(&self, index: usize) -> &[(Symbol, TypeVarId)] {
        let class = &self.classes()[index];
        class.class_vars.get_or_init(|| {
            let Some(tps) = self.decl_type_params(index) else {
                return Vec::new();
            };
            tps.params()
                .enumerate()
                .map(|(i, p)| {
                    let name = p
                        .name()
                        .map(|t| Symbol::intern(&ast::token_name(&t)))
                        .unwrap_or_else(|| Symbol::intern("?"));
                    (
                        name,
                        TypeVarId {
                            class: class.id,
                            index: i as u32,
                        },
                    )
                })
                .collect()
        })
    }

    pub fn functional_interface_annotation(
        &self,
        model: &Model,
        index: usize,
    ) -> Option<ast::Annotation> {
        let decl = self.decl(index)?;
        let scope = self.type_scope(model, index);
        decl_modifiers(&decl)?.annotations().find(|a| {
            a.name().is_some_and(|n| {
                let text = n.text().to_string();
                let found = if text.contains('.') {
                    model.find_class(ModuleId::UNNAMED, &text.replace('.', "/"))
                } else {
                    match scope.find_type(&text) {
                        Lookup::Found(c) => Some(c),
                        _ => None,
                    }
                };
                found.is_some_and(|c| {
                    model.class_name(c).as_str() == "java/lang/FunctionalInterface"
                })
            })
        })
    }

    pub fn type_scope<'a>(&'a self, model: &'a Model, index: usize) -> TypeScope<'a> {
        let class = &self.classes()[index];
        TypeScope {
            model,
            sources: self,
            file_index: class.file,
            class: Some(class.id),
            vars: self
                .class_vars(index)
                .iter()
                .map(|(n, v)| (*n, *v, true))
                .collect(),
            static_ctx: false,
        }
    }

    pub fn body(&self, index: usize) -> Option<ast::ClassBody> {
        match self.decl(index)? {
            ast::TypeDecl::ClassDecl(d) => d.body(),
            ast::TypeDecl::InterfaceDecl(d) => d.body(),
            _ => None,
        }
    }

    pub fn scope(&self, model: &Model, file: usize) -> &FileScope {
        self.files[file]
            .scope
            .get_or_init(|| self.resolve_imports(model, file))
    }

    fn resolve_imports(&self, model: &Model, file_index: usize) -> FileScope {
        let file = &self.files[file_index];
        let fid = file.file;
        let types = Types::new(model, &self.syms);
        let mut scope = FileScope::default();
        for &index in &file.classes {
            let class = &self.classes()[index];
            scope.single.insert(class.simple_name, class.id);
        }
        scope.on_demand.push(Symbol::intern("java/lang"));
        let root = self.root(file_index);
        for import in root.imports() {
            let Some(name) = import.name() else {
                continue;
            };
            if import.is_module() {
                scope.diagnostics.push(not_implemented(
                    fid,
                    import.syntax(),
                    "module import declarations",
                ));
                continue;
            }
            let segments: Vec<SyntaxToken> = name.segments().collect();
            let texts: Vec<String> = segments
                .iter()
                .map(|t| ast::token_name(t).to_string())
                .collect();
            let dots: Vec<SyntaxToken> = import
                .syntax()
                .descendants_with_tokens()
                .filter_map(|e| e.into_token())
                .filter(|t| t.kind() == DOT)
                .collect();
            let dot_pos = |i: usize| -> TextSize {
                dots.get(i)
                    .map(|t| t.text_range().start())
                    .unwrap_or_else(|| import.syntax().text_range().start())
            };
            let import_end = import.syntax().text_range().end();
            if import.is_on_demand() && !import.is_static() {
                let package = texts.join("/");
                if model.find(&package).is_some() || self.class_named(&package).is_some() {
                    continue;
                }
                let pid = model.lookup_package(ModuleId::UNNAMED, &package);
                let has_sources = self.files.iter().any(|f| f.package.as_str() == package);
                if !model.package_exists(pid) && !has_sources {
                    scope.diagnostics.push(
                        Diagnostic::error(messages::PACKAGE_DOES_NOT_EXIST)
                            .arg(texts.join("."))
                            .at(span(fid, dot_pos(texts.len() - 1), import_end)),
                    );
                    continue;
                }
                let sym = Symbol::intern(&package);
                if !scope.on_demand.contains(&sym) {
                    scope.on_demand.push(sym);
                }
                continue;
            }
            let class_segments = if import.is_static() && !import.is_on_demand() {
                texts.len().saturating_sub(1)
            } else {
                texts.len()
            };
            if class_segments == 0 {
                continue;
            }
            let class_name = texts[..class_segments].join("/");
            let found = model
                .find(&class_name)
                .or_else(|| self.class_named(&class_name));
            if let Some(class) = found
                && class_segments >= 2
                && !self.class_visible(model, class, self.files[file_index].package)
            {
                scope.diagnostics.push(
                    Diagnostic::error(messages::CLASS_NOT_PUBLIC)
                        .arg(texts[class_segments - 1].clone())
                        .arg(texts[..class_segments - 1].join("."))
                        .at(span(fid, dot_pos(class_segments - 2), import_end)),
                );
                continue;
            }
            let Some(class) = found else {
                let package = texts[..class_segments - 1].join("/");
                let pid = model.lookup_package(ModuleId::UNNAMED, &package);
                let has_sources = self.files.iter().any(|f| f.package.as_str() == package);
                let at = span(fid, dot_pos(class_segments - 2), import_end);
                if class_segments >= 2 && !model.package_exists(pid) && !has_sources {
                    scope.diagnostics.push(
                        Diagnostic::error(messages::PACKAGE_DOES_NOT_EXIST)
                            .arg(texts[..class_segments - 1].join("."))
                            .at(at),
                    );
                } else {
                    scope.diagnostics.push(
                        Diagnostic::error(messages::IMPORT_CANT_RESOLVE)
                            .arg(texts[class_segments - 1].clone())
                            .arg(format!("package {}", texts[..class_segments - 1].join(".")))
                            .arg(texts.join("."))
                            .at(at),
                    );
                }
                continue;
            };
            if import.is_static() {
                if import.is_on_demand() {
                    scope.static_on_demand.push(class);
                } else {
                    scope
                        .static_single
                        .push((class, Symbol::intern(&texts[texts.len() - 1])));
                }
            } else {
                let simple = Symbol::intern(&texts[texts.len() - 1]);
                scope.single.entry(simple).or_insert(class);
            }
        }
        let _ = types;
        scope
    }

    fn class_named(&self, internal: &str) -> Option<ClassId> {
        let sym = Symbol::intern(internal);
        self.classes().iter().find_map(|c| {
            let file = &self.files[c.file];
            let full = if file.package.as_str().is_empty() {
                c.simple_name
            } else {
                Symbol::intern(&format!("{}/{}", file.package, c.simple_name))
            };
            (full == sym).then_some(c.id)
        })
    }

    pub fn location(&self, model: &Model, class: ClassId) -> String {
        let types = Types::new(model, &self.syms);
        match self.class_index(class) {
            Some(i) => {
                let c = &self.classes()[i];
                let kind = if c.is_interface { "interface" } else { "class" };
                format!("{kind} {}", c.simple_name)
            }
            None => types.location(class),
        }
    }

    pub fn header(&self, model: &Model, index: usize) -> Option<&Header> {
        let class = &self.classes()[index];
        let _ = model.complete(class.id);
        class.header.get()
    }

    pub fn supers(&self, model: &Model, index: usize) -> &Supers {
        let class = &self.classes()[index];
        class.supers.get_or_init(|| {
            SUPERS.with(|s| s.borrow_mut().push(index));
            let out = self.compute_supers(model, index);
            SUPERS.with(|s| {
                s.borrow_mut().pop();
            });
            out
        })
    }

    fn source_flags(&self, model: &Model, id: ClassId) -> (bool, bool) {
        match self.class_index(id) {
            Some(i) => {
                let c = &self.classes()[i];
                let flags = modifier_flags(self.decl(i).as_ref().and_then(decl_modifiers).as_ref());
                (c.is_interface, flags.contains(Flags::FINAL))
            }
            None => {
                let types = Types::new(model, &self.syms);
                (types.is_interface(id), types.is_final(id))
            }
        }
    }

    fn compute_supers(&self, model: &Model, index: usize) -> Supers {
        let class = &self.classes()[index];
        let file = &self.files[class.file];
        let mut diagnostics = Vec::new();
        let scope = self.type_scope(model, index);
        let types = Types::new(model, &self.syms);
        let mut superclass = None;
        let mut interfaces = Vec::new();
        if let Some(decl) = self.decl(index) {
            let (extends, implements) = match &decl {
                ast::TypeDecl::ClassDecl(d) => (d.extends_clause(), d.implements_clause()),
                ast::TypeDecl::InterfaceDecl(d) => (d.extends_clause(), None),
                _ => (None, None),
            };
            let check_super = |ty: &Type,
                               node: &SyntaxNode,
                               want_interface: bool,
                               d: &mut Vec<Diagnostic>|
             -> bool {
                let Some(id) = ty.class_id() else {
                    if let Type::TypeVar(_) = ty {
                        d.push(scope.type_found_req(ty, "class", node));
                    }
                    return false;
                };
                let (is_iface, is_final) = self.source_flags(model, id);
                let pos = node.text_range().start();
                if want_interface && !is_iface {
                    d.push(
                        Diagnostic::error(messages::INTERFACE_EXPECTED)
                            .arg(types.display(ty))
                            .arg(class.simple_name.as_str())
                            .at(node_span(file.file, pos, node)),
                    );
                    return false;
                }
                if !want_interface && is_iface {
                    d.push(
                        Diagnostic::error(messages::NO_INTERFACE_EXPECTED)
                            .arg(types.display(ty))
                            .arg(class.simple_name.as_str())
                            .at(node_span(file.file, pos, node)),
                    );
                    return false;
                }
                if !want_interface && is_final {
                    d.push(
                        Diagnostic::error(messages::CANT_INHERIT_FINAL)
                            .arg(types.display(ty))
                            .arg(class.simple_name.as_str())
                            .at(node_span(file.file, pos, node)),
                    );
                    return false;
                }
                true
            };
            if class.is_interface {
                if let Some(ext) = extends {
                    for t in ext.types() {
                        let ty = scope.resolve_type(&t, &mut diagnostics);
                        if check_super(&ty, t.syntax(), true, &mut diagnostics) {
                            interfaces.push(ty);
                        }
                    }
                }
            } else {
                if let Some(ext) = extends
                    && let Some(t) = ext.types().next()
                {
                    let ty = scope.resolve_type(&t, &mut diagnostics);
                    if check_super(&ty, t.syntax(), false, &mut diagnostics) {
                        if self.extends_itself(model, ty.class_id(), class.id) {
                            diagnostics.push(
                                Diagnostic::error(messages::CYCLIC_INHERITANCE)
                                    .arg(class.simple_name.as_str())
                                    .at(node_span(
                                        file.file,
                                        decl_keyword_pos(&decl),
                                        decl.syntax(),
                                    )),
                            );
                        } else {
                            superclass = Some(ty);
                        }
                    }
                }
                if let Some(imp) = implements {
                    for t in imp.types() {
                        let ty = scope.resolve_type(&t, &mut diagnostics);
                        if check_super(&ty, t.syntax(), true, &mut diagnostics) {
                            interfaces.push(ty);
                        }
                    }
                }
            }
        }
        if superclass.is_none() && class.id != self.syms.object {
            superclass = Some(self.syms.object_type());
        }
        Supers {
            superclass,
            interfaces,
            diagnostics,
        }
    }

    fn extends_itself(&self, model: &Model, mut current: Option<ClassId>, target: ClassId) -> bool {
        let mut steps = 0;
        while let Some(c) = current {
            if c == target {
                return true;
            }
            steps += 1;
            if steps > 256 {
                return true;
            }
            current = match self.class_index(c) {
                Some(i) if SUPERS.with(|s| s.borrow().contains(&i)) => return false,
                Some(i) => self
                    .supers(model, i)
                    .superclass
                    .as_ref()
                    .and_then(Type::class_id),
                None => model.superclass(c).ok().flatten(),
            };
        }
        false
    }

    fn complete_class(&self, model: &Model, index: usize, id: ClassId) -> Result<ClassInfo> {
        let class = &self.classes()[index];
        let file = &self.files[class.file];
        let supers = self.supers(model, index);
        if supers
            .superclass
            .as_ref()
            .and_then(Type::class_id)
            .is_some_and(|s| s == id)
        {
            return Err(Error::new(ErrorKind::Cycle, "cyclic inheritance"));
        }
        let mut diagnostics = Vec::new();
        let types = Types::new(model, &self.syms);
        let mut scope = self.type_scope(model, index);
        let mut type_vars: Vec<TypeVarInfo> = Vec::new();
        let class_params = match self.decl_type_params(index) {
            Some(tps) => self.declare_type_params(
                &mut scope,
                &tps,
                TypeVarOwner::Class(id),
                &mut type_vars,
                id,
                false,
                &mut diagnostics,
            ),
            None => Vec::new(),
        };
        let scope = scope;
        let decl = self.decl(index);
        let mods = decl.as_ref().and_then(decl_modifiers);
        let mut flags = modifier_flags(mods.as_ref());
        let class_strict = flags.0 & Flags::STRICT.0;
        let mut class_flags = flags.0 & (Flags::PUBLIC.0 | Flags::FINAL.0 | Flags::ABSTRACT.0);
        if class.is_interface {
            class_flags |= Flags::INTERFACE.0 | Flags::ABSTRACT.0;
        } else {
            class_flags |= Flags::SUPER.0;
        }
        flags = Flags(class_flags);
        let mut fields: Vec<FieldInfo> = Vec::new();
        let mut field_sources = Vec::new();
        let mut methods: Vec<MethodInfo> = Vec::new();
        let mut method_sources = Vec::new();
        let has_ctor = self.body(index).is_some_and(|b| {
            b.members()
                .any(|m| matches!(m, ast::Member::ConstructorDecl(c) if c.name().is_some()))
        });
        if !has_ctor && !class.is_interface {
            let access = (class_flags & (Flags::PUBLIC.0 | Flags::PROTECTED.0 | Flags::PRIVATE.0))
                | class_strict;
            methods.push(MethodInfo {
                name: Symbol::intern("<init>"),
                descriptor: Symbol::intern("()V"),
                flags: Flags(access),
                type_params: Box::new([]),
                params: Box::new([]),
                ret: Type::Void,
                throws: Box::new([]),
                parameters: Box::new([]),
                generic_signature: false,
                signature_throws: false,
            });
            method_sources.push(MethodSource::DefaultConstructor);
        }
        if let Some(body) = self.body(index) {
            for (member_index, member) in body.members().enumerate() {
                match member {
                    ast::Member::FieldDecl(f) => {
                        let raw_fflags = modifier_flags(f.modifiers().as_ref());
                        let mut fflags = raw_fflags.0 | deprecation_flags(f.modifiers().as_ref());
                        if class.is_interface {
                            fflags |= Flags::PUBLIC.0 | Flags::STATIC.0 | Flags::FINAL.0;
                        }
                        let mut fscope = scope.clone();
                        fscope.static_ctx = fflags & Flags::STATIC.0 != 0;
                        let base = match f.ty() {
                            Some(t) => fscope.resolve_type(&t, &mut diagnostics),
                            None => Type::Error,
                        };
                        for (declarator_index, d) in f.declarators().enumerate() {
                            let Some(name_tok) = d.name() else {
                                continue;
                            };
                            let name = Symbol::intern(&ast::token_name(&name_tok));
                            let mut ty = base.clone();
                            for _ in 0..d.dims() {
                                ty = Type::array(ty);
                            }
                            if let Some(d) = check_flags(
                                ModTarget::Field {
                                    iface: class.is_interface,
                                },
                                raw_fflags,
                                token_span(file.file, &name_tok),
                            ) {
                                diagnostics.push(d);
                            }
                            if fields.iter().any(|x| x.name == name) {
                                diagnostics.push(
                                    Diagnostic::error(messages::ALREADY_DEFINED_FIELD)
                                        .arg(name.as_str())
                                        .arg(if class.is_interface {
                                            "interface"
                                        } else {
                                            "class"
                                        })
                                        .arg(class.simple_name.as_str())
                                        .at(token_span(file.file, &name_tok)),
                                );
                                continue;
                            }
                            let lcx = LocalCx {
                                model,
                                class: id,
                                vars: &type_vars,
                            };
                            fields.push(FieldInfo {
                                name,
                                descriptor: Symbol::intern(&ty.descriptor(&lcx)),
                                flags: Flags(fflags),
                                generic_signature: needs_signature(&ty),
                                ty,
                                constant: None,
                            });
                            field_sources.push(FieldSource {
                                member: member_index,
                                declarator: declarator_index,
                            });
                        }
                    }
                    ast::Member::MethodDecl(m) => {
                        let Some(name_tok) = m.name() else {
                            continue;
                        };
                        let raw_mflags = modifier_flags(m.modifiers().as_ref());
                        let mut mscope = scope.clone();
                        mscope.static_ctx = raw_mflags.contains(Flags::STATIC);
                        let tv_mark = type_vars.len();
                        let mtype_params = match m.type_parameters() {
                            Some(tps) => self.declare_type_params(
                                &mut mscope,
                                &tps,
                                TypeVarOwner::Method(MethodId {
                                    class: id,
                                    index: methods.len() as u32,
                                }),
                                &mut type_vars,
                                id,
                                true,
                                &mut diagnostics,
                            ),
                            None => Vec::new(),
                        };
                        let scope = &mscope;
                        diagnostics.extend(strictfp_warning(
                            raw_mflags,
                            token_span(file.file, &name_tok),
                            self.options.major_version,
                        ));
                        if let Some(d) = check_flags(
                            ModTarget::Method {
                                iface: class.is_interface,
                            },
                            raw_mflags,
                            token_span(file.file, &name_tok),
                        ) {
                            diagnostics.push(d);
                        }
                        let mut mflags = raw_mflags.0;
                        if class.is_interface {
                            let explicit_private = mflags & Flags::PRIVATE.0 != 0;
                            if !explicit_private {
                                mflags |= Flags::PUBLIC.0;
                            }
                            if mflags & (Flags::STATIC.0 | Flags::DEFAULT.0) == 0
                                && !explicit_private
                            {
                                mflags |= Flags::ABSTRACT.0;
                            }
                        }
                        if class_strict != 0
                            && (mflags & Flags::ABSTRACT.0 == 0 || mflags & Flags::DEFAULT.0 != 0)
                        {
                            mflags |= Flags::STRICT.0;
                        }
                        let mut ret = match m.return_type() {
                            Some(t) => scope.resolve_type(&t, &mut diagnostics),
                            None => Type::Error,
                        };
                        for _ in 0..m.extra_dims() {
                            ret = Type::array(ret);
                        }
                        let (params, parameters, varargs) =
                            self.parameters(scope, m.parameters(), &mut diagnostics);
                        if varargs {
                            mflags |= Flags::VARARGS.0;
                        }
                        mflags |= deprecation_flags(m.modifiers().as_ref());
                        if has_annotation(m.modifiers().as_ref(), "SafeVarargs") {
                            mflags |= Flags::SAFE_VARARGS.0;
                        }
                        let throws = self.throws(
                            scope,
                            &types,
                            &LocalCx {
                                model,
                                class: id,
                                vars: &type_vars,
                            },
                            m.throws_clause(),
                            file.file,
                            &mut diagnostics,
                        );
                        let name = Symbol::intern(&ast::token_name(&name_tok));
                        let lcx = LocalCx {
                            model,
                            class: id,
                            vars: &type_vars,
                        };
                        let descriptor =
                            merapi_model::types::method_descriptor(&params, &ret, &lcx);
                        if let Some(dup) = self.duplicate_method(&lcx, &methods, name, &params) {
                            diagnostics.push(
                                Diagnostic::error(messages::ALREADY_DEFINED_METHOD)
                                    .arg("method")
                                    .arg(local_sig(
                                        &types,
                                        &type_vars,
                                        id,
                                        &methods[dup].type_params,
                                        name.as_str(),
                                        &methods[dup].params,
                                    ))
                                    .arg(if class.is_interface {
                                        "interface"
                                    } else {
                                        "class"
                                    })
                                    .arg(class.simple_name.as_str())
                                    .at(token_span(file.file, &name_tok)),
                            );
                            type_vars.truncate(tv_mark);
                            continue;
                        }
                        let signature_throws = throws.iter().any(has_type_var);
                        let generic_signature = !mtype_params.is_empty()
                            || signature_throws
                            || needs_signature(&ret)
                            || params.iter().any(needs_signature);
                        methods.push(MethodInfo {
                            name,
                            descriptor: Symbol::intern(&descriptor),
                            flags: Flags(mflags),
                            type_params: mtype_params.into_boxed_slice(),
                            params: params.into_boxed_slice(),
                            ret,
                            throws,
                            parameters: parameters.into_boxed_slice(),
                            generic_signature,
                            signature_throws,
                        });
                        method_sources.push(MethodSource::Declared {
                            member: member_index,
                        });
                    }
                    ast::Member::ConstructorDecl(c) => {
                        let Some(name_tok) = c.name() else {
                            continue;
                        };
                        if class.is_interface {
                            continue;
                        }
                        let mut cscope = scope.clone();
                        let tv_mark = type_vars.len();
                        let ctype_params = match c.type_parameters() {
                            Some(tps) => self.declare_type_params(
                                &mut cscope,
                                &tps,
                                TypeVarOwner::Method(MethodId {
                                    class: id,
                                    index: methods.len() as u32,
                                }),
                                &mut type_vars,
                                id,
                                true,
                                &mut diagnostics,
                            ),
                            None => Vec::new(),
                        };
                        let scope = &cscope;
                        if let Some(d) = check_flags(
                            ModTarget::Ctor,
                            modifier_flags(c.modifiers().as_ref()),
                            token_span(file.file, &name_tok),
                        ) {
                            diagnostics.push(d);
                        }
                        let mut mflags = modifier_flags(c.modifiers().as_ref()).0
                            & (Flags::PUBLIC.0 | Flags::PRIVATE.0 | Flags::PROTECTED.0);
                        mflags |= class_strict;
                        let (params, parameters, varargs) =
                            self.parameters(scope, c.parameters(), &mut diagnostics);
                        if varargs {
                            mflags |= Flags::VARARGS.0;
                        }
                        mflags |= deprecation_flags(c.modifiers().as_ref());
                        if has_annotation(c.modifiers().as_ref(), "SafeVarargs") {
                            mflags |= Flags::SAFE_VARARGS.0;
                        }
                        let throws = self.throws(
                            scope,
                            &types,
                            &LocalCx {
                                model,
                                class: id,
                                vars: &type_vars,
                            },
                            c.throws_clause(),
                            file.file,
                            &mut diagnostics,
                        );
                        let name = Symbol::intern("<init>");
                        let lcx = LocalCx {
                            model,
                            class: id,
                            vars: &type_vars,
                        };
                        if let Some(dup) = self.duplicate_method(&lcx, &methods, name, &params) {
                            diagnostics.push(
                                Diagnostic::error(messages::ALREADY_DEFINED_METHOD)
                                    .arg("constructor")
                                    .arg(local_sig(
                                        &types,
                                        &type_vars,
                                        id,
                                        &methods[dup].type_params,
                                        class.simple_name.as_str(),
                                        &methods[dup].params,
                                    ))
                                    .arg(if class.is_interface {
                                        "interface"
                                    } else {
                                        "class"
                                    })
                                    .arg(class.simple_name.as_str())
                                    .at(token_span(file.file, &name_tok)),
                            );
                            type_vars.truncate(tv_mark);
                            continue;
                        }
                        let descriptor =
                            merapi_model::types::method_descriptor(&params, &Type::Void, &lcx);
                        let signature_throws = throws.iter().any(has_type_var);
                        let generic_signature = !ctype_params.is_empty()
                            || signature_throws
                            || params.iter().any(needs_signature);
                        methods.push(MethodInfo {
                            name,
                            descriptor: Symbol::intern(&descriptor),
                            flags: Flags(mflags),
                            type_params: ctype_params.into_boxed_slice(),
                            params: params.into_boxed_slice(),
                            ret: Type::Void,
                            throws,
                            parameters: parameters.into_boxed_slice(),
                            generic_signature,
                            signature_throws,
                        });
                        method_sources.push(MethodSource::Declared {
                            member: member_index,
                        });
                    }
                    ast::Member::CompactConstructorDecl(c) => {
                        diagnostics.push(not_implemented(
                            file.file,
                            c.syntax(),
                            "compact constructors",
                        ));
                    }
                    ast::Member::ClassDecl(_)
                    | ast::Member::InterfaceDecl(_)
                    | ast::Member::EnumDecl(_)
                    | ast::Member::RecordDecl(_)
                    | ast::Member::AnnotationTypeDecl(_) => {
                        diagnostics.push(not_implemented(
                            file.file,
                            member.syntax(),
                            "member classes",
                        ));
                    }
                    ast::Member::Initializer(_) | ast::Member::EmptyDecl(_) => {}
                }
            }
        }
        self.check_cyclic_type_vars(&mut type_vars, id, &mut diagnostics);
        let class_generic = !class_params.is_empty()
            || supers.superclass.as_ref().is_some_and(needs_signature)
            || supers.interfaces.iter().any(needs_signature);
        let _ = class.header.set(Header {
            methods: method_sources,
            fields: field_sources,
            diagnostics,
        });
        Ok(ClassInfo {
            name: model.class_name(id),
            module: ModuleId::UNNAMED,
            package: model.class_package(id),
            major_version: self.options.major_version,
            minor_version: 0,
            flags,
            simple_name: class.simple_name,
            nesting: Nesting::TopLevel,
            superclass: supers.superclass.clone(),
            interfaces: supers.interfaces.clone().into_boxed_slice(),
            type_params: class_params.into_boxed_slice(),
            type_vars: type_vars.into_boxed_slice(),
            generic_signature: class_generic,
            fields: fields.into_boxed_slice(),
            methods: methods.into_boxed_slice(),
            member_classes: Box::new([]),
            enclosing_method: None,
            nest_host: None,
            nest_members: Box::new([]),
            permitted_subclasses: Box::new([]),
            record_components: Box::new([]),
            source_file: file
                .path
                .file_name()
                .map(|n| Symbol::intern(&n.to_string_lossy())),
        })
    }

    fn duplicate_method(
        &self,
        cx: &dyn TypeContext,
        methods: &[MethodInfo],
        name: Symbol,
        params: &[Type],
    ) -> Option<usize> {
        methods.iter().position(|m| {
            m.name == name
                && m.params.len() == params.len()
                && m.params
                    .iter()
                    .zip(params)
                    .all(|(a, b)| a.erasure(cx) == b.erasure(cx))
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn declare_type_params(
        &self,
        scope: &mut TypeScope<'_>,
        tps: &ast::TypeParameters,
        owner: TypeVarOwner,
        vars: &mut Vec<TypeVarInfo>,
        class: ClassId,
        push_names: bool,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Vec<TypeVarId> {
        let params: Vec<ast::TypeParameter> = tps.params().collect();
        let start = vars.len();
        let mut ids = Vec::with_capacity(params.len());
        for (i, p) in params.iter().enumerate() {
            let name = p
                .name()
                .map(|t| Symbol::intern(&ast::token_name(&t)))
                .unwrap_or_else(|| Symbol::intern("?"));
            let id = TypeVarId {
                class,
                index: (start + i) as u32,
            };
            vars.push(TypeVarInfo {
                name,
                owner,
                class_bound: None,
                interface_bounds: Box::new([]),
            });
            if push_names {
                scope.vars.push((name, id, false));
            }
            ids.push(id);
        }
        let file = scope.file_id();
        for (i, p) in params.iter().enumerate() {
            let bounds = p.bounds();
            let mut class_bound = None;
            let mut interface_bounds = Vec::new();
            if bounds.is_empty() {
                class_bound = Some(self.syms.object_type());
            }
            for (j, b) in bounds.iter().enumerate() {
                let ty = scope.resolve_type(b, diagnostics);
                if matches!(ty, Type::Error) {
                    if j == 0 {
                        class_bound = Some(self.syms.object_type());
                    }
                    continue;
                }
                let at = node_span(file, crate::attr::start(b.syntax()), b.syntax());
                if j == 0 {
                    match &ty {
                        Type::TypeVar(_) => {
                            if bounds.len() > 1 {
                                let second = &bounds[1];
                                diagnostics.push(
                                    Diagnostic::error(messages::TYPE_VAR_FOLLOWED_BY_BOUNDS).at(
                                        node_span(
                                            file,
                                            crate::attr::start(second.syntax()),
                                            second.syntax(),
                                        ),
                                    ),
                                );
                            }
                            class_bound = Some(ty);
                        }
                        Type::Class(c) if self.source_flags(scope.model, c.class).0 => {
                            interface_bounds.push(ty);
                        }
                        _ => class_bound = Some(ty),
                    }
                    if matches!(class_bound, Some(Type::TypeVar(_))) {
                        break;
                    }
                    continue;
                }
                match &ty {
                    Type::Class(c) if self.source_flags(scope.model, c.class).0 => {
                        interface_bounds.push(ty)
                    }
                    _ => diagnostics.push(
                        Diagnostic::error(messages::INTERFACE_EXPECTED)
                            .arg(Types::new(scope.model, &self.syms).display(&ty))
                            .arg("")
                            .at(at),
                    ),
                }
            }
            let info = &mut vars[start + i];
            info.class_bound = class_bound;
            info.interface_bounds = interface_bounds.into_boxed_slice();
        }
        ids
    }

    fn check_cyclic_type_vars(
        &self,
        vars: &mut [TypeVarInfo],
        class: ClassId,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        for i in 0..vars.len() {
            let mut current = i;
            let mut steps = 0;
            let cyclic = loop {
                match &vars[current].class_bound {
                    Some(Type::TypeVar(v)) if v.class == class => {
                        current = v.index as usize;
                        steps += 1;
                        if current == i {
                            break true;
                        }
                        if steps > vars.len() {
                            break false;
                        }
                    }
                    _ => break false,
                }
            };
            if cyclic {
                let name = vars[i].name;
                if let Some(at) = self.type_param_span(class, name) {
                    diagnostics.push(
                        Diagnostic::error(messages::CYCLIC_INHERITANCE)
                            .arg(name.as_str())
                            .at(at),
                    );
                }
                vars[i].class_bound = Some(self.syms.object_type());
            }
        }
    }

    fn type_param_span(&self, class: ClassId, name: Symbol) -> Option<Span> {
        let index = self.class_index(class)?;
        let file = self.files[self.classes()[index].file].file;
        let decl = self.decl(index)?;
        decl.syntax()
            .descendants()
            .filter_map(ast::TypeParameter::cast)
            .find(|p| {
                p.name()
                    .is_some_and(|t| ast::token_name(&t) == name.as_str())
            })
            .map(|p| node_span(file, crate::attr::start(p.syntax()), p.syntax()))
    }

    fn throws(
        &self,
        scope: &TypeScope<'_>,
        types: &Types<'_>,
        cx: &dyn TypeContext,
        clause: Option<ast::ThrowsClause>,
        file: FileId,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Box<[Type]> {
        let Some(clause) = clause else {
            return Box::new([]);
        };
        let throwable = self.syms.throwable_type();
        let mut out = Vec::new();
        for t in clause.types() {
            let ty = scope.resolve_type(&t, diagnostics);
            if matches!(ty, Type::Error) {
                continue;
            }
            let erased = match &ty {
                Type::TypeVar(_) => ty.erasure(cx),
                _ => ty.clone(),
            };
            if !types.is_subtype(&erased, &throwable) {
                diagnostics.push(
                    Diagnostic::error(messages::INCOMPATIBLE_TYPES)
                        .arg(types.display(&ty))
                        .arg(types.display(&throwable))
                        .at(node_span(file, crate::attr::start(t.syntax()), t.syntax())),
                );
                continue;
            }
            out.push(ty);
        }
        out.into_boxed_slice()
    }

    fn parameters(
        &self,
        scope: &TypeScope<'_>,
        list: Option<ast::ParameterList>,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> (Vec<Type>, Vec<ParameterInfo>, bool) {
        let mut params = Vec::new();
        let mut infos = Vec::new();
        let mut varargs = false;
        if let Some(list) = list {
            for p in list.params() {
                let mut ty = match p.ty() {
                    Some(t) => scope.resolve_type(&t, diagnostics),
                    None => Type::Error,
                };
                for _ in 0..p.dims() {
                    ty = Type::array(ty);
                }
                if p.is_varargs() {
                    ty = Type::array(ty);
                    varargs = true;
                }
                let flags = modifier_flags(p.modifiers().as_ref()).0 & Flags::FINAL.0;
                infos.push(ParameterInfo {
                    name: p.name().map(|t| Symbol::intern(&ast::token_name(&t))),
                    flags: Flags(flags),
                });
                params.push(ty);
            }
        }
        (params, infos, varargs)
    }

    pub fn complete_all(&self, model: &Model) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        for file in 0..self.files.len() {
            out.extend(self.scope(model, file).diagnostics.iter().cloned());
        }
        for index in 0..self.classes().len() {
            if self.classes()[index].supported {
                out.extend(self.supers(model, index).diagnostics.iter().cloned());
            }
        }
        for index in 0..self.classes().len() {
            if !self.classes()[index].supported {
                continue;
            }
            if let Some(header) = self.header(model, index) {
                out.extend(header.diagnostics.iter().cloned());
            }
        }
        for index in 0..self.classes().len() {
            let class = &self.classes()[index];
            if !class.supported {
                continue;
            }
            let Some(anno) = self.functional_interface_annotation(model, index) else {
                continue;
            };
            let flags = model
                .complete(class.id)
                .map(|i| i.flags)
                .unwrap_or_default();
            if flags.contains(Flags::INTERFACE) && !flags.contains(Flags::ANNOTATION) {
                continue;
            }
            let pos = crate::attr::start(anno.syntax());
            let file = self.files[class.file].file;
            let simple =
                crate::types::Types::new(model, &self.syms).display(&Type::class(class.id));
            let mut d = Diagnostic::error(crate::messages::BAD_FUNCTIONAL_INTF_ANNO).at(node_span(
                file,
                pos,
                anno.syntax(),
            ));
            d.args = vec![format!("{simple} is not a functional interface"), simple];
            out.push(d);
        }
        out
    }

    pub fn field_constant_cell(
        &self,
        index: usize,
        field: usize,
    ) -> Option<&OnceLock<Option<Const>>> {
        let class = &self.classes()[index];
        let header = class.header.get()?;
        let cells = class
            .constants
            .get_or_init(|| header.fields.iter().map(|_| OnceLock::new()).collect());
        cells.get(field)
    }
}

pub enum TypeOrPackage {
    Type(ClassId),
    Package(String),
    Missing,
}

#[derive(Clone)]
pub struct TypeScope<'a> {
    pub model: &'a Model,
    pub sources: &'a Sources,
    pub file_index: usize,
    pub class: Option<ClassId>,
    pub vars: Vec<(Symbol, TypeVarId, bool)>,
    pub static_ctx: bool,
}

struct LocalCx<'a> {
    model: &'a Model,
    class: ClassId,
    vars: &'a [TypeVarInfo],
}

impl TypeContext for LocalCx<'_> {
    fn class_name(&self, class: ClassId) -> Symbol {
        self.model.class_name(class)
    }

    fn type_var(&self, var: TypeVarId) -> Option<&TypeVarInfo> {
        if var.class == self.class {
            self.vars.get(var.index as usize)
        } else {
            self.model.type_var_info(var)
        }
    }

    fn object_class(&self) -> ClassId {
        self.model.object_class()
    }
}

fn local_display(types: &Types<'_>, vars: &[TypeVarInfo], class: ClassId, t: &Type) -> String {
    match t {
        Type::TypeVar(v) if v.class == class => vars
            .get(v.index as usize)
            .map(|i| i.name.to_string())
            .unwrap_or_default(),
        Type::Array(c) => format!("{}[]", local_display(types, vars, class, c)),
        other => types.display(other),
    }
}

fn local_sig(
    types: &Types<'_>,
    vars: &[TypeVarInfo],
    class: ClassId,
    tparams: &[TypeVarId],
    name: &str,
    params: &[Type],
) -> String {
    let shown: Vec<String> = params
        .iter()
        .map(|p| local_display(types, vars, class, p))
        .collect();
    let prefix = if tparams.is_empty() {
        String::new()
    } else {
        let names: Vec<String> = tparams
            .iter()
            .map(|v| local_display(types, vars, class, &Type::TypeVar(*v)))
            .collect();
        format!("<{}>", names.join(","))
    };
    format!("{prefix}{name}({})", shown.join(","))
}

pub fn deprecation_flags(mods: Option<&ast::Modifiers>) -> u32 {
    let Some(mods) = mods else {
        return 0;
    };
    let mut out = 0;
    for a in mods.annotations() {
        let named = a.name().is_some_and(|n| {
            let t = n.text();
            t == "Deprecated" || t == "java.lang.Deprecated"
        });
        if !named {
            continue;
        }
        out |= Flags::DEPRECATED.0;
        let for_removal = a.args().is_some_and(|args| {
            args.syntax()
                .children()
                .filter_map(ast::AnnotationPair::cast)
                .any(|pair| {
                    pair.name().is_some_and(|n| n.text() == "forRemoval")
                        && pair
                            .syntax()
                            .last_child()
                            .is_some_and(|value| value.text().to_string().trim() == "true")
                })
        });
        if for_removal {
            out |= Flags::DEPRECATED_REMOVAL.0;
        }
    }
    out
}

pub fn has_annotation(mods: Option<&ast::Modifiers>, simple: &str) -> bool {
    mods.is_some_and(|m| {
        m.annotations().any(|a| {
            a.name().is_some_and(|n| {
                let t = n.text();
                t == simple || t.strip_prefix("java.lang.") == Some(simple)
            })
        })
    })
}

pub fn needs_signature(ty: &Type) -> bool {
    match ty {
        Type::Class(c) => !c.args.is_empty() || c.outer.as_ref().is_some_and(needs_signature),
        Type::Array(c) => needs_signature(c),
        Type::TypeVar(_) | Type::Wildcard(_) => true,
        _ => false,
    }
}

fn has_type_var(ty: &Type) -> bool {
    match ty {
        Type::TypeVar(_) => true,
        Type::Class(c) => c.args.iter().any(has_type_var),
        Type::Array(c) => has_type_var(c),
        Type::Wildcard(w) => match &**w {
            Wildcard::Unbounded => false,
            Wildcard::Extends(b) | Wildcard::Super(b) => has_type_var(b),
        },
        _ => false,
    }
}

pub enum Lookup {
    Found(ClassId),
    Ambiguous,
    NotFound,
}

impl TypeScope<'_> {
    pub fn file_id(&self) -> FileId {
        self.sources.files[self.file_index].file
    }

    pub fn find_type(&self, name: &str) -> Lookup {
        let sym = Symbol::intern(name);
        let scope = self.sources.scope(self.model, self.file_index);
        if let Some(&c) = scope.single.get(&sym) {
            return Lookup::Found(c);
        }
        let package = self.sources.files[self.file_index].package;
        let internal = if package.as_str().is_empty() {
            name.to_string()
        } else {
            format!("{package}/{name}")
        };
        if let Some(c) = self.model.find(&internal) {
            return Lookup::Found(c);
        }
        let mut found: Option<ClassId> = None;
        for p in &scope.on_demand {
            let candidate = format!("{p}/{name}");
            if let Some(c) = self.model.find(&candidate) {
                match found {
                    Some(prev) if prev != c => return Lookup::Ambiguous,
                    _ => found = Some(c),
                }
            }
        }
        match found {
            Some(c) => Lookup::Found(c),
            None => Lookup::NotFound,
        }
    }

    pub fn member_type(&self, owner: ClassId, name: &str) -> Option<ClassId> {
        let candidate = format!("{}${name}", self.model.class_name(owner));
        self.model.find(&candidate)
    }

    fn location(&self) -> String {
        match self.class {
            Some(c) => self.sources.location(self.model, c),
            None => String::new(),
        }
    }

    pub fn resolve_type(&self, ty: &ast::Type, diagnostics: &mut Vec<Diagnostic>) -> Type {
        match ty {
            ast::Type::PrimitiveType(p) => match p.kind() {
                Some(k) => primitive_of(k).map_or(Type::Error, Type::Primitive),
                None => Type::Error,
            },
            ast::Type::VoidType(_) => Type::Void,
            ast::Type::ArrayType(a) => match a.element() {
                Some(e) => {
                    let inner = self.resolve_type(&e, diagnostics);
                    if matches!(inner, Type::Error) {
                        Type::Error
                    } else {
                        Type::array(inner)
                    }
                }
                None => Type::Error,
            },
            ast::Type::ClassType(c) => self.resolve_generic_class(c, diagnostics).0,
            ast::Type::WildcardType(w) => self.wildcard(w, diagnostics),
            other => {
                diagnostics.push(not_implemented(
                    self.file_id(),
                    other.syntax(),
                    "intersection and union types",
                ));
                Type::Error
            }
        }
    }

    pub fn find_type_var(&self, name: &str) -> Option<(TypeVarId, bool)> {
        self.vars
            .iter()
            .rev()
            .find(|(n, _, _)| n.as_str() == name)
            .map(|(_, v, c)| (*v, *c))
    }

    pub fn param_count(&self, class: ClassId) -> usize {
        match self.sources.class_index(class) {
            Some(i) => self.sources.class_vars(i).len(),
            None => self
                .model
                .complete(class)
                .map(|i| i.type_params.len())
                .unwrap_or(0),
        }
    }

    fn wildcard(&self, w: &ast::WildcardType, diagnostics: &mut Vec<Diagnostic>) -> Type {
        let Some(bound) = w.bound() else {
            return Type::Wildcard(std::sync::Arc::new(Wildcard::Unbounded));
        };
        let ty = self.resolve_type(&bound, diagnostics);
        if matches!(ty, Type::Error) {
            return Type::Error;
        }
        if !ty.is_reference() {
            diagnostics.push(self.type_found_req(&ty, "reference", w.syntax()));
            return Type::Error;
        }
        Type::Wildcard(std::sync::Arc::new(match w.bound_kind() {
            Some(SUPER_KW) => Wildcard::Super(ty),
            _ => Wildcard::Extends(ty),
        }))
    }

    pub fn type_found_req(&self, found: &Type, required: &str, node: &SyntaxNode) -> Diagnostic {
        let types = Types::new(self.model, &self.sources.syms);
        let shown = match found {
            Type::TypeVar(v) => match self.vars.iter().find(|(_, id, _)| id == v) {
                Some((name, _, _)) => format!("type parameter {name}"),
                None => format!("type parameter {}", types.display(found)),
            },
            other => types.display(other),
        };
        Diagnostic::error(messages::TYPE_FOUND_REQ)
            .arg(shown)
            .arg(required)
            .at(node_span(self.file_id(), crate::attr::start(node), node))
    }

    pub fn type_args(
        &self,
        args: &ast::TypeArguments,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Option<Vec<Type>> {
        let mut out = Vec::new();
        let mut ok = true;
        for a in args.args() {
            let t = match &a {
                ast::Type::WildcardType(w) => self.wildcard(w, diagnostics),
                other => {
                    let t = self.resolve_type(other, diagnostics);
                    if !matches!(t, Type::Error) && !t.is_reference() {
                        diagnostics.push(self.type_found_req(&t, "reference", other.syntax()));
                        Type::Error
                    } else {
                        t
                    }
                }
            };
            if matches!(t, Type::Error) {
                ok = false;
            }
            out.push(t);
        }
        ok.then_some(out)
    }

    pub fn resolve_generic_class(
        &self,
        ct: &ast::ClassType,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> (Type, bool) {
        if ct.qualifier().is_none()
            && let Some(tok) = ct.name().or_else(|| {
                ct.syntax()
                    .children()
                    .find_map(ast::NameExpr::cast)
                    .and_then(|n| n.name())
            })
            && let Some((var, is_class)) = self.find_type_var(&ast::token_name(&tok))
        {
            if is_class && self.static_ctx {
                diagnostics.push(
                    Diagnostic::error(messages::NON_STATIC_TYPE_VAR)
                        .arg(ast::token_name(&tok).to_string())
                        .at(token_span(self.file_id(), &tok)),
                );
                return (Type::Error, false);
            }
            if let Some(args) = ct.type_arguments() {
                diagnostics.push(
                    Diagnostic::error(messages::TYPE_DOESNT_TAKE_PARAMS)
                        .arg(ast::token_name(&tok).to_string())
                        .at(node_span(
                            self.file_id(),
                            args.syntax().text_range().start(),
                            ct.syntax(),
                        )),
                );
                return (Type::Error, false);
            }
            return (Type::TypeVar(var), false);
        }
        if let Some(q) = ct.qualifier()
            && q.type_arguments().is_some()
        {
            diagnostics.push(not_implemented(
                self.file_id(),
                ct.syntax(),
                "member types of parameterized types",
            ));
            return (Type::Error, false);
        }
        let class = match self.type_or_package(ct, diagnostics, false) {
            TypeOrPackage::Type(c) => c,
            _ => return (Type::Error, false),
        };
        let Some(args) = ct.type_arguments() else {
            return (Type::class(class), false);
        };
        if args.is_diamond() {
            return (Type::class(class), true);
        }
        let Some(actuals) = self.type_args(&args, diagnostics) else {
            return (Type::Error, false);
        };
        let formals = self.param_count(class);
        if actuals.len() != formals {
            let at = node_span(
                self.file_id(),
                args.syntax().text_range().start(),
                ct.syntax(),
            );
            let d = if formals != 0 {
                Diagnostic::error(messages::WRONG_NUMBER_TYPE_ARGS).arg(formals.to_string())
            } else {
                let types = Types::new(self.model, &self.sources.syms);
                Diagnostic::error(messages::TYPE_DOESNT_TAKE_PARAMS).arg(types.simple_name(class))
            };
            diagnostics.push(d.at(at));
            return (Type::Error, false);
        }
        (Type::parameterized(class, actuals, None), false)
    }

    pub fn resolve_class_type(
        &self,
        ct: &ast::ClassType,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Option<ClassId> {
        self.resolve_generic_class(ct, diagnostics).0.class_id()
    }

    fn type_or_package(
        &self,
        ct: &ast::ClassType,
        diagnostics: &mut Vec<Diagnostic>,
        allow_package: bool,
    ) -> TypeOrPackage {
        let file = self.file_id();
        let Some(name_tok) = ct.name().or_else(|| {
            ct.syntax()
                .children()
                .find_map(ast::NameExpr::cast)
                .and_then(|n| n.name())
        }) else {
            return TypeOrPackage::Missing;
        };
        let name = ast::token_name(&name_tok).to_string();
        let dot = first_token(ct.syntax(), DOT);
        match ct.qualifier() {
            None => match self.find_type(&name) {
                Lookup::Found(c) => TypeOrPackage::Type(c),
                Lookup::Ambiguous | Lookup::NotFound if allow_package => {
                    TypeOrPackage::Package(name)
                }
                _ => {
                    diagnostics.push(
                        Diagnostic::error(messages::CANT_RESOLVE_TYPE)
                            .arg(name)
                            .arg(self.location())
                            .at(token_span(file, &name_tok)),
                    );
                    TypeOrPackage::Missing
                }
            },
            Some(q) => {
                let at = match &dot {
                    Some(d) => span(file, d.text_range().start(), ct.syntax().text_range().end()),
                    None => token_span(file, &name_tok),
                };
                match self.type_or_package(&q, diagnostics, true) {
                    TypeOrPackage::Type(owner) => match self.member_type(owner, &name) {
                        Some(c) => TypeOrPackage::Type(c),
                        None => {
                            diagnostics.push(
                                Diagnostic::error(messages::CANT_RESOLVE_TYPE)
                                    .arg(name)
                                    .arg(self.sources.location(self.model, owner))
                                    .at(at),
                            );
                            TypeOrPackage::Missing
                        }
                    },
                    TypeOrPackage::Package(p) => {
                        let internal = format!("{}/{}", p.replace('.', "/"), name);
                        if let Some(c) = self.model.find(&internal) {
                            if !self.sources.class_visible(
                                self.model,
                                c,
                                self.sources.files[self.file_index].package,
                            ) {
                                diagnostics.push(
                                    Diagnostic::error(messages::CLASS_NOT_PUBLIC)
                                        .arg(name)
                                        .arg(p)
                                        .at(at),
                                );
                                return TypeOrPackage::Missing;
                            }
                            return TypeOrPackage::Type(c);
                        }
                        if allow_package {
                            return TypeOrPackage::Package(format!("{p}.{name}"));
                        }
                        let pid = self
                            .model
                            .lookup_package(ModuleId::UNNAMED, &p.replace('.', "/"));
                        let has_sources = self
                            .sources
                            .files
                            .iter()
                            .any(|f| f.package.as_str() == p.replace('.', "/"));
                        if !self.model.package_exists(pid) && !has_sources {
                            diagnostics.push(
                                Diagnostic::error(messages::PACKAGE_DOES_NOT_EXIST)
                                    .arg(p)
                                    .at(at),
                            );
                        } else {
                            diagnostics.push(
                                Diagnostic::error(messages::CANT_RESOLVE_TYPE)
                                    .arg(name)
                                    .arg(format!("package {p}"))
                                    .at(at),
                            );
                        }
                        TypeOrPackage::Missing
                    }
                    TypeOrPackage::Missing => TypeOrPackage::Missing,
                }
            }
        }
    }
}

pub fn primitive_of(kind: merapi_syntax::SyntaxKind) -> Option<PrimitiveType> {
    Some(match kind {
        BOOLEAN_KW => PrimitiveType::Boolean,
        BYTE_KW => PrimitiveType::Byte,
        CHAR_KW => PrimitiveType::Char,
        SHORT_KW => PrimitiveType::Short,
        INT_KW => PrimitiveType::Int,
        LONG_KW => PrimitiveType::Long,
        FLOAT_KW => PrimitiveType::Float,
        DOUBLE_KW => PrimitiveType::Double,
        _ => return None,
    })
}
