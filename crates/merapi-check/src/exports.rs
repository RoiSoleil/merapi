use merapi_model::{ClassId, Flags, ModuleId, ModuleInfo, ModuleKind, Nesting, Type};
use merapi_syntax::ast::{self, AstNode};
use merapi_syntax::{SyntaxKind, SyntaxNode};

use crate::attr::{Attr, ClassCx};
use crate::lint_messages as lm;

struct Exports {
    current: ModuleId,
}

impl Attr<'_, '_> {
    fn is_api_class(&self, class: ClassId) -> bool {
        let model = self.model();
        let mut current = Some(class);
        for _ in 0..64 {
            let Some(c) = current else {
                return true;
            };
            let Ok(info) = model.complete(c) else {
                return false;
            };
            if !info
                .flags
                .intersects(Flags(Flags::PUBLIC.0 | Flags::PROTECTED.0))
            {
                return false;
            }
            current = match info.nesting {
                Nesting::Member { outer } => Some(outer),
                Nesting::TopLevel => None,
                _ => return false,
            };
        }
        false
    }

    fn module_info_of(&self, module: ModuleId) -> Option<std::sync::Arc<ModuleInfo>> {
        crate::modules::effective_module_info(self.model(), self.cx.sources, module)
    }

    fn export_of(
        &self,
        module: ModuleId,
        package: &str,
    ) -> Option<Option<Box<[merapi_span::Symbol]>>> {
        if self.model().module_kind(module) == ModuleKind::Automatic {
            return Some(None);
        }
        let info = self.module_info_of(module)?;
        info.exports
            .iter()
            .find(|e| e.package.as_str() == package)
            .map(|e| (!e.to.is_empty()).then(|| e.to.clone()))
    }

    fn reaches_transitively(&self, from: ModuleId, target: ModuleId) -> bool {
        let model = self.model();
        let mut todo = vec![from];
        let mut seen = rustc_hash::FxHashSet::default();
        while let Some(current) = todo.pop() {
            if current == target {
                return true;
            }
            if !seen.insert(current) || seen.len() > 512 {
                continue;
            }
            if model.module_kind(current) == ModuleKind::Automatic {
                continue;
            }
            let Some(info) = self.module_info_of(current) else {
                continue;
            };
            for r in info.requires.iter() {
                if r.flags.contains(Flags(0x0020))
                    && let Some(m) = model.module(r.module.as_str())
                {
                    todo.push(m);
                }
            }
        }
        false
    }

    fn check_visible(
        &mut self,
        ex: &Exports,
        what: ClassId,
        in_super: bool,
        pos: merapi_span::TextSize,
        node: &SyntaxNode,
    ) {
        let model = self.model();
        let module = model.class_module(what);
        let kind = match model.complete(what) {
            Ok(i) if i.flags.contains(Flags::ANNOTATION) => "class",
            Ok(i) if i.flags.contains(Flags::ENUM) => "enum",
            Ok(i) if i.flags.contains(Flags::RECORD) => "record",
            Ok(i) if i.is_interface() => "interface",
            _ => "class",
        };
        let args = [
            kind.to_string(),
            self.types().class_symbol(what),
            model.module_name(module).to_string(),
        ];
        let at = self.span_at(pos, node);
        if !self.is_api_class(what) && !in_super {
            self.warn("exports", lm::LEAKS_NOT_ACCESSIBLE, at, &args);
            return;
        }
        let name = model.class_name(what);
        let package = name.as_str().rsplit_once('/').map_or("", |(p, _)| p);
        let Some(export) = self.export_of(module, package) else {
            self.warn("exports", lm::LEAKS_NOT_ACCESSIBLE_UNEXPORTED, at, &args);
            return;
        };
        if export.is_some() {
            self.warn(
                "exports",
                lm::LEAKS_NOT_ACCESSIBLE_UNEXPORTED_QUALIFIED,
                at,
                &args,
            );
        }
        if module != ex.current
            && model.module_name(module).as_str() != "java.base"
            && !self.reaches_transitively(ex.current, module)
        {
            self.warn(
                "exports",
                lm::LEAKS_NOT_ACCESSIBLE_NOT_REQUIRED_TRANSITIVE,
                at,
                &args,
            );
        }
    }

