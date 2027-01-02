use merapi_diag::Diagnostic;
use merapi_model::{ClassId, Flags, PrimitiveType, Type};
use merapi_span::{Span, Symbol, TextRange, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};

use crate::attr::{Attr, LocalInfo, is_var, pref, start};
use crate::ecj_pattern::PatternSite;
use crate::enter::node_span;
use crate::generics::{Conversion, TypeOps};
use crate::ir::*;
use crate::messages;

#[derive(Clone, Debug, Default)]
pub(crate) struct Bindings {
    pub when_true: Vec<LocalId>,
    pub when_false: Vec<LocalId>,
    pub null_pattern: bool,
}

pub(crate) const PRIMITIVE_PATTERNS_SINCE: u32 = 23;

impl Bindings {
    pub fn is_empty(&self) -> bool {
        self.when_true.is_empty() && self.when_false.is_empty() && !self.null_pattern
    }

    pub fn negate(self) -> Bindings {
        Bindings {
            when_true: self.when_false,
            when_false: self.when_true,
            null_pattern: false,
        }
    }
}

pub(crate) fn pattern_flips(root: &SyntaxNode) -> rustc_hash::FxHashSet<TextSize> {
    fn decl_name(node: &SyntaxNode) -> Option<String> {
        let tok = match node.kind() {
            CLASS_DECL => ast::ClassDecl::cast(node.clone()).and_then(|d| d.name()),
            INTERFACE_DECL => ast::InterfaceDecl::cast(node.clone()).and_then(|d| d.name()),
            ENUM_DECL => ast::EnumDecl::cast(node.clone()).and_then(|d| d.name()),
            RECORD_DECL => ast::RecordDecl::cast(node.clone()).and_then(|d| d.name()),
            ANNOTATION_TYPE_DECL => {
                ast::AnnotationTypeDecl::cast(node.clone()).and_then(|d| d.name())
            }
            ENUM_CONSTANT => ast::EnumConstant::cast(node.clone()).and_then(|d| d.name()),
            METHOD_DECL => ast::MethodDecl::cast(node.clone()).and_then(|d| d.name()),
            CONSTRUCTOR_DECL => ast::ConstructorDecl::cast(node.clone()).and_then(|d| d.name()),
            COMPACT_CONSTRUCTOR_DECL => {
                ast::CompactConstructorDecl::cast(node.clone()).and_then(|d| d.name())
            }
            _ => None,
        };
        tok.map(|t| t.text().to_string())
    }
    fn last_ident(node: &SyntaxNode) -> Option<String> {
        node.descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| t.kind() == IDENT)
            .last()
            .map(|t| t.text().to_string())
    }
    fn named_class(node: &SyntaxNode) -> Option<String> {
        ast::ClassType::cast(node.clone())
            .and_then(|c| c.name())
            .map(|t| t.text().to_string())
    }
    fn elem_named(ty: &ast::Type) -> Option<String> {
        match ty {
            ast::Type::ClassType(c) => c.name().map(|t| t.text().to_string()),
            ast::Type::ArrayType(a) => a.element().and_then(|e| elem_named(&e)),
            _ => None,
        }
    }
    fn var_ty(ty: &ast::Type) -> Option<String> {
        match ty {
            ast::Type::ClassType(c) => c.name().map(|t| t.text().to_string()),
            _ => None,
        }
    }
    fn collect(
        node: &SyntaxNode,
        sig: usize,
        completed: &mut rustc_hash::FxHashSet<String>,
        supers: &mut rustc_hash::FxHashSet<String>,
        mentioned: &mut rustc_hash::FxHashSet<String>,
    ) {
        match node.kind() {
            CLASS_DECL | INTERFACE_DECL | ENUM_DECL | RECORD_DECL | ANNOTATION_TYPE_DECL => {
                if let Some(name) = decl_name(node) {
                    completed.insert(name.clone());
                    supers.insert(name.clone());
                    mentioned.insert(name);
                }
                for child in node.children() {
                    if matches!(child.kind(), CLASS_BODY | ENUM_BODY) {
                        collect(&child, 0, completed, supers, mentioned);
                    } else {
                        if matches!(
                            child.kind(),
                            EXTENDS_CLAUSE | IMPLEMENTS_CLAUSE | PERMITS_CLAUSE
                        ) {
                            let mut names = Vec::new();
                            fn type_names(n: &SyntaxNode, out: &mut Vec<String>) {
                                if n.kind() == CLASS_TYPE
                                    && let Some(name) = named_class(n)
                                {
                                    out.push(name);
                                }
                                for c in n.children() {
                                    type_names(&c, out);
                                }
                            }
                            type_names(&child, &mut names);
                            for name in names {
                                completed.insert(name.clone());
                                supers.insert(name.clone());
                                mentioned.insert(name);
                            }
                        }
                        collect(&child, sig + 1, completed, supers, mentioned);
                    }
                }
            }
            CLASS_BODY
                if matches!(
                    node.parent().map(|p| p.kind()),
                    Some(NEW_EXPR | ENUM_CONSTANT)
                ) =>
            {
                for child in node.children() {
                    collect(&child, 0, completed, supers, mentioned);
                }
            }
            ENUM_CONSTANT => {
                if let Some(name) = decl_name(node) {
                    completed.insert(name.clone());
                    mentioned.insert(name);
                }
                for child in node.children() {
                    collect(&child, sig, completed, supers, mentioned);
                }
            }
            METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL => {
                if let Some(name) = decl_name(node) {
                    completed.insert(name.clone());
                    mentioned.insert(name);
                }
                for child in node.children() {
                    if child.kind() == BLOCK {
                        collect(&child, 0, completed, supers, mentioned);
                    } else {
                        collect(&child, sig + 1, completed, supers, mentioned);
                    }
                }
            }
            FIELD_DECL => {
                for child in node.children() {
                    if ast::Type::cast(child.clone()).is_some() {
                        collect(&child, sig + 1, completed, supers, mentioned);
                    } else {
                        collect(&child, sig, completed, supers, mentioned);
                    }
                }
            }
            RECORD_COMPONENT => {
                for child in node.children() {
                    collect(&child, sig + 1, completed, supers, mentioned);
                }
            }
            TYPE_PARAMETER => {
                if let Some(name) = ast::TypeParameter::cast(node.clone()).and_then(|t| t.name()) {
                    completed.insert(name.text().to_string());
                    mentioned.insert(name.text().to_string());
                }
                for child in node.children() {
                    collect(&child, sig, completed, supers, mentioned);
                }
            }
            CLASS_TYPE => {
                if sig > 0
                    && let Some(name) = named_class(node)
                {
                    mentioned.insert(name);
                }
                for child in node.children() {
                    collect(&child, sig, completed, supers, mentioned);
                }
            }
            ANNOTATION => {
                if sig > 0
                    && let Some(name) = last_ident(node)
                {
                    completed.insert(name.clone());
                    mentioned.insert(name);
                }
                for child in node.children() {
                    collect(&child, sig, completed, supers, mentioned);
                }
            }
            _ => {
                for child in node.children() {
                    collect(&child, sig, completed, supers, mentioned);
                }
            }
        }
    }
    struct Scan {
        frames: Vec<Vec<TextSize>>,
        flipped: rustc_hash::FxHashSet<TextSize>,
        suppressed: usize,
        completed: rustc_hash::FxHashSet<String>,
        supers: rustc_hash::FxHashSet<String>,
        mentioned: rustc_hash::FxHashSet<String>,
        pattern_types: rustc_hash::FxHashSet<String>,
        var_types: rustc_hash::FxHashMap<String, Option<String>>,
        array_vars: rustc_hash::FxHashSet<String>,
        sig: usize,
    }
    impl Scan {
        fn flush(&mut self) {
            for frame in &mut self.frames {
                frame.clear();
            }
        }
        fn use_completed(&mut self, key: &str) {
            if self.completed.insert(key.to_string()) && self.sig == 0 {
                self.flush();
            }
        }
        fn use_supers(&mut self, key: &str) {
            let fresh = self.supers.insert(key.to_string());
            self.completed.insert(key.to_string());
            if fresh && self.sig == 0 {
                self.flush();
            }
        }
        fn note_var(&mut self, name: &str, ty: &Option<ast::Type>) {
            if matches!(ty, Some(ast::Type::ArrayType(_))) {
                self.array_vars.insert(name.to_string());
            } else {
                self.array_vars.remove(name);
            }
        }
        fn close_frame(&mut self) {
            let pending = self.frames.pop().unwrap_or_default();
            self.flipped.extend(pending);
        }
        fn walk_children(&mut self, node: &SyntaxNode) {
            for child in node.children() {
                self.walk(&child);
            }
        }
        fn walk_signature_children(
            &mut self,
            node: &SyntaxNode,
            body_kind: merapi_syntax::SyntaxKind,
        ) {
            for child in node.children() {
                if child.kind() == body_kind {
                    let saved = self.sig;
                    self.sig = 0;
                    self.walk(&child);
                    self.sig = saved;
                } else {
                    self.sig += 1;
                    self.walk(&child);
                    self.sig -= 1;
                }
            }
        }
        fn unwrap_paren(&self, node: &SyntaxNode) -> SyntaxNode {
            let mut cur = node.clone();
            while cur.kind() == PAREN_EXPR {
                match ast::ParenExpr::cast(cur.clone()).and_then(|p| p.expr()) {
                    Some(e) => cur = e.syntax().clone(),
                    None => break,
                }
            }
            cur
        }
        fn chain_use(&mut self, receiver: &SyntaxNode) {
            let mut cur = receiver.clone();
            loop {
                cur = self.unwrap_paren(&cur);
                match cur.kind() {
                    FIELD_ACCESS => {
                        if let Some(seg) =
                            ast::FieldAccess::cast(cur.clone()).and_then(|f| f.name())
                        {
                            let seg = seg.text();
                            if seg.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
                                let seg = seg.to_string();
                                self.use_supers(&seg);
                            }
                        }
                        match ast::FieldAccess::cast(cur.clone()).and_then(|f| f.receiver()) {
                            Some(r) => cur = r.syntax().clone(),
                            None => break,
                        }
                    }
                    NAME_EXPR => {
                        if let Some(name) = ast::NameExpr::cast(cur.clone()).and_then(|n| n.name())
                        {
                            let text = name.text().to_string();
                            if text.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
                                self.use_supers(&text);
                            } else if let Some(Some(ty)) = self.var_types.get(&text) {
                                let ty = ty.clone();
                                self.use_supers(&ty);
                            }
                        }
                        break;
                    }
                    _ => break,
                }
            }
        }
        fn walk(&mut self, node: &SyntaxNode) {
            match node.kind() {
                CLASS_DECL | INTERFACE_DECL | ENUM_DECL | RECORD_DECL | ANNOTATION_TYPE_DECL => {
                    if let Some(name) = decl_name(node) {
                        self.completed.insert(name.clone());
                        self.supers.insert(name.clone());
                        self.mentioned.insert(name);
                    }
                    self.flush();
                    self.frames.push(Vec::new());
                    for child in node.children() {
                        if matches!(child.kind(), CLASS_BODY | ENUM_BODY) {
                            let saved = self.sig;
                            self.sig = 0;
                            self.walk(&child);
                            self.sig = saved;
                        } else {
                            self.sig += 1;
                            self.walk(&child);
                            self.sig -= 1;
                        }
                    }
                    self.close_frame();
                }
                CLASS_BODY
                    if matches!(
                        node.parent().map(|p| p.kind()),
                        Some(NEW_EXPR | ENUM_CONSTANT)
                    ) =>
                {
                    self.flush();
                    self.frames.push(Vec::new());
                    let saved = self.sig;
                    self.sig = 0;
                    self.walk_children(node);
                    self.sig = saved;
                    self.close_frame();
                }
                INITIALIZER | ENUM_CONSTANT => {
                    self.flush();
                    if node.kind() == ENUM_CONSTANT
                        && let Some(name) = decl_name(node)
                    {
                        self.completed.insert(name.clone());
                        self.mentioned.insert(name);
                    }
                    self.suppressed += 1;
                    self.walk_children(node);
                    self.suppressed -= 1;
                }
                METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL => {
                    if node.children().any(|c| c.kind() == BLOCK) {
                        self.flush();
                    }
                    self.walk_signature_children(node, BLOCK);
                }
                FIELD_DECL => {
                    let decl = ast::FieldDecl::cast(node.clone());
                    let ty = decl.as_ref().and_then(|d| d.ty());
                    if let Some(t) = &ty
                        && let Some(name) = var_ty(t)
                    {
                        self.mentioned.insert(name);
                    }
                    if let Some(d) = &decl
                        && let Some(t) = &ty
                    {
                        let vt = var_ty(t);
                        for declarator in d.declarators() {
                            if let Some(name) = declarator.name() {
                                self.var_types.insert(name.text().to_string(), vt.clone());
                                self.note_var(name.text(), &Some(t.clone()));
                            }
                        }
                    }
                    for child in node.children() {
                        if ast::Type::cast(child.clone()).is_some() {
                            self.sig += 1;
                            self.walk(&child);
                            self.sig -= 1;
                        } else {
                            self.walk(&child);
                        }
                    }
                }
                RECORD_COMPONENT => {
                    if let Some(rc) = ast::RecordComponent::cast(node.clone())
                        && let Some(name) = rc.name()
                    {
                        let vt = rc.ty().and_then(|t| var_ty(&t));
                        if let Some(t) = rc.ty()
                            && let Some(n) = var_ty(&t)
                        {
                            self.mentioned.insert(n);
                        }
                        self.var_types.insert(name.text().to_string(), vt);
                        self.note_var(name.text(), &rc.ty());
                    }
                    self.sig += 1;
                    self.walk_children(node);
                    self.sig -= 1;
                }
                PARAMETER => {
                    if let Some(p) = ast::Parameter::cast(node.clone())
                        && let Some(name) = p.name()
                    {
                        let vt = p.ty().and_then(|t| var_ty(&t));
                        if let Some(t) = p.ty()
                            && let Some(n) = var_ty(&t)
                        {
                            self.mentioned.insert(n);
                        }
                        self.var_types.insert(name.text().to_string(), vt);
                        self.note_var(name.text(), &p.ty());
                    }
                    self.walk_children(node);
                }
                LOCAL_VAR_DECL => {
                    self.flush();
                    if let Some(d) = ast::LocalVarDecl::cast(node.clone())
                        && let Some(t) = d.ty()
                    {
                        if let Some(n) = var_ty(&t) {
                            self.mentioned.insert(n);
                        }
                        let vt = var_ty(&t);
                        for declarator in d.declarators() {
                            if let Some(name) = declarator.name() {
                                self.var_types.insert(name.text().to_string(), vt.clone());
                                self.note_var(name.text(), &Some(t.clone()));
                            }
                        }
                    }
                    self.walk_children(node);
                }
                CATCH_PARAMETER => {
                    self.flush();
                    if let Some(p) = ast::CatchParameter::cast(node.clone())
                        && let Some(name) = p.name()
                    {
                        let vt = p.types().first().and_then(var_ty);
                        if let Some(t) = p.types().first()
                            && let Some(n) = var_ty(t)
                        {
                            self.mentioned.insert(n);
                        }
                        self.var_types.insert(name.text().to_string(), vt);
                        self.note_var(name.text(), &p.types().first().cloned());
                    }
                    self.walk_children(node);
                }
                RESOURCE => {
                    self.flush();
                    if let Some(r) = ast::Resource::cast(node.clone())
                        && let Some(name) = r.declarator().and_then(|d| d.name())
                    {
                        let vt = r.ty().and_then(|t| var_ty(&t));
                        if let Some(t) = r.ty()
                            && let Some(n) = var_ty(&t)
                        {
                            self.mentioned.insert(n);
                        }
                        self.var_types.insert(name.text().to_string(), vt);
                        self.note_var(name.text(), &r.ty());
                    }
                    self.walk_children(node);
                }
                VARIABLE_DECLARATOR => {
                    if node.parent().is_some_and(|p| p.kind() == FIELD_DECL)
                        && ast::VariableDeclarator::cast(node.clone())
                            .is_some_and(|d| d.initializer().is_some())
                    {
                        self.flush();
                    }
                    self.walk_children(node);
                }
                CAST_EXPR => {
                    if let Some(t) = ast::CastExpr::cast(node.clone()).and_then(|c| c.ty())
                        && t.syntax().kind() == CLASS_TYPE
                        && let Some(name) = named_class(t.syntax())
                    {
                        self.mentioned.insert(name.clone());
                        let parameterized = ast::ClassType::cast(t.syntax().clone())
                            .is_some_and(|c| c.type_arguments().is_some());
                        if parameterized {
                            self.use_supers(&name);
                        } else {
                            self.use_completed(&name);
                        }
                    }
                    self.walk_children(node);
                }
                CLASS_LITERAL => {
                    self.use_completed("Class");
                    if let Some(t) =
                        ast::ClassLiteral::cast(node.clone()).and_then(|c| c.class_type())
                        && let Some(name) = named_class(t.syntax())
                    {
                        if !self.completed.contains(&name) && !self.pattern_types.contains(&name) {
                            self.use_completed(&name);
                        } else {
                            self.completed.insert(name);
                        }
                    }
                    self.walk_children(node);
                }
                NEW_EXPR => {
                    if let Some(t) = ast::NewExpr::cast(node.clone()).and_then(|n| n.ty())
                        && let Some(name) = t.name().map(|x| x.text().to_string())
                    {
                        self.mentioned.insert(name.clone());
                        if t.type_arguments().is_some() {
                            self.use_supers(&name);
                        } else {
                            self.use_completed(&name);
                        }
                    }
                    self.walk_children(node);
                }
                INSTANCEOF_EXPR => {
                    for child in node.children() {
                        if child.kind() == CLASS_TYPE
                            && let Some(name) = named_class(&child)
                            && !self.mentioned.contains(&name)
                        {
                            self.mentioned.insert(name.clone());
                            self.use_completed(&name);
                        }
                        self.walk(&child);
                    }
                }
                FIELD_ACCESS => {
                    if let Some(receiver) =
                        ast::FieldAccess::cast(node.clone()).and_then(|f| f.receiver())
                    {
                        self.chain_use(receiver.syntax());
                    }
                    self.walk_children(node);
                }
                METHOD_CALL => {
                    if let Some(receiver) =
                        ast::MethodCall::cast(node.clone()).and_then(|m| m.receiver())
                    {
                        let rs = self.unwrap_paren(receiver.syntax());
                        let mut segments: Vec<String> = Vec::new();
                        {
                            let mut cur = rs.clone();
                            loop {
                                cur = self.unwrap_paren(&cur);
                                match cur.kind() {
                                    FIELD_ACCESS => {
                                        if let Some(seg) = ast::FieldAccess::cast(cur.clone())
                                            .and_then(|f| f.name())
                                        {
                                            segments.push(seg.text().to_string());
                                        }
                                        match ast::FieldAccess::cast(cur.clone())
                                            .and_then(|f| f.receiver())
                                        {
                                            Some(r) => cur = r.syntax().clone(),
                                            None => break,
                                        }
                                    }
                                    NAME_EXPR => {
                                        if let Some(t) =
                                            ast::NameExpr::cast(cur.clone()).and_then(|n| n.name())
                                        {
                                            segments.push(t.text().to_string());
                                        }
                                        break;
                                    }
                                    _ => break,
                                }
                            }
                            segments.reverse();
                        }
                        if segments.len() >= 2
                            && segments[segments.len() - 2] == "System"
                            && matches!(segments.last().map(|s| s.as_str()), Some("out" | "err"))
                        {
                            self.use_supers("PrintStream");
                        }
                        let array_receiver = match rs.kind() {
                            NAME_EXPR => ast::NameExpr::cast(rs.clone())
                                .and_then(|n| n.name())
                                .is_some_and(|t| self.array_vars.contains(t.text())),
                            ARRAY_CREATION_EXPR => true,
                            CAST_EXPR => ast::CastExpr::cast(rs.clone())
                                .and_then(|c| c.ty())
                                .is_some_and(|t| matches!(t, ast::Type::ArrayType(_))),
                            _ => false,
                        };
                        if array_receiver {
                            self.use_supers("Cloneable");
                        }
                        self.chain_use(receiver.syntax());
                    }
                    self.walk_children(node);
                }
                ANNOTATION => {
                    if let Some(name) = last_ident(node) {
                        if self.sig == 0 {
                            self.use_completed(&name);
                        } else {
                            self.completed.insert(name.clone());
                            self.mentioned.insert(name);
                        }
                    }
                    self.walk_children(node);
                }
                TYPE_PATTERN => {
                    self.flush();
                    fn collect_from(
                        node: &SyntaxNode,
                        completed: &mut rustc_hash::FxHashSet<String>,
                    ) {
                        if node.kind() == ANNOTATION
                            && let Some(name) = last_ident(node)
                        {
                            completed.insert(name);
                        }
                        for child in node.children() {
                            collect_from(&child, completed);
                        }
                    }
                    collect_from(node, &mut self.completed);
                    let pat = ast::TypePattern::cast(node.clone());
                    if let Some(p) = &pat
                        && let Some(t) = p.ty()
                        && let Some(name) = elem_named(&t)
                    {
                        self.pattern_types.insert(name.clone());
                        self.mentioned.insert(name);
                    }
                    if self.suppressed == 0
                        && let Some(name) = pat.as_ref().and_then(|t| t.name())
                        && name.text() != "_"
                    {
                        let vt = pat.as_ref().and_then(|p| p.ty()).and_then(|t| var_ty(&t));
                        self.var_types.insert(name.text().to_string(), vt);
                        self.note_var(name.text(), &pat.as_ref().and_then(|p| p.ty()));
                        self.mentioned.insert(name.text().to_string());
                        if let Some(frame) = self.frames.last_mut() {
                            frame.push(name.text_range().start());
                        }
                    }
                }
                FOREACH_STMT => {
                    let mut deferred = None;
                    for child in node.children() {
                        if child.kind() == LOCAL_VAR_DECL {
                            deferred = Some(child);
                        } else {
                            self.walk(&child);
                        }
                    }
                    if let Some(child) = deferred {
                        self.walk(&child);
                    }
                }
                _ => self.walk_children(node),
            }
        }
    }
    let mut completed = rustc_hash::FxHashSet::default();
    let mut supers = rustc_hash::FxHashSet::default();
    let mut mentioned = rustc_hash::FxHashSet::default();
    completed.insert("Object".to_string());
    supers.insert("Object".to_string());
    mentioned.insert("Object".to_string());
    collect(root, 0, &mut completed, &mut supers, &mut mentioned);
    let mut scan = Scan {
        frames: Vec::new(),
        flipped: rustc_hash::FxHashSet::default(),
        suppressed: 0,
        completed,
        supers,
        mentioned,
        pattern_types: rustc_hash::FxHashSet::default(),
        var_types: rustc_hash::FxHashMap::default(),
        array_vars: rustc_hash::FxHashSet::default(),
        sig: 0,
    };
    scan.walk(root);
    scan.flipped
}

