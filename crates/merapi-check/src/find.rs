use std::cell::{Cell, RefCell};

use merapi_diag::{Diagnostic, MessageKey, Severity};
use merapi_model::Type;
use merapi_span::TextSize;
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::ast::{self, AstNode};
use merapi_syntax::{SyntaxKind, SyntaxNode};
use rowan::{GreenNode, GreenToken, NodeOrToken};

use crate::attr::{Attr, start};
use crate::generics::TypeOps;
use crate::messages;

pub const DIAMOND: u8 = 1;
pub const LAMBDA: u8 = 2;
pub const METHOD: u8 = 4;
pub const LOCAL: u8 = 8;

pub fn modes(flags: &[String], source: u32) -> u8 {
    let Some(opt) = flags.iter().rev().find_map(|f| f.strip_prefix("-XDfind=")) else {
        return 0;
    };
    let names: Vec<&str> = opt.split(',').collect();
    let mut res = if names.contains(&"all") {
        DIAMOND | LAMBDA | METHOD | LOCAL
    } else {
        0
    };
    for (bit, name, allowed) in [
        (DIAMOND, "diamond", true),
        (LAMBDA, "lambda", true),
        (METHOD, "method", true),
        (LOCAL, "local", source >= 10),
    ] {
        if names.contains(&format!("-{name}").as_str()) || !allowed {
            res &= !bit;
        } else if names.contains(&name) {
            res |= bit;
        }
    }
    res
}

struct Found {
    end: TextSize,
    start: TextSize,
    seq: usize,
    diag: Diagnostic,
}

thread_local! {
    static FOUND: RefCell<Vec<Found>> = const { RefCell::new(Vec::new()) };
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
}

pub fn lower_phase_error(d: &Diagnostic) -> bool {
    d.severity == Severity::Error
        && (d.lower || d.key.code == messages::NO_ENCL_INSTANCE_IN_SCOPE.code)
}

pub(crate) fn mark() -> usize {
    FOUND.with(|f| f.borrow().len())
}

pub(crate) fn truncate(mark: usize) {
    FOUND.with(|f| f.borrow_mut().truncate(mark));
}

pub(crate) fn dedupe(mark: usize) {
    FOUND.with(|f| {
        let mut f = f.borrow_mut();
        let mut i = mark;
        while i < f.len() {
            let n = &f[i];
            let seen = f[..mark].iter().any(|o| {
                o.start == n.start && o.end == n.end && o.diag.key.code == n.diag.key.code
            });
            if seen {
                f.remove(i);
            } else {
                i += 1;
            }
        }
    });
}

pub(crate) fn active() -> bool {
    ACTIVE.with(|a| a.get())
}

struct Active;

impl Active {
    fn enter() -> Active {
        ACTIVE.with(|a| a.set(true));
        Active
    }
}

impl Drop for Active {
    fn drop(&mut self) {
        ACTIVE.with(|a| a.set(false));
    }
}

pub(crate) fn take() -> Vec<Diagnostic> {
    let mut found = FOUND.with(|f| std::mem::take(&mut *f.borrow_mut()));
    found.sort_by(|a, b| {
        (a.end, std::cmp::Reverse(a.start), a.seq).cmp(&(b.end, std::cmp::Reverse(b.start), b.seq))
    });
    found.into_iter().map(|f| f.diag).collect()
}

enum Job {
    Diamond(SyntaxNode),
    Lambda(SyntaxNode),
    Method(SyntaxNode),
    Local(SyntaxNode),
    ForEach(SyntaxNode),
}

struct Scan<'s, 'a, 'c> {
    attr: &'s Attr<'a, 'c>,
    modes: u8,
    jobs: Vec<Job>,
}

