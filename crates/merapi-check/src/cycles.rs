use merapi_diag::Diagnostic;
use merapi_model::Model;
use merapi_span::{Span, Symbol, TextRange};
use merapi_syntax::ast::{self, AstNode};

use crate::enter::{NestKind, Sources, decl_keyword_pos};
use crate::messages;

#[derive(Default)]
pub struct Cycles {
    pub cyclic: Vec<bool>,
    pub errors: Vec<(usize, Diagnostic)>,
}

#[derive(Clone)]
enum Res {
    Class(usize),
    Package(String),
    Other,
}

struct Checker<'a> {
    sources: &'a Sources,
    model: &'a Model,
    acyclic: Vec<bool>,
    state: Vec<u8>,
    seen: Vec<usize>,
    error_found: bool,
    out: Cycles,
}

fn supertype_nodes(sources: &Sources, index: usize) -> Vec<ast::Type> {
    let Some(decl) = sources.decl(index) else {
        return Vec::new();
    };
    let (extends, implements) = match &decl {
        ast::TypeDecl::ClassDecl(d) => (d.extends_clause(), d.implements_clause()),
        ast::TypeDecl::InterfaceDecl(d) => (d.extends_clause(), None),
        ast::TypeDecl::EnumDecl(d) => (None, d.implements_clause()),
        ast::TypeDecl::RecordDecl(d) => (None, d.implements_clause()),
        _ => (None, None),
    };
    let mut out: Vec<ast::Type> = extends.iter().flat_map(|e| e.types()).collect();
    out.extend(implements.iter().flat_map(|i| i.types()));
    out
}

fn class_type_name(ct: &ast::ClassType) -> Option<String> {
    ct.name()
        .or_else(|| {
            ct.syntax()
                .children()
                .find_map(ast::NameExpr::cast)
                .and_then(|n| n.name())
        })
        .map(|t| ast::token_name(&t).to_string())
}