fn joins_wildcards(args: &[Expr]) -> bool {
    let wild = |e: &Expr| !crate::infer::capture_identity(&e.ty);
    let several = |found: &[Expr]| found.iter().filter(|e| wild(e)).count() > 1;
    several(args)
        || args.iter().any(|a| match &a.kind {
            ExprKind::ArrayLiteral { elements } => several(elements),
            _ => false,
        })
}

impl<'a, 'c> Attr<'a, 'c> {
    pub(crate) fn take_bindings(&mut self) -> Bindings {
        std::mem::take(&mut self.bindings)
    }

    fn binding_name(&self, id: LocalId) -> Symbol {
        self.locals[id.index()].name
    }

    fn clash(&mut self, at: Span, id: LocalId) {
        if !self.clashes.contains(&id) {
            self.error(messages::MATCH_BINDING_EXISTS, at, &[]);
            self.clashes.push(id);
        }
    }

    fn intersection(&mut self, at: Span, a: &[LocalId], b: &[LocalId]) -> Vec<LocalId> {
        let mut out = Vec::new();
        for &v1 in a {
            for &v2 in b {
                if self.binding_name(v1) == self.binding_name(v2)
                    && !self.clashes.contains(&v1)
                    && !self.clashes.contains(&v2)
                {
                    self.error(messages::MATCH_BINDING_EXISTS, at, &[]);
                    self.clashes.push(v2);
                    out.push(v2);
                }
            }
        }
        out
    }