impl Scan<'_, '_, '_> {
    fn root(&mut self, node: &SyntaxNode) {
        match node.kind() {
            LOCAL_VAR_DECL | RESOURCE => {
                let declared_var = node
                    .children()
                    .find_map(ast::Type::cast)
                    .is_none_or(|t| is_var_type(&t));
                for child in node.children() {
                    if child.kind() == VARIABLE_DECLARATOR
                        && self.modes & LOCAL != 0
                        && !declared_var
                        && ast::VariableDeclarator::cast(child.clone())
                            .and_then(|d| d.initializer())
                            .is_some_and(|init| can_infer(init.syntax()))
                    {
                        self.jobs.push(Job::Local(child.clone()));
                    }
                    self.expr(&child);
                }
            }
            FOREACH_STMT => {
                if self.modes & LOCAL != 0
                    && let Some(f) = ast::ForeachStmt::cast(node.clone())
                    && f.variable()
                        .and_then(|v| v.ty())
                        .is_some_and(|t| !is_var_type(&t))
                {
                    self.jobs.push(Job::ForEach(node.clone()));
                }
                if let Some(e) = ast::ForeachStmt::cast(node.clone()).and_then(|f| f.iterable()) {
                    self.expr(e.syntax());
                }
            }
            FOR_STMT => {
                if let Some(f) = ast::ForStmt::cast(node.clone()) {
                    if let Some(c) = f.condition() {
                        self.expr(c.syntax());
                    }
                    if let Some(u) = f.update() {
                        self.expr(u.syntax());
                    }
                }
            }
            IF_STMT | WHILE_STMT | DO_STMT | SWITCH_STMT | SYNCHRONIZED_STMT => {
                for child in node.children() {
                    if !is_statement(child.kind()) && child.kind() != SWITCH_BLOCK {
                        self.expr(&child);
                    }
                }
            }
            TRY_STMT | LABELED_STMT | BLOCK | CLASS_DECL | INTERFACE_DECL | ENUM_DECL
            | RECORD_DECL | ANNOTATION_TYPE_DECL => {}
            _ => self.expr(node),
        }
    }

    fn expr(&mut self, node: &SyntaxNode) {
        match node.kind() {
            BLOCK | LAMBDA_EXPR | CLASS_BODY => return,
            NEW_EXPR => self.new_expr(node),
            METHOD_CALL
                if self.modes & METHOD != 0
                    && ast::MethodCall::cast(node.clone())
                        .and_then(|m| m.type_arguments())
                        .is_some_and(|t| t.args().next().is_some()) =>
            {
                self.jobs.push(Job::Method(node.clone()));
            }
            _ => {}
        }
        for child in node.children() {
            self.expr(&child);
        }
    }

    fn new_expr(&mut self, node: &SyntaxNode) {
        let Some(n) = ast::NewExpr::cast(node.clone()) else {
            return;
        };
        let body = n.body();
        if self.modes & DIAMOND != 0
            && n.ty()
                .and_then(|t| t.type_arguments())
                .is_some_and(|a| !a.is_diamond())
            && (body.is_none() || self.attr.cx.sources.options.source >= 9)
        {
            self.jobs.push(Job::Diamond(node.clone()));
            return;
        }
        if self.modes & LAMBDA != 0
            && let Some(body) = body
            && let Some(ct) = n.ty()
            && let Some(class) = self
                .attr
                .scope
                .resolve_type(&ast::Type::ClassType(ct), &mut Vec::new())
                .class_id()
            && self
                .attr
                .types()
                .mt
                .is_some_and(|mt| mt.is_functional_interface(class))
            && body
                .syntax()
                .children()
                .filter(|c| c.kind() != ERROR)
                .count()
                == 1
            && body.syntax().children().any(|c| c.kind() == METHOD_DECL)
        {
            self.jobs.push(Job::Lambda(node.clone()));
        }
    }
}

fn is_statement(kind: SyntaxKind) -> bool {
    ast::Stmt::can_cast(kind)
}

fn is_var_type(t: &ast::Type) -> bool {
    matches!(t, ast::Type::ClassType(c) if crate::attr::is_var(c))
}

fn can_infer(init: &SyntaxNode) -> bool {
    fn scan(node: &SyntaxNode, needs_target: bool) -> bool {
        match node.kind() {
            ARRAY_INITIALIZER if needs_target => false,
            ARRAY_INITIALIZER | ARRAY_CREATION_EXPR => true,
            LAMBDA_EXPR | METHOD_REF => !needs_target,
            CAST_EXPR | NEW_EXPR | METHOD_CALL => node.children().all(|c| scan(&c, false)),
            _ => node.children().all(|c| scan(&c, needs_target)),
        }
    }
    scan(init, true)
}

enum EcjTarget {
    None,
    Statement,
    Unchecked,
}