    fn exported_type(&mut self, ex: &Exports, node: &ast::Type, in_super: bool) {
        let root = node.syntax().clone();
        let type_annotations: Vec<ast::Annotation> = root
            .descendants()
            .filter_map(ast::Annotation::cast)
            .filter(|a| {
                a.syntax()
                    .ancestors()
                    .skip(1)
                    .take_while(|n| *n != root)
                    .all(|n| n.kind() != SyntaxKind::ANNOTATION)
            })
            .collect();
        self.exported_annotations(ex, type_annotations.into_iter());
        let mut ignored = Vec::new();
        let ty = self.scope.resolve_type(node, &mut ignored);
        self.exported_type_as(ex, node, &ty, in_super);
    }

    fn exported_type_as(&mut self, ex: &Exports, node: &ast::Type, ty: &Type, in_super: bool) {
        match (node, ty) {
            (ast::Type::ArrayType(a), Type::Array(c)) => {
                if let Some(e) = a.element() {
                    self.exported_type_as(ex, &e, c, in_super);
                }
            }
            (ast::Type::ClassType(ct), Type::Class(c)) => {
                self.exported_class_ref(ex, c.class, ct.syntax(), in_super);
                if let Some(args) = ct.type_arguments() {
                    for (n, a) in args.args().zip(c.args.iter()) {
                        self.exported_type_as(ex, &n, a, false);
                    }
                }
            }
            (ast::Type::WildcardType(w), Type::Wildcard(wt)) => {
                if let (
                    Some(b),
                    merapi_model::Wildcard::Extends(t) | merapi_model::Wildcard::Super(t),
                ) = (w.bound(), &**wt)
                {
                    self.exported_type_as(ex, &b, t, false);
                }
            }
            _ => {}
        }
    }

    fn exported_class_ref(
        &mut self,
        ex: &Exports,
        class: ClassId,
        node: &SyntaxNode,
        in_super: bool,
    ) {
        let qualifier = node
            .children()
            .find(|n| n.kind() == SyntaxKind::CLASS_TYPE)
            .and_then(ast::ClassType::cast);
        if let Some(q) = qualifier {
            let qt = ast::Type::ClassType(q);
            let mut ignored = Vec::new();
            let resolved = self.scope.resolve_type(&qt, &mut ignored);
            if matches!(resolved, Type::Class(_)) {
                self.exported_type_as(ex, &qt, &resolved, in_super);
                return;
            }
        }
        let _ = class;
        let pos = crate::lints::type_name_pos(node);
        self.check_visible(ex, class, in_super, pos, node);
    }

    fn exported_annotations(
        &mut self,
        ex: &Exports,
        annotations: impl Iterator<Item = ast::Annotation>,
    ) {
        for a in annotations {
            let Some(name) = a.name() else {
                continue;
            };
            let tokens: Vec<_> = name.segments().collect();
            let segments: Vec<String> = tokens
                .iter()
                .map(|t| ast::token_name(t).to_string())
                .collect();
            let Some(class) = self.scope.resolve_dotted(&segments, a.syntax()) else {
                continue;
            };
            let documented = self
                .model()
                .complete(class)
                .is_ok_and(|i| i.annotation_meta.documented);
            if !documented {
                continue;
            }
            let mut first_type = None;
            for i in 0..segments.len() {
                if let Some(c) = self.scope.resolve_dotted(&segments[..=i], a.syntax()) {
                    first_type = Some((i, c));
                    break;
                }
            }
            if let Some((i, c)) = first_type {
                let pos = if i == 0 {
                    tokens[0].text_range().start()
                } else {
                    let mut dot = tokens[i].text_range().start();
                    for t in name
                        .syntax()
                        .children_with_tokens()
                        .filter_map(|e| e.into_token())
                    {
                        if t.kind() == SyntaxKind::DOT
                            && t.text_range().end() <= tokens[i].text_range().start()
                        {
                            dot = t.text_range().start();
                        }
                    }
                    dot
                };
                let node = a.syntax().clone();
                self.check_visible(ex, c, false, pos, &node);
            }
            if let Some(args) = a.args() {
                self.exported_expr_types(ex, args.syntax());
            }
        }
    }