    fn union(&mut self, at: Span, lists: &[&[LocalId]]) -> Vec<LocalId> {
        let mut out: Vec<LocalId> = Vec::new();
        for list in lists {
            for &v in *list {
                for &o in out.clone().iter() {
                    if self.binding_name(o) == self.binding_name(v)
                        && !self.clashes.contains(&o)
                        && !self.clashes.contains(&v)
                    {
                        self.clash(at, v);
                    }
                }
                out.push(v);
            }
        }
        out
    }

    fn ecj_clashing(&mut self, left: &[LocalId], right: &[LocalId]) {
        for &l in left {
            for &r in right {
                if self.binding_name(l) == self.binding_name(r) {
                    self.ecj_binding_exists(r);
                }
            }
        }
    }

    fn ecj_binding_exists(&mut self, id: LocalId) {
        let local = &self.locals[id.index()];
        let range = self.name_range(local.pos, local.name.as_str());
        let at = Span::new(self.cx.file, range);
        self.error(messages::MATCH_BINDING_EXISTS, at, &[]);
    }

    pub(crate) fn and_bindings(&mut self, at: Span, l: &Bindings, r: &Bindings) -> Bindings {
        if l.is_empty() && r.is_empty() {
            return Bindings::default();
        }
        if self.syms().ecj {
            self.ecj_clashing(&l.when_false, &r.when_false);
            return Bindings {
                when_true: [&l.when_true[..], &r.when_true].concat(),
                ..Default::default()
            };
        }
        let when_true = self.union(at, &[&l.when_true, &r.when_true]);
        let when_false = self.intersection(at, &l.when_false, &r.when_false);
        Bindings {
            when_true,
            when_false,
            null_pattern: false,
        }
    }