fn explicit_creations(node: &SyntaxNode, stmt: &SyntaxNode, out: &mut Vec<SyntaxNode>) {
    if node != stmt
        && (is_statement(node.kind()) || node.kind() == VARIABLE_DECLARATOR)
        && !matches!(stmt.kind(), LOCAL_VAR_DECL | RESOURCE)
        || matches!(node.kind(), BLOCK | SWITCH_BLOCK | CLASS_BODY)
    {
        return;
    }
    if let Some(n) = ast::NewExpr::cast(node.clone())
        && n.ty()
            .and_then(|t| t.type_arguments())
            .is_some_and(|a| !a.is_diamond())
    {
        out.push(node.clone());
    }
    for child in node.children() {
        if child.kind() == SWITCH_BLOCK && node.kind() == SWITCH_EXPR {
            switch_results(&child, out);
        }
        explicit_creations(&child, stmt, out);
    }
}

fn switch_results(node: &SyntaxNode, out: &mut Vec<SyntaxNode>) {
    for child in node.children() {
        let result = is_rule_result(&child) || node.kind() == YIELD_STMT;
        if result && ast::Expr::can_cast(child.kind()) {
            created_results(&child, out);
        } else if !matches!(child.kind(), CLASS_BODY | LAMBDA_EXPR | SWITCH_EXPR) {
            switch_results(&child, out);
        }
    }
}

fn created_results(node: &SyntaxNode, out: &mut Vec<SyntaxNode>) {
    match node.kind() {
        PAREN_EXPR => node.children().for_each(|c| created_results(&c, out)),
        CONDITIONAL_EXPR => {
            let branches = node.children().skip(1);
            branches.for_each(|c| created_results(&c, out));
        }
        SWITCH_EXPR => {
            let blocks = node.children().filter(|c| c.kind() == SWITCH_BLOCK);
            blocks.for_each(|b| switch_results(&b, out));
        }
        NEW_EXPR => {
            let created = ast::NewExpr::cast(node.clone()).and_then(|n| n.ty());
            let arguments = created.and_then(|t| t.type_arguments());
            if arguments.is_some_and(|a| !a.is_diamond()) {
                out.push(node.clone());
            }
        }
        _ => {}
    }
}

fn is_rule_result(node: &SyntaxNode) -> bool {
    let mut around = node
        .ancestors()
        .skip(1)
        .skip_while(|n| n.kind() == EXPR_STMT);
    around.next().is_some_and(|n| n.kind() == SWITCH_RULE)
        && around
            .find(|n| matches!(n.kind(), SWITCH_EXPR | SWITCH_STMT))
            .is_some_and(|n| n.kind() == SWITCH_EXPR)
}

fn typed_place(node: &SyntaxNode, stmt: &SyntaxNode) -> Option<SyntaxNode> {
    let mut node = node.clone();
    loop {
        if node == *stmt {
            return None;
        }
        if node.kind() == YIELD_STMT || is_rule_result(&node) {
            node = node.ancestors().find(|n| n.kind() == SWITCH_EXPR)?;
            continue;
        }
        let parent = node.parent()?;
        let passes = match parent.kind() {
            PAREN_EXPR | YIELD_STMT | EXPR_STMT => true,
            CONDITIONAL_EXPR => parent.children().next().as_ref() != Some(&node),
            _ => false,
        };
        if !passes {
            return Some(parent);
        }
        node = parent;
    }
}

fn ecj_target(node: &SyntaxNode, stmt: &SyntaxNode) -> EcjTarget {
    let mut around = node.clone();
    while let Some(lambda) = around
        .ancestors()
        .skip(1)
        .take_while(|n| n.kind() != CLASS_BODY)
        .find(|n| n.kind() == LAMBDA_EXPR)
    {
        let argument = typed_place(
            &lambda,
            &lambda.ancestors().last().unwrap_or(lambda.clone()),
        );
        if argument.is_some_and(|p| p.kind() == ARG_LIST) {
            return EcjTarget::Unchecked;
        }
        around = lambda;
    }
    let Some(place) = typed_place(node, stmt) else {
        return match is_rule_result(stmt) || stmt.kind() == YIELD_STMT {
            true => EcjTarget::Unchecked,
            false => EcjTarget::None,
        };
    };
    let assigned = place.kind() != ASSIGN_EXPR
        || place
            .children()
            .next()
            .is_some_and(|target| !target.text_range().contains_range(node.text_range()));
    match place.kind() {
        VARIABLE_DECLARATOR | ARRAY_INITIALIZER | RETURN_STMT | LAMBDA_EXPR | ASSIGN_EXPR
            if assigned =>
        {
            EcjTarget::Statement
        }
        _ => EcjTarget::None,
    }
}