impl Checker<'_> {
    fn display(&self, index: usize) -> String {
        let classes = self.sources.classes();
        let mut current = &classes[index];
        let mut name = current.simple_name.to_string();
        while current.kind == NestKind::Member
            && let Some(o) = current.outer
        {
            current = &classes[o];
            name = format!("{}.{name}", current.simple_name);
        }
        name
    }

    fn source(&self, id: Option<merapi_model::ClassId>) -> Res {
        match id.and_then(|c| self.sources.class_index(c)) {
            Some(i) => Res::Class(i),
            None => Res::Other,
        }
    }

    fn global(&self, ctx: usize, name: &str) -> Res {
        let file_index = self.sources.classes()[ctx].file;
        let file = &self.sources.files[file_index];
        let package = file.package.as_str();
        let qualified = |n: &str| {
            if package.is_empty() {
                n.to_string()
            } else {
                format!("{package}/{n}")
            }
        };
        let root = self.sources.root(file_index);
        for import in root.imports() {
            if import.is_static() || import.is_module() || import.is_on_demand() {
                continue;
            }
            let Some(n) = import.name() else {
                continue;
            };
            let texts: Vec<String> = n
                .segments()
                .map(|t| ast::token_name(&t).to_string())
                .collect();
            if texts.last().map(String::as_str) != Some(name) {
                continue;
            }
            for k in (1..=texts.len()).rev() {
                if let Some(c) = self
                    .sources
                    .find(self.model, file_index, &texts[..k].join("/"))
                {
                    let mut res = self.source(Some(c));
                    for seg in &texts[k..] {
                        res = self.member(&res, seg, ctx);
                    }
                    return res;
                }
            }
        }
        if let Some(c) = self.sources.find(self.model, file_index, &qualified(name)) {
            return self.source(Some(c));
        }
        for import in root.imports() {
            if import.is_static() || import.is_module() || !import.is_on_demand() {
                continue;
            }
            let Some(n) = import.name() else {
                continue;
            };
            let texts: Vec<String> = n
                .segments()
                .map(|t| ast::token_name(&t).to_string())
                .collect();
            let internal = format!("{}/{name}", texts.join("/"));
            if let Some(c) = self.sources.find(self.model, file_index, &internal) {
                return self.source(Some(c));
            }
        }
        if self
            .sources
            .find(self.model, file_index, &format!("java/lang/{name}"))
            .is_some()
        {
            return Res::Other;
        }
        Res::Package(name.to_string())
    }

    fn simple(&self, ctx: usize, name: &str) -> Res {
        let classes = self.sources.classes();
        let sym = Symbol::intern(name);
        if self.sources.class_vars(ctx).iter().any(|(n, _)| *n == sym) {
            return Res::Other;
        }
        let file_index = classes[ctx].file;
        if let Some(node) = self.sources.class_node(ctx) {
            for anc in node.ancestors().skip(1) {
                if matches!(
                    anc.kind(),
                    merapi_syntax::SyntaxKind::BLOCK
                        | merapi_syntax::SyntaxKind::SWITCH_GROUP
                        | merapi_syntax::SyntaxKind::SWITCH_RULE
                ) {
                    for stmt in anc.children() {
                        if stmt.text_range().start() > node.text_range().start() {
                            break;
                        }
                        if let Some(i) = self.sources.class_at(file_index, &stmt)
                            && classes[i].simple_name == sym
                        {
                            return Res::Class(i);
                        }
                    }
                }
            }
        }
        let mut current = classes[ctx].outer;
        while let Some(o) = current {
            if classes[o].simple_name == sym {
                return Res::Class(o);
            }
            if let Some(m) = self.sources.member_classes_named(o, sym) {
                return self.source(Some(m));
            }
            current = classes[o].outer;
        }
        self.global(ctx, name)
    }

    fn member(&self, owner: &Res, name: &str, ctx: usize) -> Res {
        match owner {
            Res::Class(i) => {
                self.source(self.sources.member_classes_named(*i, Symbol::intern(name)))
            }
            Res::Package(p) => {
                let file_index = self.sources.classes()[ctx].file;
                let internal = format!("{}/{name}", p.replace('.', "/"));
                match self.sources.find(self.model, file_index, &internal) {
                    Some(c) => self.source(Some(c)),
                    None => Res::Package(format!("{p}.{name}")),
                }
            }
            Res::Other => Res::Other,
        }
    }

    fn scan_class_type(&mut self, ct: &ast::ClassType, ctx: usize) -> Res {
        let Some(name) = class_type_name(ct) else {
            return Res::Other;
        };
        let res = match ct.qualifier() {
            Some(q) => {
                let owner = self.scan_class_type(&q, ctx);
                self.member(&owner, &name, ctx)
            }
            None => self.simple(ctx, &name),
        };
        if let Res::Class(i) = res {
            self.check_class(i);
        }
        res
    }

    fn scan_type(&mut self, ty: &ast::Type, ctx: usize) {
        match ty {
            ast::Type::ClassType(ct) => {
                self.scan_class_type(ct, ctx);
            }
            ast::Type::ArrayType(a) => {
                if let Some(e) = a.element() {
                    self.scan_type(&e, ctx);
                }
            }
            _ => {}
        }
    }

    fn check_class(&mut self, c: usize) {
        if self.acyclic[c] {
            return;
        }
        if self.seen.contains(&c) {
            self.error_found = true;
            let class = &self.sources.classes()[c];
            if let Some(decl) = self.sources.decl(c) {
                let file = self.sources.files[class.file].file;
                let at = Span::new(file, TextRange::empty(decl_keyword_pos(&decl)));
                let d = Diagnostic::error(messages::CYCLIC_INHERITANCE)
                    .arg(self.display(c))
                    .at(at);
                self.out.errors.push((c, d));
            }
            for &s in &self.seen {
                self.out.cyclic[s] = true;
                self.acyclic[s] = true;
            }
            return;
        }
        self.seen.push(c);
        for t in supertype_nodes(self.sources, c) {
            self.scan_type(&t, c);
        }
        let class = &self.sources.classes()[c];
        if class.kind == NestKind::Member
            && let Some(o) = class.outer
        {
            self.check_class(o);
        }
        self.seen.pop();
    }

    fn qualifier_classes(&self, c: usize) -> Vec<usize> {
        let mut out = Vec::new();
        for t in supertype_nodes(self.sources, c) {
            let ast::Type::ClassType(ct) = t else {
                continue;
            };
            let mut q = ct.qualifier();
            let mut first = None;
            while let Some(inner) = q {
                q = inner.qualifier();
                first = Some(inner);
            }
            if let Some(f) = first
                && let Some(name) = class_type_name(&f)
                && let Res::Class(i) = self.simple(c, &name)
            {
                out.push(i);
            }
        }
        out
    }

    fn ensure(&mut self, c: usize) {
        if self.state[c] != 0 {
            return;
        }
        self.state[c] = 1;
        for q in self.qualifier_classes(c) {
            self.ensure(q);
        }
        if !self.acyclic[c] {
            self.error_found = false;
            self.seen.clear();
            self.check_class(c);
            if !self.error_found {
                self.acyclic[c] = true;
            }
        }
        self.state[c] = 2;
    }
}

impl Sources {
    pub(crate) fn compute_cycles(&self, model: &Model) -> Cycles {
        let n = self.classes().len();
        let mut checker = Checker {
            sources: self,
            model,
            acyclic: vec![false; n],
            state: vec![0; n],
            seen: Vec::new(),
            error_found: false,
            out: Cycles {
                cyclic: vec![false; n],
                errors: Vec::new(),
            },
        };
        for c in 0..n {
            if self.classes()[c].kind != NestKind::Anonymous {
                checker.ensure(c);
            }
        }
        checker.out
    }
}