    pub(crate) fn or_bindings(&mut self, at: Span, l: &Bindings, r: &Bindings) -> Bindings {
        if l.is_empty() && r.is_empty() {
            return Bindings::default();
        }
        if self.syms().ecj {
            self.ecj_clashing(&l.when_true, &r.when_true);
            return Bindings {
                when_false: [&l.when_false[..], &r.when_false].concat(),
                ..Default::default()
            };
        }
        let when_true = self.intersection(at, &l.when_true, &r.when_true);
        let when_false = self.union(at, &[&l.when_false, &r.when_false]);
        Bindings {
            when_true,
            when_false,
            null_pattern: false,
        }
    }

    pub(crate) fn conditional_bindings(
        &mut self,
        at: Span,
        c: &Bindings,
        t: &Bindings,
        f: &Bindings,
    ) -> Bindings {
        if c.is_empty() && t.is_empty() && f.is_empty() {
            return Bindings::default();
        }
        if self.syms().ecj {
            self.ecj_clashing(&c.when_true, &f.when_true);
            self.ecj_clashing(&c.when_true, &f.when_false);
            self.ecj_clashing(&c.when_false, &t.when_true);
            self.ecj_clashing(&c.when_false, &t.when_false);
            self.ecj_clashing(&t.when_true, &f.when_true);
            self.ecj_clashing(&t.when_false, &f.when_false);
            return Bindings::default();
        }
        let xtzt = self.intersection(at, &c.when_true, &f.when_true);
        let xfyt = self.intersection(at, &c.when_false, &t.when_true);
        let ytzt = self.intersection(at, &t.when_true, &f.when_true);
        let xtzf = self.intersection(at, &c.when_true, &f.when_false);
        let xfyf = self.intersection(at, &c.when_false, &t.when_false);
        let yfzf = self.intersection(at, &t.when_false, &f.when_false);
        let when_true = self.union(at, &[&ytzt, &xtzt, &xfyt]);
        let when_false = self.union(at, &[&yfzf, &xtzf, &xfyf]);
        Bindings {
            when_true,
            when_false,
            null_pattern: false,
        }
    }

    pub(crate) fn case_bindings(
        &mut self,
        at: Span,
        prev: Option<Bindings>,
        current: Bindings,
    ) -> Bindings {
        let Some(prev) = prev else {
            return current;
        };
        if prev.null_pattern {
            return current;
        }
        if current.null_pattern {
            return prev;
        }
        if self.syms().ecj {
            return Bindings {
                when_true: [prev.when_true, current.when_true].concat(),
                ..Default::default()
            };
        }
        let when_true = self.intersection(at, &prev.when_true, &current.when_true);
        let when_false = self.intersection(at, &prev.when_false, &current.when_false);
        Bindings {
            when_true,
            when_false,
            null_pattern: false,
        }
    }

    pub(crate) fn in_bindings<R>(&mut self, ids: &[LocalId], f: impl FnOnce(&mut Self) -> R) -> R {
        let outer = self.bound.len();
        for id in ids {
            let local = &self.locals[id.index()];
            self.bound.push((local.name, local.pos));
        }
        self.scopes.push(ids.to_vec());
        let r = f(self);
        self.scopes.pop();
        self.bound.truncate(outer);
        r
    }

    pub(crate) fn preserve_bindings(&mut self, ids: &[LocalId]) {
        if ids.is_empty() {
            return;
        }
        for &id in ids {
            self.preserved.push((id, self.scopes.len()));
            self.locals[id.index()].kind = VarKind::PreservedBinding;
        }
        if let Some(scope) = self.scopes.last_mut() {
            scope.extend_from_slice(ids);
        }
    }

    pub(crate) fn pattern_variable(&self, id: LocalId) -> bool {
        matches!(
            self.locals[id.index()].kind,
            VarKind::Binding | VarKind::PreservedBinding
        )
    }

    fn declare_binding(
        &mut self,
        name: Symbol,
        ty: Type,
        pos: TextSize,
        at: Span,
        is_final: bool,
    ) -> LocalId {
        self.check_local_hiding(name, VarKind::Binding, pos);
        let id = LocalId(self.locals.len() as u32);
        if self.cx.sources.options.ecj.active
            && let Some(existing) = self.lookup_local(name)
        {
            let outside_lambda = self
                .lambda_start
                .is_some_and(|first| existing.index() < first);
            let key = if outside_lambda {
                messages::LAMBDA_REDECLARES_LOCAL
            } else {
                messages::ALREADY_DEFINED_LOCAL
            };
            if !outside_lambda && self.pattern_variable(existing) {
                let at = Span::new(self.cx.file, self.name_range(pos, name.as_str()));
                self.error(messages::MATCH_BINDING_EXISTS, at, &[]);
            } else {
                self.already_defined(key, at, name.as_str());
            }
        }
        let found = self
            .scopes
            .iter()
            .enumerate()
            .rev()
            .find_map(|(depth, scope)| {
                scope
                    .iter()
                    .rev()
                    .find(|id| self.locals[id.index()].name == name)
                    .map(|&id| (id, depth))
            });
        if let Some((existing, depth)) = found.filter(|_| !self.cx.sources.options.ecj.active) {
            if self.locals[existing.index()].kind == VarKind::Binding
                && self.record_scope.is_none_or(|r| depth >= r)
                && !self.clashes.contains(&existing)
            {
                if !matches!(ty, Type::Error) {
                    self.error(messages::MATCH_BINDING_EXISTS, at, &[]);
                    self.clashes.push(id);
                }
            } else if !self.clashes.contains(&existing) {
                let outside_lambda = self
                    .lambda_start
                    .is_some_and(|first| existing.index() < first);
                let key = if outside_lambda {
                    messages::LAMBDA_REDECLARES_LOCAL
                } else {
                    messages::ALREADY_DEFINED_LOCAL
                };
                self.already_defined(key, at, name.as_str());
            }
        }
        self.locals.push(LocalVar {
            name,
            ty,
            pos,
            synthetic: false,
            is_final,
            constant: false,
            kind: VarKind::Binding,
            annos: Vec::new(),
            decl_annos: Vec::new(),
        });
        self.info.push(LocalInfo {
            is_final,
            constant: None,
            has_init: true,
            kind: VarKind::Binding,
        });
        id
    }