fn mentions_wildcard(ty: &Type) -> bool {
    match ty {
        Type::Wildcard(_) => true,
        Type::Class(c) => c.args.iter().any(mentions_wildcard),
        Type::Array(e) => mentions_wildcard(e),
        _ => false,
    }
}

fn type_text(node: &SyntaxNode) -> String {
    let mut out = String::new();
    let tokens = node.descendants_with_tokens();
    for token in tokens.filter_map(|e| e.into_token()) {
        match token.kind() {
            kind if kind.is_trivia() => {}
            COMMA => out.push_str(", "),
            EXTENDS_KW | SUPER_KW => {
                out.push(' ');
                out.push_str(token.text());
                out.push(' ');
            }
            _ => out.push_str(token.text()),
        }
    }
    out
}

fn token(kind: SyntaxKind, text: &str) -> NodeOrToken<GreenNode, GreenToken> {
    NodeOrToken::Token(GreenToken::new(kind.into(), text))
}

fn padding(len: TextSize) -> NodeOrToken<GreenNode, GreenToken> {
    token(WHITESPACE, &" ".repeat(u32::from(len) as usize))
}

fn relocate(stmt: &SyntaxNode, root: GreenNode) -> Option<SyntaxNode> {
    let root = SyntaxNode::new_root(root);
    let range = stmt.text_range();
    let found = match root.covering_element(range) {
        NodeOrToken::Node(n) => n,
        NodeOrToken::Token(t) => t.parent()?,
    };
    found
        .ancestors()
        .find(|n| n.kind() == stmt.kind() && n.text_range() == range)
}

fn without_type_args(node: &SyntaxNode) -> Option<GreenNode> {
    let ct = ast::NewExpr::cast(node.clone())?.ty()?;
    let args = ct.type_arguments()?;
    let tokens: Vec<_> = args
        .syntax()
        .children_with_tokens()
        .filter_map(|e| e.into_token())
        .filter(|t| !t.kind().is_trivia())
        .collect();
    let (first, last) = (tokens.first()?, tokens.last()?);
    let inner =
        args.syntax().text_range().len() - first.text_range().len() - last.text_range().len();
    let green = GreenNode::new(
        TYPE_ARGUMENTS.into(),
        [
            token(first.kind(), first.text()),
            padding(inner),
            token(last.kind(), last.text()),
        ],
    );
    Some(args.syntax().replace_with(green))
}

fn without_foreach_body(node: &SyntaxNode) -> Option<GreenNode> {
    let body = ast::ForeachStmt::cast(node.clone())?.body()?;
    let len = body.syntax().text_range().len();
    if len < TextSize::from(2) {
        return None;
    }
    let block = GreenNode::new(
        BLOCK.into(),
        [
            token(L_BRACE, "{"),
            padding(len - TextSize::from(2)),
            token(R_BRACE, "}"),
        ],
    );
    let green = node
        .green()
        .replace_child(body.syntax().index(), NodeOrToken::Node(block));
    Some(node.replace_with(green))
}

fn without_call_type_args(node: &SyntaxNode) -> Option<GreenNode> {
    let args = ast::MethodCall::cast(node.clone())?.type_arguments()?;
    let index = args.syntax().index();
    let green = node
        .green()
        .replace_child(index, padding(args.syntax().text_range().len()));
    Some(node.replace_with(green))
}

fn as_lambda(node: &SyntaxNode) -> Option<GreenNode> {
    let n = ast::NewExpr::cast(node.clone())?;
    let method = n
        .body()?
        .syntax()
        .children()
        .find(|c| c.kind() == METHOD_DECL)?;
    let params = method.children().find(|c| c.kind() == PARAMETER_LIST)?;
    let body = method.children().find(|c| c.kind() == BLOCK)?;
    let range = node.text_range();
    let mut children = vec![padding(params.text_range().start() - range.start())];
    children.push(NodeOrToken::Node(params.green().into_owned()));
    let gap = body.text_range().start() - params.text_range().end();
    if gap > TextSize::from(0) {
        children.push(padding(gap));
    }
    children.push(token(ARROW, ""));
    children.push(NodeOrToken::Node(body.green().into_owned()));
    let tail = range.end() - body.text_range().end();
    if tail > TextSize::from(0) {
        children.push(padding(tail));
    }
    let parent = node.parent()?;
    let green = parent.green().replace_child(
        node.index(),
        NodeOrToken::Node(GreenNode::new(LAMBDA_EXPR.into(), children)),
    );
    Some(parent.replace_with(green))
}