    fn exported_expr_types(&mut self, ex: &Exports, node: &SyntaxNode) {
        for child in node.children() {
            if let Some(cl) = ast::ClassLiteral::cast(child.clone()) {
                if let Some(t) = cl.class_type() {
                    self.exported_type(ex, &t, false);
                }
                continue;
            }
            if let Some(a) = ast::Annotation::cast(child.clone()) {
                self.exported_annotations(ex, std::iter::once(a));
                continue;
            }
            if child.kind() == SyntaxKind::FIELD_ACCESS {
                let mut segments: Vec<(String, merapi_span::TextSize)> = Vec::new();
                if qualified_segments(&child, &mut segments) {
                    let names: Vec<String> = segments.iter().map(|(n, _)| n.clone()).collect();
                    let found = (1..names.len()).find_map(|k| {
                        self.scope
                            .resolve_dotted(&names[..k], &child)
                            .map(|c| (k, c))
                    });
                    if let Some((k, c)) = found {
                        let pos = segments[k - 1].1;
                        self.check_visible(ex, c, false, pos, &child);
                    }
                    continue;
                }
            }
            self.exported_expr_types(ex, &child);
        }
    }

    pub(crate) fn lint_exports(&mut self, cx: &ClassCx<'_>, members: &[ast::Member]) {
        let model = self.model();
        let module = model.class_module(cx.class);
        if module == ModuleId::UNNAMED || !self.is_api_class(cx.class) {
            return;
        }
        let Some(info) = self.module_info_of(module) else {
            return;
        };
        let name = model.class_name(cx.class);
        let package = name.as_str().rsplit_once('/').map_or("", |(p, _)| p);
        let Some(current_export) = info.exports.iter().find(|e| e.package.as_str() == package)
        else {
            return;
        };
        if !current_export.to.is_empty() {
            return;
        }
        let ex = Exports { current: module };
        let Some(decl) = cx.sources.decl(cx.index) else {
            return;
        };
        let (tps, extends, implements) = match &decl {
            ast::TypeDecl::ClassDecl(d) => (
                d.type_parameters(),
                d.extends_clause(),
                d.implements_clause(),
            ),
            ast::TypeDecl::InterfaceDecl(d) => (d.type_parameters(), d.extends_clause(), None),
            ast::TypeDecl::RecordDecl(d) => (d.type_parameters(), None, d.implements_clause()),
            ast::TypeDecl::EnumDecl(d) => (None, None, d.implements_clause()),
            _ => (None, None, None),
        };
        let class_mods = crate::enter::decl_modifiers(&decl);
        self.exported_annotations(&ex, class_mods.iter().flat_map(|m| m.annotations()));
        for p in tps.iter().flat_map(|t| t.params()) {
            for b in p.bounds() {
                self.exported_type(&ex, &b, false);
            }
        }
        for t in extends.iter().flat_map(|e| e.types()) {
            self.exported_type(&ex, &t, true);
        }
        for t in implements.iter().flat_map(|e| e.types()) {
            self.exported_type(&ex, &t, true);
        }
        if let ast::TypeDecl::RecordDecl(r) = &decl {
            for c in r.header().iter().flat_map(|h| h.components()) {
                if let Some(t) = c.ty() {
                    self.exported_type(&ex, &t, false);
                }
            }
        }
        let header = cx.header;
        for (mi, member) in members.iter().enumerate() {
            let saved = self.suppress;
            match member {
                ast::Member::FieldDecl(f) => {
                    let api = header
                        .fields
                        .iter()
                        .enumerate()
                        .find(|(_, fs)| fs.member == mi)
                        .and_then(|(i, _)| cx.info.fields.get(i))
                        .is_some_and(|fi| {
                            fi.flags
                                .intersects(Flags(Flags::PUBLIC.0 | Flags::PROTECTED.0))
                        });
                    if api {
                        self.suppress |=
                            crate::lint::decl_suppressions(f.syntax(), f.modifiers().as_ref());
                        self.exported_annotations(
                            &ex,
                            f.modifiers().iter().flat_map(|m| m.annotations()),
                        );
                        if let Some(t) = f.ty() {
                            self.exported_type(&ex, &t, false);
                        }
                    }
                }
                ast::Member::MethodDecl(_) | ast::Member::ConstructorDecl(_) => {
                    let Some(index) = header
                        .methods
                        .iter()
                        .position(|m| *m == crate::enter::MethodSource::Declared { member: mi })
                    else {
                        continue;
                    };
                    let api = cx.info.methods.get(index).is_some_and(|m| {
                        m.flags
                            .intersects(Flags(Flags::PUBLIC.0 | Flags::PROTECTED.0))
                    });
                    if !api {
                        continue;
                    }
                    let (mods, tps, ret, params, throws) = match member {
                        ast::Member::MethodDecl(m) => (
                            m.modifiers(),
                            m.type_parameters(),
                            m.return_type(),
                            m.parameters(),
                            m.throws_clause(),
                        ),
                        ast::Member::ConstructorDecl(c) => (
                            c.modifiers(),
                            c.type_parameters(),
                            None,
                            c.parameters(),
                            c.throws_clause(),
                        ),
                        _ => continue,
                    };
                    let vars_len = self.scope.vars.len();
                    if let Some(minfo) = cx.info.methods.get(index) {
                        for v in minfo.type_params.iter() {
                            if let Some(info) = cx.model.type_var_info(*v) {
                                self.scope.vars.push((info.name, *v, false));
                            }
                        }
                    }
                    self.suppress |= crate::lint::decl_suppressions(member.syntax(), mods.as_ref());
                    self.exported_annotations(&ex, mods.iter().flat_map(|m| m.annotations()));
                    if let Some(r) = ret {
                        self.exported_type(&ex, &r, false);
                    }
                    for p in tps.iter().flat_map(|t| t.params()) {
                        for b in p.bounds() {
                            self.exported_type(&ex, &b, false);
                        }
                    }
                    if let Some(recv) = params.as_ref().and_then(|l| l.receiver()) {
                        let annotations: Vec<ast::Annotation> = recv
                            .syntax()
                            .descendants()
                            .filter_map(ast::Annotation::cast)
                            .collect();
                        self.exported_annotations(&ex, annotations.into_iter());
                        if let Some(t) = recv.syntax().children().find_map(ast::Type::cast) {
                            self.exported_type(&ex, &t, false);
                        }
                    }
                    for p in params.iter().flat_map(|l| l.params()) {
                        self.exported_annotations(
                            &ex,
                            p.modifiers().iter().flat_map(|m| m.annotations()),
                        );
                        if let Some(t) = p.ty() {
                            self.exported_type(&ex, &t, false);
                        }
                    }
                    for t in throws.iter().flat_map(|t| t.types()) {
                        self.exported_type(&ex, &t, false);
                    }
                    if let ast::Member::MethodDecl(m) = member
                        && let Some(d) = m.default_value()
                    {
                        let node = d.syntax().clone();
                        self.exported_expr_types(&ex, &node);
                    }
                    self.scope.vars.truncate(vars_len);
                }
                _ => {}
            }
            self.suppress = saved;
        }
    }
}

fn qualified_segments(node: &SyntaxNode, out: &mut Vec<(String, merapi_span::TextSize)>) -> bool {
    match node.kind() {
        SyntaxKind::NAME_EXPR => {
            let Some(t) = node
                .children_with_tokens()
                .filter_map(|e| e.into_token())
                .find(|t| t.kind() == SyntaxKind::IDENT)
            else {
                return false;
            };
            out.push((ast::token_name(&t).to_string(), t.text_range().start()));
            true
        }
        SyntaxKind::FIELD_ACCESS => {
            let Some(receiver) = node.children().next() else {
                return false;
            };
            if !qualified_segments(&receiver, out) {
                return false;
            }
            let tokens: Vec<_> = node
                .children_with_tokens()
                .filter_map(|e| e.into_token())
                .filter(|t| !t.kind().is_trivia())
                .collect();
            let (Some(dot), Some(name)) = (
                tokens.iter().find(|t| t.kind() == SyntaxKind::DOT),
                tokens.iter().rfind(|t| t.kind() == SyntaxKind::IDENT),
            ) else {
                return false;
            };
            out.push((ast::token_name(name).to_string(), dot.text_range().start()));
            true
        }
        _ => false,
    }
}