    pub(crate) fn instanceof_pattern(
        &mut self,
        i: &ast::InstanceofExpr,
        pat: &ast::Pattern,
    ) -> Expr {
        let node = i.syntax();
        let pos = pref(node);
        let bool_ty = Type::Primitive(PrimitiveType::Boolean);
        let Some(e) = i.expr() else {
            return Expr::error(pos);
        };
        let v = self.value(&e);
        let expr_ty = v.ty.clone();
        let uncaptured = self.uncaptured_operand(&v);
        let removed = self.primitive_patterns_removed();
        if expr_ty.is_primitive() && !removed {
            if !self.syms().ecj {
                self.check_preview_primitive(e.syntax());
            }
        } else if !v.is_error() && !expr_ty.is_reference() {
            let at = self.span_of(e.syntax());
            let shown = self.display(&expr_ty);
            self.error(messages::TYPE_FOUND_REQ_REFERENCE, at, &[shown]);
            let pattern = self.pattern(pat, &Type::Error);
            if removed && pattern.ty.is_primitive() {
                self.class_or_array_required(pat.syntax(), &pattern.ty);
            }
            self.bindings = Bindings::default();
            if removed && expr_ty.is_primitive() {
                self.bindings.when_true = std::mem::take(&mut self.pattern_bindings);
            }
            return Expr::new(ExprKind::Error, bool_ty, pos);
        }
        self.loose_selector = self.inferred_operand(&v);
        let pattern = self.pattern(pat, &expr_ty);
        if !v.is_error() && !matches!(pattern.ty, Type::Error) {
            let range = || crate::expr::ecj_instanceof_range(node);
            self.ecj_preview_conversion(&pattern.ty, &expr_ty, range);
        }
        let bindings = std::mem::take(&mut self.pattern_bindings);
        let rejected = pattern.ty.is_primitive() && removed;
        if rejected {
            self.class_or_array_required(pat.syntax(), &pattern.ty);
        }
        let mut target = self.tested_type(&pattern, &expr_ty);
        let is_record = matches!(pattern.kind, PatternKind::Record { .. });
        let mut failed = rejected || v.is_error() || matches!(target, Type::Error);
        if !failed && !is_record && self.types().is_subtype(&expr_ty, &target) {
            self.instanceof_feature(
                node,
                crate::features::Feature::UnconditionalPatternsInInstanceof,
            );
        }
        let hidden_target = self.syms().ecj && self.inaccessible_member_class(&target).is_some();
        if !failed
            && !hidden_target
            && !target.is_primitive()
            && !self.types().is_reifiable(&target)
            && self.reifiable_instanceof(node, self.span_of(e.syntax()), &expr_ty, &target)
                == Some(false)
        {
            target = Type::Error;
            failed = true;
        }
        let applies = match self.syms().ecj && !failed && !hidden_target {
            true => {
                let at = Span::new(self.cx.file, crate::expr::ecj_instanceof_range(node));
                let operand = e.syntax();
                self.ecj_pattern_applies(
                    at,
                    &expr_ty,
                    pat,
                    &target,
                    operand,
                    PatternSite::Instanceof,
                )
            }
            false => None,
        };
        if applies == Some(false) {
            target = Type::Error;
            failed = true;
        }
        if !failed
            && applies.is_none()
            && !hidden_target
            && !target.is_primitive()
            && !self.types().is_reifiable(&target)
            && !(self.syms().ecj
                && matches!(expr_ty, Type::TypeVar(_))
                && self.types().is_subtype(&expr_ty, &target))
        {
            let at = self.span_of(e.syntax());
            let mark = self.diags.len();
            if !self.castable_written_pattern(at, &expr_ty, &target, pat, uncaptured) {
                let range = crate::expr::ecj_instanceof_range(node);
                for d in &mut self.diags[mark..] {
                    if d.key == messages::UNSAFE_CAST
                        && let Some(label) = &mut d.primary
                    {
                        label.span = Span::new(self.cx.file, range);
                    }
                }
                target = Type::Error;
                failed = true;
            }
        }
        let castable = if !self.syms().ecj && (expr_ty.is_primitive() || target.is_primitive()) {
            self.types().primitive_castable(&expr_ty, &target)
                && !(target.is_primitive() && crate::types::has_wildcard(&expr_ty))
        } else if expr_ty.is_primitive() || target.is_primitive() {
            self.ecj_primitive_route(&expr_ty, &target)
        } else {
            self.types().is_castable(&expr_ty, &target)
        };
        if !failed && applies.is_none() && !castable {
            if self.permitted_misses(&expr_ty, &target, pos, node) {
                return Expr::error(pos);
            }
            if self.cx.sources.options.ecj.active {
                let at = Span::new(self.cx.file, crate::expr::ecj_instanceof_range(node));
                let args = [
                    self.ecj_operand_display(&expr_ty, e.syntax()),
                    self.display(&target),
                ];
                self.error(messages::INCOMPATIBLE_TYPES_CONDITIONAL, at, &args);
            } else {
                let at = self.span_of(e.syntax());
                let shown = match uncaptured {
                    true => expr_ty.clone(),
                    false => self.captured_operand(at, &expr_ty),
                };
                let args = [self.display(&shown), self.display(&target)];
                self.error(messages::INCOMPATIBLE_TYPES, at, &args);
            }
            failed = true;
        }
        self.bindings = Bindings {
            when_true: bindings,
            when_false: Vec::new(),
            null_pattern: false,
        };
        if failed {
            return Expr::new(ExprKind::Error, bool_ty, pos);
        }
        Expr::new(
            ExprKind::PatternTest {
                expr: Box::new(v),
                unerased: None,
                pattern: Box::new(pattern),
            },
            bool_ty,
            pos,
        )
    }

    pub(crate) fn tested_type(&self, pattern: &Pattern, operand: &Type) -> Type {
        let captured = matches!(&pattern.ty, Type::Class(c)
            if c.args.iter().any(|a| matches!(a, Type::Captured(_))));
        match captured && operand.class_id() == pattern.ty.class_id() {
            true => operand.clone(),
            false => pattern.ty.clone(),
        }
    }

    pub(crate) fn captured_operand(&self, at: Span, ty: &Type) -> Type {
        if self.syms().ecj || !matches!(ty, Type::Class(_)) {
            return ty.clone();
        }
        self.mref_capture(at.range.start(), crate::mref::CAPTURE_ARG, ty)
    }

    pub(crate) fn castable_pattern(&mut self, at: Span, expr_ty: &Type, patt_ty: &Type) -> bool {
        self.castable_pattern_from(at, expr_ty, patt_ty, true)
    }

    pub(crate) fn castable_written_pattern(
        &mut self,
        at: Span,
        expr_ty: &Type,
        patt_ty: &Type,
        written: &ast::Pattern,
        uncaptured: bool,
    ) -> bool {
        let inferred = self.syms().ecj
            && match written {
                ast::Pattern::RecordPattern(r) => {
                    let ty = r.ty();
                    !matches!(ty, Some(ast::Type::ClassType(t)) if t.type_arguments().is_some())
                }
                _ => false,
            };
        self.castable_pattern_from(at, expr_ty, patt_ty, !inferred && !uncaptured)
    }

    fn castable_pattern_from(
        &mut self,
        at: Span,
        expr_ty: &Type,
        patt_ty: &Type,
        captured: bool,
    ) -> bool {
        if matches!(expr_ty, Type::Error) || matches!(patt_ty, Type::Error) {
            return false;
        }
        let primitive = !self.syms().ecj && (expr_ty.is_primitive() || patt_ty.is_primitive());
        let conv = if !primitive && captured {
            self.castable_from(expr_ty, patt_ty)
        } else if !primitive {
            self.types().is_castable_conv(expr_ty, patt_ty)
        } else if self.types().primitive_castable(expr_ty, patt_ty)
            && !(patt_ty.is_primitive() && crate::types::has_wildcard(expr_ty))
        {
            Conversion::Unchecked
        } else {
            Conversion::No
        };
        let shown = |a: &Self| match captured {
            true => a.captured_operand(at, expr_ty),
            false => expr_ty.clone(),
        };
        if conv == Conversion::No {
            let args = [self.display(&shown(self)), self.display(patt_ty)];
            self.error(messages::INCOMPATIBLE_TYPES, at, &args);
            return false;
        }
        if primitive {
            return self.castable_primitive(at, expr_ty, patt_ty);
        }
        if expr_ty.is_primitive() || patt_ty.is_primitive() {
            if self.primitive_patterns_removed()
                && !(expr_ty.is_primitive() && patt_ty.is_primitive() && expr_ty == patt_ty)
            {
                let args = [self.display(expr_ty), self.display(patt_ty)];
                self.error(messages::PATTERN_NOT_APPLICABLE, at, &args);
                return false;
            }
            if !self.types().primitive_pattern_castable(expr_ty, patt_ty) {
                let args = [self.display(&shown(self)), self.display(patt_ty)];
                self.error(messages::INCOMPATIBLE_TYPES, at, &args);
                return false;
            }
            return true;
        }
        if conv == Conversion::Unchecked
            && !crate::enter::mentions_unresolved_class(self.model(), patt_ty)
        {
            if self.syms().ecj {
                let found = self.ecj_direct_capture(expr_ty);
                let args = [self.ecj_captured_type(&found), self.ecj_short_type(patt_ty)];
                self.error(messages::UNSAFE_CAST, at, &args);
                return false;
            }
            let args = [self.display(&shown(self)), self.display(patt_ty)];
            let key = match self.syms().ecj && self.cx.sources.options.source >= 16 {
                true => messages::UNSAFE_CAST,
                false => messages::INSTANCEOF_REIFIABLE_NOT_SAFE,
            };
            self.error(key, at, &args);
            return false;
        }
        true
    }