struct Saved {
    nested: Vec<crate::ir::ClassUnit>,
    ids: u32,
    uses_assert: bool,
    uses_preview: bool,
    early_reads: usize,
    mref_captures: rustc_hash::FxHashMap<(TextSize, u32, Type), Type>,
    mref_unchecked: std::collections::BTreeMap<u32, (merapi_model::MethodId, Vec<Type>)>,
    ecj_inference_missing: std::collections::BTreeMap<u32, (Type, String)>,
    clashed: usize,
    deferred: crate::annotate::Queues,
}

impl<'a, 'c> Attr<'a, 'c> {
    pub(crate) fn analyze_stmt<R>(
        &mut self,
        node: &SyntaxNode,
        attrib: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let snapshot = self.find_begin();
        let result = attrib(self);
        self.find_end(snapshot, node);
        result
    }

    pub(crate) fn find_begin(&self) -> Option<Attr<'a, 'c>> {
        let options = &self.cx.sources.options;
        let wanted = options.find != 0 || options.ecj.redundant_type_arguments;
        if !wanted || self.speculative || active() {
            return None;
        }
        Some(self.find_fork())
    }

    pub(crate) fn find_end(&mut self, snapshot: Option<Attr<'a, 'c>>, node: &SyntaxNode) {
        let Some(snapshot) = snapshot else {
            return;
        };
        if self.cx.sources.options.ecj.redundant_type_arguments {
            self.ecj_redundant_type_arguments(&snapshot, node);
            return;
        }
        let modes = self.cx.sources.options.find;
        let mut scan = Scan {
            attr: &snapshot,
            modes,
            jobs: Vec::new(),
        };
        scan.root(node);
        let jobs = scan.jobs;
        if jobs.is_empty() {
            return;
        }
        let saved = self.save_cx();
        let active = Active::enter();
        let mut found = Vec::new();
        for job in jobs {
            if let Some(d) = snapshot.run_job(node, job) {
                found.push(d);
            }
        }
        drop(active);
        self.restore_cx(saved);
        let range = node.text_range();
        FOUND.with(|f| {
            let mut f = f.borrow_mut();
            for diag in found {
                let seq = f.len();
                f.push(Found {
                    end: range.end(),
                    start: range.start(),
                    seq,
                    diag,
                });
            }
        });
    }

    fn find_fork(&self) -> Attr<'a, 'c> {
        let mut a = self.fork();
        a.speculative = false;
        a.lambda = self.lambda.as_ref().map(|l| crate::lambda::LambdaCx {
            ret: l.ret.clone(),
            speculative: false,
            returns: Vec::new(),
        });
        a.is_static = self.is_static;
        a.lambda_start = self.lambda_start;
        a.in_compact = self.in_compact;
        a.in_ctor = self.in_ctor;
        a.in_prologue = self.in_prologue;
        a.enum_params = self.enum_params;
        a.init_field = self.init_field;
        a.bindings = self.bindings.clone();
        a
    }

    fn save_cx(&self) -> Saved {
        let cx = self.cx;
        let deferred = crate::annotate::snapshot_queues();
        Saved {
            nested: std::mem::take(&mut *cx.nested.borrow_mut()),
            ids: cx.ids.get(),
            uses_assert: cx.uses_assert.get(),
            uses_preview: cx.uses_preview.get(),
            early_reads: cx.early_reads.borrow().len(),
            mref_captures: cx.mref_captures.borrow().clone(),
            mref_unchecked: cx.mref_unchecked.borrow().clone(),
            ecj_inference_missing: cx.ecj_inference_missing.borrow().clone(),
            clashed: cx.clashed.borrow().len(),
            deferred,
        }
    }

