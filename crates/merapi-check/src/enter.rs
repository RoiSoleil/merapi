use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use merapi_diag::{Diagnostic, messages as diag_messages};
use merapi_model::{
    ClassId, ClassInfo, ClassSource, Error, ErrorKind, FieldInfo, Flags, MethodInfo, Model,
    ModuleId, Nesting, ParameterInfo, PrimitiveType, Result, SourceCompleter, Type,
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
        let scope = TypeScope {
            model,
            sources: self,
            file_index: class.file,
            class: Some(class.id),
        };
        let types = Types::new(model, &self.syms);
        let mut superclass = None;
        let mut interfaces = Vec::new();
        if let Some(decl) = self.decl(index) {
            let (extends, implements) = match &decl {
                ast::TypeDecl::ClassDecl(d) => (d.extends_clause(), d.implements_clause()),
                ast::TypeDecl::InterfaceDecl(d) => (d.extends_clause(), None),
                _ => (None, None),
            };
            if let Some(tp) = match &decl {
                ast::TypeDecl::ClassDecl(d) => d.type_parameters(),
                ast::TypeDecl::InterfaceDecl(d) => d.type_parameters(),
                _ => None,
            } {
                diagnostics.push(not_implemented(
                    file.file,
                    tp.syntax(),
                    "generic class declarations",
                ));
            }
            let check_super = |ty: &Type,
                               node: &SyntaxNode,
                               want_interface: bool,
                               d: &mut Vec<Diagnostic>|
             -> bool {
                let Some(id) = ty.class_id() else {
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
        let scope = TypeScope {
            model,
            sources: self,
            file_index: class.file,
            class: Some(id),
        };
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
        let mut has_ctor = false;
        if let Some(body) = self.body(index) {
            for (member_index, member) in body.members().enumerate() {
                match member {
                    ast::Member::FieldDecl(f) => {
                        let raw_fflags = modifier_flags(f.modifiers().as_ref());
                        let mut fflags = raw_fflags.0;
                        if class.is_interface {
                            fflags |= Flags::PUBLIC.0 | Flags::STATIC.0 | Flags::FINAL.0;
                        }
                        let base = match f.ty() {
                            Some(t) => scope.resolve_type(&t, &mut diagnostics),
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
                            fields.push(FieldInfo {
                                name,
                                descriptor: Symbol::intern(&ty.descriptor(model)),
                                flags: Flags(fflags),
                                ty,
                                generic_signature: false,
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
                        if let Some(tp) = m.type_parameters() {
                            diagnostics.push(not_implemented(
                                file.file,
                                tp.syntax(),
                                "generic method declarations",
                            ));
                        }
                        let raw_mflags = modifier_flags(m.modifiers().as_ref());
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
                            self.parameters(&scope, m.parameters(), &mut diagnostics);
                        if varargs {
                            mflags |= Flags::VARARGS.0;
                        }
                        let throws = self.throws(
                            &scope,
                            &types,
                            m.throws_clause(),
                            file.file,
                            &mut diagnostics,
                        );
                        let name = Symbol::intern(&ast::token_name(&name_tok));
                        let descriptor =
                            merapi_model::types::method_descriptor(&params, &ret, model);
                        if self.duplicate_method(model, &methods, name, &params) {
                            diagnostics.push(
                                Diagnostic::error(messages::ALREADY_DEFINED_METHOD)
                                    .arg("method")
                                    .arg(format!("{}({})", name, types.display_list(&params)))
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
                        methods.push(MethodInfo {
                            name,
                            descriptor: Symbol::intern(&descriptor),
                            flags: Flags(mflags),
                            type_params: Box::new([]),
                            params: params.into_boxed_slice(),
                            ret,
                            throws,
                            parameters: parameters.into_boxed_slice(),
                            generic_signature: false,
                            signature_throws: false,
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
                        if let Some(tp) = c.type_parameters() {
                            diagnostics.push(not_implemented(
                                file.file,
                                tp.syntax(),
                                "generic constructor declarations",
                            ));
                        }
                        has_ctor = true;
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
                            self.parameters(&scope, c.parameters(), &mut diagnostics);
                        if varargs {
                            mflags |= Flags::VARARGS.0;
                        }
                        let throws = self.throws(
                            &scope,
                            &types,
                            c.throws_clause(),
                            file.file,
                            &mut diagnostics,
                        );
                        let name = Symbol::intern("<init>");
                        if self.duplicate_method(model, &methods, name, &params) {
                            diagnostics.push(
                                Diagnostic::error(messages::ALREADY_DEFINED_METHOD)
                                    .arg("constructor")
                                    .arg(format!(
                                        "{}({})",
                                        class.simple_name,
                                        types.display_list(&params)
                                    ))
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
                        let descriptor =
                            merapi_model::types::method_descriptor(&params, &Type::Void, model);
                        methods.push(MethodInfo {
                            name,
                            descriptor: Symbol::intern(&descriptor),
                            flags: Flags(mflags),
                            type_params: Box::new([]),
                            params: params.into_boxed_slice(),
                            ret: Type::Void,
                            throws,
                            parameters: parameters.into_boxed_slice(),
                            generic_signature: false,
                            signature_throws: false,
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
        if !has_ctor && !class.is_interface {
            let access = (class_flags & (Flags::PUBLIC.0 | Flags::PROTECTED.0 | Flags::PRIVATE.0))
                | class_strict;
            methods.insert(
                0,
                MethodInfo {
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
                },
            );
            method_sources.insert(0, MethodSource::DefaultConstructor);
        }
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
            type_params: Box::new([]),
            type_vars: Box::new([]),
            generic_signature: false,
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
        model: &Model,
        methods: &[MethodInfo],
        name: Symbol,
        params: &[Type],
    ) -> bool {
        methods.iter().any(|m| {
            m.name == name
                && m.params.len() == params.len()
                && m.params
                    .iter()
                    .zip(params)
                    .all(|(a, b)| a.erasure(model) == b.erasure(model))
        })
    }

    fn throws(
        &self,
        scope: &TypeScope<'_>,
        types: &Types<'_>,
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
            if !types.is_subtype(&ty, &throwable) {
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

pub struct TypeScope<'a> {
    pub model: &'a Model,
    pub sources: &'a Sources,
    pub file_index: usize,
    pub class: Option<ClassId>,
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
            ast::Type::ClassType(c) => match self.resolve_class_type(c, diagnostics) {
                Some(id) => Type::class(id),
                None => Type::Error,
            },
            other => {
                diagnostics.push(not_implemented(
                    self.file_id(),
                    other.syntax(),
                    "wildcard, intersection and union types",
                ));
                Type::Error
            }
        }
    }

    pub fn resolve_class_type(
        &self,
        ct: &ast::ClassType,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Option<ClassId> {
        if let Some(args) = ct.type_arguments() {
            diagnostics.push(not_implemented(
                self.file_id(),
                args.syntax(),
                "generic type arguments",
            ));
            return None;
        }
        match self.type_or_package(ct, diagnostics, false) {
            TypeOrPackage::Type(c) => Some(c),
            _ => None,
        }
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