    pub(crate) fn instanceof_feature(
        &mut self,
        node: &SyntaxNode,
        feature: crate::features::Feature,
    ) -> bool {
        let level = self.cx.sources.options.source;
        if feature.allowed_in(level) {
            return false;
        }
        let pos = node
            .children_with_tokens()
            .filter_map(|e| e.into_token())
            .find(|t| t.kind() == merapi_syntax::SyntaxKind::INSTANCEOF_KW)
            .map_or_else(|| pref(node), |t| t.text_range().start());
        let at = Span::new(self.cx.file, merapi_span::TextRange::empty(pos));
        self.diags.push(feature.diagnostic(level, at));
        true
    }

    fn ecj_instanceof_not_reifiable(&mut self, node: &SyntaxNode, test: &Type) {
        let mut leaf = test;
        let mut dimensions = String::new();
        while let Type::Array(element) = leaf {
            leaf = element;
            dimensions += "[]";
        }
        let erased = self.types().erasure(leaf);
        let count = erased
            .class_id()
            .map_or(0, |c| self.types().type_params(c).len());
        let mut form = self.display(&erased);
        if count > 0 {
            form += &format!("<{}>", vec!["?"; count].join(","));
        }
        let key = match leaf {
            Type::TypeVar(_) => messages::ECJ_INSTANCEOF_TYPE_PARAMETER,
            _ => messages::ECJ_INSTANCEOF_PARAMETERIZED,
        };
        let whole = crate::unused::trimmed_range(node);
        let named = node.children().filter_map(ast::Type::cast).last();
        let end = named.map_or(whole.end(), |ty| {
            crate::ecj_analyses::type_name_range(ty.syntax()).end()
        });
        let range = merapi_span::TextRange::new(whole.start(), end);
        let args = [self.display(test), form + &dimensions];
        self.error(key, Span::new(self.cx.file, range), &args);
    }

    pub(crate) fn reifiable_instanceof(
        &mut self,
        node: &SyntaxNode,
        at: Span,
        expr_ty: &Type,
        test: &Type,
    ) -> Option<bool> {
        let feature = crate::features::Feature::ReifiableTypesInstanceof;
        if feature.allowed_in(self.cx.sources.options.source) {
            return None;
        }
        if self.cx.sources.options.ecj.active {
            self.ecj_instanceof_not_reifiable(node, test);
            return Some(false);
        }
        if self.cx.reifiable_reported.get() {
            return Some(self.castable_pattern(at, expr_ty, test));
        }
        self.instanceof_feature(node, feature);
        if !self.speculative {
            self.cx.reifiable_reported.set(true);
        }
        let index = self.diags.len() - 1;
        let mark = self.diags.len();
        self.castable_pattern(at, expr_ty, test);
        let fallback: Vec<_> = self.diags.drain(mark..).collect();
        self.diags[index].fallback = fallback;
        Some(false)
    }

    pub(crate) fn primitive_patterns_removed(&self) -> bool {
        let options = &self.cx.sources.options;
        !options.ecj.active && (options.javac >= 28 || options.javac < PRIMITIVE_PATTERNS_SINCE)
    }

    pub(crate) fn ecj_primitive_route(&self, expr: &Type, patt: &Type) -> bool {
        if !self.cx.preview {
            return false;
        }
        self.cx.uses_preview.set(true);
        let boolean = |p: &PrimitiveType| *p == PrimitiveType::Boolean;
        match (expr, patt) {
            (Type::Null, _) => true,
            (Type::Primitive(from), Type::Primitive(to)) => boolean(from) == boolean(to),
            (Type::Primitive(from), _) => self.types().is_subtype(&self.syms().boxed(*from), patt),
            (_, Type::Primitive(to)) => {
                let erased = self.types().erasure(expr);
                match self.syms().unboxed(&erased) {
                    Some(from) => crate::types::prim_widens(from, *to),
                    None => {
                        let boxed = self.types().erasure(&self.syms().boxed(*to));
                        self.types().is_subtype(&boxed, &erased)
                    }
                }
            }
            _ => true,
        }
    }

    fn castable_primitive(&mut self, at: Span, expr_ty: &Type, patt_ty: &Type) -> bool {
        let same = expr_ty.is_primitive() && expr_ty == patt_ty;
        if !same && self.primitive_patterns_removed() {
            let args = [self.display(expr_ty), self.display(patt_ty)];
            self.error(messages::PATTERN_NOT_APPLICABLE, at, &args);
            return false;
        }
        if !same {
            self.check_preview_primitive_span(at);
        }
        true
    }

    pub(crate) fn value_classes_enabled(&self) -> bool {
        let options = &self.cx.sources.options;
        self.cx.preview && options.javac >= 28 && options.source >= 28
    }

    pub(crate) fn class_or_array_required(&mut self, node: &SyntaxNode, ty: &Type) {
        let at = self.span_of(node);
        let shown = self.display(ty);
        self.error(messages::TYPE_FOUND_REQ_CLASS_ARRAY, at, &[shown]);
    }

    pub(crate) fn check_preview_primitive(&mut self, node: &SyntaxNode) {
        let at = self.span_of(node);
        self.check_preview_primitive_at(node, at);
    }

    pub(crate) fn check_preview_primitive_at(&mut self, _node: &SyntaxNode, at: Span) {
        self.check_preview_primitive_span(at);
    }

    fn check_preview_primitive_span(&mut self, at: Span) {
        let options = &self.cx.sources.options;
        if options.ecj.active {
            if self.cx.preview {
                self.cx.uses_preview.set(true);
                return;
            }
            self.error(
                messages::PREVIEW_FEATURE_DISABLED_PLURAL,
                at,
                &["primitive patterns".to_string()],
            );
            return;
        }
        let lang = crate::features::Lang::new(
            options.source,
            options.javac,
            options.preview,
            options.force_preview,
        );
        if let Some(d) = lang.check(crate::features::Feature::PrimitivePatterns, at) {
            if d.severity == merapi_diag::Severity::Error {
                self.diags.push(d);
            } else {
                self.warn("preview", d.key, at, &d.args);
                self.cx.uses_preview.set(true);
            }
        }
    }

    pub(crate) fn ecj_preview_conversion(
        &mut self,
        to: &Type,
        from: &Type,
        range: impl FnOnce() -> TextRange,
    ) {
        let int = |t: &Type| matches!(t, Type::Primitive(PrimitiveType::Int));
        if self.syms().ecj
            && self.cx.preview
            && !self.speculative
            && (to.is_primitive() || from.is_primitive())
            && !(int(to) && int(from))
        {
            let at = Span::new(self.cx.file, range());
            let key = crate::ecj_messages::PREVIEW_FEATURE_USED;
            self.diags.push(Diagnostic::warning(key).at(at));
        }
    }

    pub(crate) fn pattern(&mut self, p: &ast::Pattern, target: &Type) -> Pattern {
        self.pattern_bindings.clear();
        self.pattern_inner(p, target, true)
    }