    fn restore_cx(&self, saved: Saved) {
        let cx = self.cx;
        *cx.nested.borrow_mut() = saved.nested;
        cx.ids.set(saved.ids);
        cx.uses_assert.set(saved.uses_assert);
        cx.uses_preview.set(saved.uses_preview);
        cx.early_reads.borrow_mut().truncate(saved.early_reads);
        *cx.mref_captures.borrow_mut() = saved.mref_captures;
        *cx.mref_unchecked.borrow_mut() = saved.mref_unchecked;
        *cx.ecj_inference_missing.borrow_mut() = saved.ecj_inference_missing;
        cx.clashed.borrow_mut().truncate(saved.clashed);
        crate::annotate::restore_queues(saved.deferred);
    }

    fn rerun(
        &self,
        stmt: &SyntaxNode,
        root: Option<GreenNode>,
        local: Option<TextSize>,
    ) -> Option<Attr<'a, 'c>> {
        let stmt = match root {
            Some(root) => relocate(stmt, root)?,
            None => stmt.clone(),
        };
        let mut fork = self.find_fork();
        fork.find_local = local;
        fork.reattribute(&stmt);
        Some(fork)
    }

    fn reattribute(&mut self, stmt: &SyntaxNode) {
        let mut out = Vec::new();
        if let Some(ast::Stmt::ExprStmt(es)) = ast::Stmt::cast(stmt.clone())
            && let Some(ast::Expr::MethodCall(mc)) = es.expr()
            && mc.is_constructor_invocation()
        {
            let _ = self.ctor_invocation(&mc);
        } else if let Some(s) = ast::Stmt::cast(stmt.clone()) {
            self.stmt_into_unanalyzed(&s, &mut out);
        } else if stmt.kind() == VARIABLE_DECLARATOR {
            self.field_as_local(stmt);
        } else if let Some(e) = ast::Expr::cast(stmt.clone()) {
            let _ = self.expr(&e);
        } else if stmt.kind() == RESOURCE {
            self.resource_as_local(stmt);
        }
    }

    fn has_errors(&self) -> bool {
        self.diags
            .iter()
            .any(|d| d.severity == Severity::Error && !lower_phase_error(d))
    }

    fn run_job(&self, stmt: &SyntaxNode, job: Job) -> Option<Diagnostic> {
        match job {
            Job::Diamond(node) => {
                let ct = ast::NewExpr::cast(node.clone())?.ty()?;
                let explicit = self
                    .scope
                    .resolve_type(&ast::Type::ClassType(ct.clone()), &mut Vec::new());
                if matches!(explicit, Type::Error) {
                    return None;
                }
                let mut fork = self.rerun(
                    stmt,
                    Some(without_type_args(&node)?),
                    Some(node.text_range().start()),
                )?;
                if fork.has_errors() {
                    return None;
                }
                let inferred = fork.find_probe.take()?;
                let (Type::Class(i), Type::Class(e)) = (&inferred, &explicit) else {
                    return None;
                };
                if i.args.len() != e.args.len()
                    || i.args.iter().zip(&e.args).any(|(a, b)| !self.same(a, b))
                {
                    return None;
                }
                let at = ct.type_arguments()?.syntax().text_range().start();
                Some(self.found(messages::DIAMOND_REDUNDANT_ARGS, at, &node))
            }
            Job::Method(node) => {
                let fork = self.rerun(stmt, Some(without_call_type_args(&node)?), None)?;
                if fork.has_errors() {
                    return None;
                }
                let at = crate::attr::pref(&node);
                Some(self.found(messages::METHOD_REDUNDANT_TYPEARGS, at, &node))
            }
            Job::Lambda(node) => {
                let fork = self.rerun(stmt, Some(as_lambda(&node)?), None)?;
                if fork.has_errors() {
                    return None;
                }
                let body = ast::NewExpr::cast(node.clone())?.body()?;
                let at = start(body.syntax());
                Some(self.found(messages::POTENTIAL_LAMBDA_FOUND, at, &node))
            }
            Job::Local(declarator) => {
                let name = ast::VariableDeclarator::cast(declarator.clone())?.name()?;
                let at = name.text_range().start();
                let declared = self.declared_type(stmt, &declarator)?;
                self.redundant_local(stmt, None, declared, at, &declarator)
            }
            Job::ForEach(node) => {
                let var = ast::ForeachStmt::cast(node.clone())?.variable()?;
                let declarator = var.declarators().next()?;
                let at = declarator.name()?.text_range().start();
                let declared = self.declared_type(var.syntax(), declarator.syntax())?;
                let root = without_foreach_body(&node);
                self.redundant_local(stmt, root, declared, at, var.syntax())
            }
        }
    }