    fn pattern_inner(&mut self, p: &ast::Pattern, target: &Type, top: bool) -> Pattern {
        let node = p.syntax();
        let pos = start(node);
        match p {
            ast::Pattern::MatchAllPattern(_) => Pattern {
                kind: PatternKind::Any,
                ty: target.clone(),
                pos,
            },
            ast::Pattern::TypePattern(tp) => {
                let is_final = tp.modifiers().is_some_and(|m| m.has(FINAL_KW));
                let (ty, annos, preceding_len) = match tp.ty() {
                    Some(ast::Type::ClassType(c)) if is_var(&c) => {
                        let ty = if top && self.cx.sources.options.ecj.active {
                            let at = self.span_of(c.syntax());
                            self.error(messages::VAR_NOT_ALLOWED_HERE, at, &[]);
                            Type::Error
                        } else if top && node.parent().is_some_and(|p| p.kind() != CASE_PATTERN) {
                            Type::Error
                        } else {
                            self.identity_type_at(target, start(c.syntax()));
                            target.clone()
                        };
                        (ty, Vec::new(), 0)
                    }
                    Some(ast::Type::ArrayType(a))
                        if self.syms().ecj
                            && !top
                            && a.syntax()
                                .descendants()
                                .filter_map(ast::ClassType::cast)
                                .any(|c| is_var(&c)) =>
                    {
                        (target.clone(), Vec::new(), 0)
                    }
                    Some(t) => {
                        let ty = self.resolve_type_node(&t);
                        let tested = top
                            && self.syms().ecj
                            && node.parent().is_some_and(|p| p.kind() == INSTANCEOF_EXPR);
                        self.validate_type(&t, &ty, !tested);
                        self.ecj_walk_cast(target, &ty, node);
                        self.identity_type_node(&ty, t.syntax());
                        let (annos, preceding_len) =
                            self.collect_type_annos_parts(tp.syntax(), &t, &ty, Vec::new());
                        (ty, annos, preceding_len)
                    }
                    None => (Type::Error, Vec::new(), 0),
                };
                if !matches!(ty, Type::Error) && !matches!(target, Type::Error) {
                    let range = || crate::unused::trimmed_range(node);
                    self.ecj_preview_conversion(&ty, target, range);
                }
                if ty.is_primitive()
                    && !self.primitive_patterns_removed()
                    && top
                    && !self.syms().ecj
                {
                    self.check_preview_primitive(node);
                }
                let annotations_mark = self.diags.len();
                self.check_annotation_types(tp.syntax(), |a| crate::annotate::DeclKind::Local {
                    var: tp.ty().is_some_and(|t| a.is_var_local(&t)),
                });
                if self.defers_lints() {
                    let javac = self.cx.sources.options.javac;
                    crate::deferred::split_deferred(&mut self.diags, annotations_mark, javac);
                }
                let name = tp.name();
                let var = match &name {
                    Some(tok) if tok.kind() == UNDERSCORE || tok.text() == "_" => None,
                    Some(tok) => {
                        let name = Symbol::intern(&ast::token_name(tok));
                        let npos = tok.text_range().start();
                        let at = node_span(self.cx.file, npos, node);
                        let id = self.declare_binding(name, ty.clone(), npos, at, is_final);
                        let mut annos = annos.clone();
                        if preceding_len > 0
                            && self.cx.sources.options.javac == 27
                            && !self.cx.sources.options.ecj.active
                            && self.cx.pattern_flips().contains(&npos)
                        {
                            annos.rotate_left(preceding_len);
                        }
                        self.locals[id.index()].annos = annos;
                        self.pattern_bindings.push(id);
                        Some(id)
                    }
                    None => None,
                };
                Pattern {
                    kind: PatternKind::Binding(var),
                    ty,
                    pos,
                }
            }
            ast::Pattern::RecordPattern(rp) => {
                let captured = match self.types().mt {
                    Some(mt) if top && !self.syms().ecj => mt.capture(target),
                    _ => target.clone(),
                };
                self.record_pattern(rp, &captured, pos)
            }
        }
    }

    fn ecj_record_pattern_annotations(&mut self, rp: &ast::RecordPattern) {
        let mods = rp.syntax().children().find_map(ast::Modifiers::cast);
        let list: Vec<ast::Annotation> = mods.iter().flat_map(|m| m.annotations()).collect();
        if !list.is_empty() {
            let mark = self.diags.len();
            self.type_use_list(list, false, "");
            self.defer_type_annotation_diags(mark);
        }
        self.body_annotations(
            None,
            rp.ty().as_ref(),
            crate::annotate::DeclKind::Local { var: false },
            "",
        );
    }