    fn ecj_redundant_type_arguments(&mut self, snapshot: &Attr<'a, 'c>, stmt: &SyntaxNode) {
        let mut created = Vec::new();
        explicit_creations(stmt, stmt, &mut created);
        if created.is_empty() {
            return;
        }
        let saved = self.save_cx();
        let active = Active::enter();
        let mut found = Vec::new();
        for node in created {
            let redundant = match ecj_target(&node, stmt) {
                EcjTarget::Unchecked => false,
                EcjTarget::Statement => snapshot.ecj_infers_same(stmt, &node),
                EcjTarget::None => snapshot.ecj_infers_same(&node, &node),
            };
            if redundant && self.ecj_allows_diamond(&node) {
                found.push(node);
            }
        }
        drop(active);
        self.restore_cx(saved);
        for node in found {
            self.ecj_redundant_arguments(&node);
        }
    }

    fn ecj_infers_same(&self, stmt: &SyntaxNode, node: &SyntaxNode) -> bool {
        self.run_job(stmt, Job::Diamond(node.clone())).is_some()
    }

    pub(crate) fn ecj_redundant_arguments(&mut self, node: &SyntaxNode) {
        let Some(ct) = ast::NewExpr::cast(node.clone()).and_then(|n| n.ty()) else {
            return;
        };
        let (Some(name), Some(arguments)) = (ct.name(), ct.type_arguments()) else {
            return;
        };
        let ty = self
            .scope
            .resolve_type(&ast::Type::ClassType(ct), &mut Vec::new());
        let Type::Class(created) = &ty else {
            return;
        };
        let shown: Vec<String> = match mentions_wildcard(&ty) {
            true => arguments.args().map(|a| type_text(a.syntax())).collect(),
            false => created
                .args
                .iter()
                .map(|a| self.ecj_short_type(a))
                .collect(),
        };
        self.diags.push(
            Diagnostic::warning(crate::ecj_messages::REDUNDANT_TYPE_ARGUMENTS)
                .arg(shown.join(", "))
                .at(merapi_span::Span::new(self.cx.file, name.text_range())),
        );
    }

    pub(crate) fn ecj_redundant_argument_types(
        &mut self,
        cand: &crate::resolve::Cand,
        phase: u8,
        nodes: &ast::ArgList,
    ) {
        let info = cand.method.and_then(|m| Some((m, self.model().method(m)?)));
        let Some((method, info)) = info else {
            return;
        };
        let mut inferred: Vec<merapi_model::TypeVarId> = info.type_params.to_vec();
        let creation = nodes.syntax().parent().and_then(ast::NewExpr::cast);
        if creation.is_some_and(|n| crate::infer::new_is_diamond(&n)) {
            inferred.extend(self.types().type_params(method.class));
        }
        let last = info.params.len().wrapping_sub(1);
        for (i, node) in nodes.args().enumerate() {
            let ast::Expr::NewExpr(created) = crate::lambda::strip_parens(&node) else {
                continue;
            };
            let explicit = created
                .ty()
                .and_then(|t| t.type_arguments())
                .is_some_and(|a| !a.is_diamond());
            let formal = info.params.get(match phase {
                3 => i.min(last),
                _ => i,
            });
            if explicit
                && created.body().is_none()
                && formal.is_some_and(|p| !crate::patterns::mentions_params(p, &inferred))
            {
                self.ecj_redundant_arguments(created.syntax());
            }
        }
    }

    fn ecj_allows_diamond(&self, node: &SyntaxNode) -> bool {
        let Some(body) = ast::NewExpr::cast(node.clone()).and_then(|n| n.body()) else {
            return true;
        };
        if !body.syntax().children().any(|n| n.kind() == METHOD_DECL) {
            return true;
        }
        let sources = self.cx.sources;
        let class = sources.classes().iter().find(|c| {
            c.file == self.cx.scope.file_index && c.node.range == body.syntax().text_range()
        });
        let (Some(class), Some(mt)) = (class.map(|c| c.id), self.types().mt) else {
            return false;
        };
        let Ok(info) = self.model().complete(class) else {
            return false;
        };
        let supers = mt.closure(&mt.declared_type(class));
        info.methods.iter().enumerate().all(|(i, m)| {
            let id = |class, i: usize| merapi_model::MethodId {
                class,
                index: i as u32,
            };
            m.is_constructor()
                || m.flags.contains(merapi_model::Flags::PRIVATE)
                || m.flags.contains(merapi_model::Flags::SYNTHETIC)
                || supers.iter().filter_map(Type::class_id).any(|sup| {
                    sup != class
                        && self.model().complete(sup).is_ok_and(|info| {
                            info.methods.iter().enumerate().any(|(j, other)| {
                                other.name == m.name
                                    && other.params.len() == m.params.len()
                                    && mt.overrides(id(class, i), id(sup, j), class, false)
                            })
                        })
                })
        })
    }

    fn redundant_local(
        &self,
        stmt: &SyntaxNode,
        root: Option<GreenNode>,
        declared: Type,
        at: TextSize,
        node: &SyntaxNode,
    ) -> Option<Diagnostic> {
        let as_var = self.cx.sources.options.javac <= 26;
        let fork = self.rerun(stmt, root, as_var.then_some(at))?;
        if fork.has_errors() || as_var && !self.same(&declared, fork.find_probe.as_ref()?) {
            return None;
        }
        Some(self.found(messages::LOCAL_REDUNDANT_TYPE, at, node))
    }

    fn same(&self, a: &Type, b: &Type) -> bool {
        self.types().is_same_type(a, b)
    }

    fn declared_type(&self, stmt: &SyntaxNode, declarator: &SyntaxNode) -> Option<Type> {
        let ty = stmt.children().find_map(ast::Type::cast)?;
        let mut t = self.scope.resolve_type(&ty, &mut Vec::new());
        let dims = ast::VariableDeclarator::cast(declarator.clone())?.dims();
        for _ in 0..dims {
            t = Type::array(t);
        }
        Some(t)
    }

    fn found(&self, key: MessageKey, at: TextSize, node: &SyntaxNode) -> Diagnostic {
        Diagnostic::warning(key).at(self.span_at(at, node))
    }

    pub(crate) fn find_anon_ctor(&self, body: &SyntaxNode) {
        let options = &self.cx.sources.options;
        if options.find & METHOD == 0 || options.javac < 22 || self.speculative || active() {
            return;
        }
        let at = start(body);
        let diag = self.found(messages::METHOD_REDUNDANT_TYPEARGS, at, body);
        FOUND.with(|f| {
            let mut f = f.borrow_mut();
            let seq = f.len();
            f.push(Found {
                end: at,
                start: at,
                seq,
                diag,
            });
        });
    }

    pub(crate) fn find_new_probe(&mut self, node: &SyntaxNode, ty: &Type) {
        if self.find_local == Some(node.text_range().start()) {
            self.find_probe = Some(ty.clone());
        }
    }

    pub(crate) fn find_local_marked(&self, name_pos: TextSize) -> bool {
        self.find_local == Some(name_pos)
    }

    fn field_as_local(&mut self, declarator: &SyntaxNode) {
        let Some(ty) = declarator
            .parent()
            .and_then(|f| f.children().find_map(ast::Type::cast))
        else {
            return;
        };
        let Some(d) = ast::VariableDeclarator::cast(declarator.clone()) else {
            return;
        };
        let mut t = self.resolve_type_node(&ty);
        for _ in 0..d.dims() {
            t = Type::array(t);
        }
        if let Some(init) = d.initializer() {
            let _ = self.initializer(&init, &t);
        }
    }

    fn resource_as_local(&mut self, resource: &SyntaxNode) {
        let Some(r) = ast::Resource::cast(resource.clone()) else {
            return;
        };
        let Some(d) = r.declarator() else {
            return;
        };
        let Some(init) = d.initializer() else {
            return;
        };
        let marked = d
            .name()
            .is_some_and(|t| self.find_local_marked(t.text_range().start()));
        match r.ty() {
            Some(t) if marked || matches!(&t, ast::Type::ClassType(c) if self.is_var_type(c)) => {
                let v = self.value(&init);
                self.find_probe = Some(v.ty);
            }
            Some(t) => {
                let mut ty = self.resolve_type_node(&t);
                for _ in 0..d.dims() {
                    ty = Type::array(ty);
                }
                let _ = self.initializer(&init, &ty);
            }
            None => {}
        }
    }
}