    fn ecj_pattern_text(&self, node: &SyntaxNode) -> String {
        let mut out = String::new();
        let mut previous: Option<merapi_syntax::SyntaxKind> = None;
        let tokens = node
            .descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| !t.kind().is_trivia());
        for t in tokens {
            let text = t.text();
            let word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$' | '?');
            let spaced = match previous {
                Some(COMMA) => true,
                Some(GT | R_BRACK) => text.starts_with(word),
                Some(_) => out.ends_with(word) && text.starts_with(word),
                None => false,
            };
            if spaced {
                out.push(' ');
            }
            out.push_str(text);
            previous = Some(t.kind());
        }
        out
    }

    fn record_pattern(&mut self, rp: &ast::RecordPattern, target: &Type, pos: TextSize) -> Pattern {
        let node = rp.syntax();
        let nested = rp.components();
        let at = self.span_at(pos, node);
        if self.syms().ecj && !self.speculative {
            self.ecj_record_pattern_annotations(rp);
        }
        let mut inferred = false;
        let ty = match rp.ty() {
            Some(ast::Type::ClassType(c)) if is_var(&c) => {
                if self.syms().ecj
                    || self.cx.sources.options.source < 10
                    || !node.parent().is_some_and(|p| p.kind() == INSTANCEOF_EXPR)
                {
                    self.error(messages::DECONSTRUCTION_PATTERN_VAR_NOT_ALLOWED, at, &[]);
                }
                Type::Error
            }
            Some(t) => {
                let ty = self.resolve_type_node(&t);
                match ty.class_id() {
                    Some(c) if self.types().is_generic(c) && self.types().is_raw(&ty) => {
                        inferred = self.syms().ecj;
                        let found = match self.syms().ecj {
                            true => self.ecj_record_type(target, c),
                            false => self.instantiate_pattern_type(target, c),
                        };
                        let found = found.or_else(|| self.lenient_pattern_type(target, c));
                        match found {
                            Some(t) => t,
                            None => {
                                if self.syms().ecj {
                                    let shown = self.ecj_pattern_text(node);
                                    self.error(messages::PATTERN_TYPE_CANNOT_INFER, at, &[shown]);
                                    if let Some(outer) = node
                                        .ancestors()
                                        .skip(1)
                                        .find(|p| p.kind() == RECORD_PATTERN)
                                    {
                                        self.ecj_component_mismatch(at, target, c, &outer);
                                    }
                                    return Pattern {
                                        kind: PatternKind::Binding(None),
                                        ty: Type::Error,
                                        pos,
                                    };
                                }
                                self.error(messages::PATTERN_TYPE_CANNOT_INFER, at, &[]);
                                ty
                            }
                        }
                    }
                    _ => {
                        self.validate_type(&t, &ty, true);
                        ty
                    }
                }
            }
            None => Type::Error,
        };
        let record = ty.class_id().filter(|c| {
            self.model()
                .complete(*c)
                .is_ok_and(|i| i.flags.contains(Flags::RECORD))
        });
        let mut components = Vec::new();
        let mut declared = Vec::new();
        let expected: Vec<(Symbol, Symbol, Type)> = match record {
            Some(r) => {
                let site = match self.types().mt {
                    Some(mt) => mt.capture(&ty),
                    None => ty.clone(),
                };
                let raw = inferred && target.class_id() == Some(r) && self.types().is_raw(target);
                let info = self.model().complete(r).ok();
                info.map(|i| {
                    i.record_components
                        .iter()
                        .map(|rc| {
                            let mty = match &rc.ty {
                                Type::TypeVar(_) if raw => self.types().erasure(&rc.ty),
                                _ => self.types().member_type(&site, r, &rc.ty),
                            };
                            let shown = self.upward_type(&mty);
                            declared.push(mty);
                            (rc.name, rc.descriptor, shown)
                        })
                        .collect()
                })
                .unwrap_or_default()
            }
            None => {
                if !matches!(ty, Type::Error) {
                    let shown = self
                        .types()
                        .class_symbol(ty.class_id().unwrap_or(self.cx.class));
                    let shown = match &ty {
                        Type::Class(_) => shown,
                        other => self.display(other),
                    };
                    if self.syms().ecj && matches!(ty, Type::Array(_)) {
                        let key = crate::ecj_messages::RECORD_PATTERN_DIMENSIONS;
                        self.error(key, at, &[]);
                    } else {
                        let mut at = at;
                        if let Some(t) = rp.ty().filter(|_| self.syms().ecj) {
                            at.range = crate::unused::trimmed_range(t.syntax());
                        }
                        self.error(messages::DECONSTRUCTION_PATTERN_ONLY_RECORDS, at, &[shown]);
                    }
                }
                Vec::new()
            }
        };
        let mut out_bindings = Vec::new();
        let mut nested_types = Vec::new();
        self.scopes.push(Vec::new());
        let saved_record_scope = self.record_scope.replace(self.scopes.len() - 1);
        for (i, np) in nested.iter().enumerate() {
            let (cty, accessor) = match expected.get(i) {
                Some((name, desc, t)) => (
                    t.clone(),
                    record.map(|r| MemberRef {
                        owner: r,
                        name: *name,
                        descriptor: Symbol::intern(&format!("(){}", desc)),
                        owner_is_interface: false,
                    }),
                ),
                None => (Type::Error, None),
            };
            let saved = std::mem::take(&mut self.pattern_bindings);
            let nested = match np {
                ast::Pattern::RecordPattern(_) if inferred => declared
                    .get(i)
                    .and_then(|c| self.ecj_nested_target(&ty, c, i)),
                _ => None,
            };
            let p = self.pattern_inner(np, nested.as_ref().unwrap_or(&cty), false);
            let inner = std::mem::replace(&mut self.pattern_bindings, saved);
            if expected.get(i).is_some()
                && !matches!(p.ty, Type::Error)
                && !matches!(cty, Type::Error)
            {
                let pat_at = self.span_at(start(np.syntax()), np.syntax());
                let primitive = p.ty.is_primitive() || cty.is_primitive();
                let applies = match self.syms().ecj && !primitive {
                    true => self.ecj_pattern_applies(
                        pat_at,
                        &declared[i],
                        np,
                        &p.ty,
                        node,
                        PatternSite::Component,
                    ),
                    false => None,
                };
                if self.syms().ecj {
                    let applicable = match primitive {
                        true => p.ty == cty || self.ecj_primitive_route(&cty, &p.ty),
                        false => {
                            applies.is_some()
                                || self.types().is_castable_conv(&cty, &p.ty) != Conversion::No
                        }
                    };
                    if !applicable {
                        let args = [self.display(&cty), self.display(&p.ty)];
                        let key = crate::ecj_messages::RECORD_COMPONENT_MISMATCH;
                        self.error(key, pat_at, &args);
                    } else if !primitive && applies.is_none() {
                        self.castable_pattern_from(pat_at, &cty, &p.ty, false);
                    }
                } else if !primitive {
                    self.castable_pattern_from(pat_at, &cty, &p.ty, false);
                } else if self.types().primitive_castable(&cty, &p.ty) {
                    self.castable_primitive(pat_at, &cty, &p.ty);
                } else {
                    let args = [self.display(&cty), self.display(&p.ty)];
                    self.error(messages::INCOMPATIBLE_TYPES, pat_at, &args);
                }
            }
            let shown = match (
                &p.ty,
                ast::TypePattern::cast(np.syntax().clone()).and_then(|t| t.ty()),
            ) {
                (Type::Error, Some(ast::Type::ClassType(c))) if is_var(&c) => {
                    if self.types().syms.raw {
                        "compiler.misc.type.none".to_string()
                    } else {
                        "<none>".to_string()
                    }
                }
                (Type::Error, Some(t)) => t.syntax().text().to_string().trim().to_string(),
                (ty, _) => self.display(ty),
            };
            nested_types.push(shown);
            if let Some(scope) = self.scopes.last_mut() {
                scope.extend_from_slice(&inner);
            }
            out_bindings.extend_from_slice(&inner);
            if let Some(accessor) = accessor {
                components.push(RecordComponentPattern {
                    accessor,
                    ty: cty,
                    pattern: p,
                });
            }
        }
        self.record_scope = saved_record_scope;
        self.scopes.pop();
        if record.is_some() && expected.len() != nested.len() {
            let req = expected
                .iter()
                .map(|(_, _, t)| self.display(t))
                .collect::<Vec<_>>()
                .join(",");
            let found = nested_types.join(",");
            self.error(
                messages::INCORRECT_NUMBER_OF_NESTED_PATTERNS,
                at,
                &[req, found],
            );
        }
        self.pattern_bindings.extend(out_bindings);
        let kind = match record {
            Some(r) if expected.len() == nested.len() => PatternKind::Record {
                record: r,
                components,
            },
            _ => {
                return Pattern {
                    kind: PatternKind::Binding(None),
                    ty: Type::Error,
                    pos,
                };
            }
        };
        Pattern { kind, ty, pos }
    }

    pub(crate) fn instantiate_pattern_type(&self, expr: &Type, record: ClassId) -> Option<Type> {
        match self.types().mt {
            Some(mt) => mt.instantiate_pattern_type(expr, record),
            None => self.declared_pattern_type(expr, record),
        }
    }

    pub(crate) fn inferred_operand(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::ArrayElement { array, .. } => match &array.kind {
                ExprKind::Local(local) => self.inferred_locals.contains(local),
                ExprKind::Field { .. } => false,
                _ => true,
            },
            ExprKind::CheckCast(e) => self.inferred_operand(e),
            ExprKind::Local(local) => self.inferred_locals.contains(local),
            ExprKind::Field { receiver, .. } => self.inferred_operand(receiver),
            ExprKind::Invoke { receiver, args, .. } => {
                joins_wildcards(args) || receiver.as_ref().is_some_and(|r| self.inferred_operand(r))
            }
            _ => false,
        }
    }

    fn lenient_pattern_type(&self, expr: &Type, record: ClassId) -> Option<Type> {
        if !self.syms().ecj || !self.loose_selector {
            return None;
        }
        let found = self.declared_pattern_type(expr, record)?;
        let safe = match self.types().is_castable_conv(expr, &found) {
            Conversion::Ok => true,
            Conversion::Unchecked => self.types().is_reifiable(&found),
            Conversion::No => false,
        };
        safe.then_some(found)
    }

    fn declared_pattern_type(&self, expr: &Type, record: ClassId) -> Option<Type> {
        let types = self.types();
        if expr.class_id() == Some(record) {
            return Some(expr.clone());
        }
        let params: Vec<_> = types.type_params(record).to_vec();
        let declared = types.this_type(record);
        let mut inst: Vec<Option<Type>> = vec![None; params.len()];
        let mut todo = vec![expr.clone()];
        let mut seen_vars = Vec::new();
        while let Some(cur) = todo.pop() {
            match &cur {
                Type::Intersection(parts) => todo.extend(parts.components.iter().cloned()),
                Type::TypeVar(v) => {
                    if !seen_vars.contains(v) {
                        seen_vars.push(*v);
                        todo.extend(types.type_var_bounds(*v));
                    }
                }
                Type::Class(c) if !c.args.is_empty() => {
                    let sup = types.as_super(&declared, c.class)?;
                    let Some(sc) = sup.as_class() else {
                        continue;
                    };
                    for (sa, ea) in sc.args.iter().zip(c.args.iter()) {
                        if let Type::TypeVar(v) = sa
                            && let Some(i) = params.iter().position(|p| p == v)
                        {
                            if inst[i].is_none() {
                                inst[i] = Some(ea.clone());
                            }
                        } else if !types.is_same_type(sa, ea) && !mentions_params(sa, &params) {
                            return None;
                        }
                    }
                }
                _ => {}
            }
        }
        for (p, t) in params.iter().zip(&inst) {
            if let Some(t @ Type::Class(_)) = t {
                for b in types.type_var_bounds(*p) {
                    if !mentions_params(&b, &params) && !types.is_subtype(t, &b) {
                        return None;
                    }
                }
            }
        }
        let args: Vec<Type> = params
            .iter()
            .zip(inst)
            .map(|(p, t)| {
                t.unwrap_or_else(|| {
                    let bounds = types.type_var_bounds(*p);
                    let object = self.syms().object_type();
                    match bounds.first() {
                        Some(b) if *b != object && !mentions_params(b, &params) => Type::Wildcard(
                            std::sync::Arc::new(merapi_model::Wildcard::Extends(b.clone())),
                        ),
                        _ => Type::Wildcard(std::sync::Arc::new(merapi_model::Wildcard::Unbounded)),
                    }
                })
            })
            .collect();
        Some(types.subst(&declared, &params, &args))
    }
}

pub(crate) fn mentions_params(t: &Type, params: &[merapi_model::TypeVarId]) -> bool {
    match t {
        Type::TypeVar(v) => params.contains(v),
        Type::Class(c) => c.args.iter().any(|a| mentions_params(a, params)),
        Type::Array(c) => mentions_params(c, params),
        Type::Wildcard(w) => match w.as_ref() {
            merapi_model::Wildcard::Extends(b) | merapi_model::Wildcard::Super(b) => {
                mentions_params(b, params)
            }
            _ => false,
        },
        _ => false,
    }
}
