use merapi_diag::{Diagnostic, Severity};
use merapi_span::{FileId, Span, TextRange, TextSize};
use merapi_syntax::ast::{self, AstNode};
use merapi_syntax::{SyntaxKind, SyntaxNode};
use rustc_hash::FxHashMap;

use crate::attr::{Attr, ClassCx, start};
use crate::enter::CheckOptions;

pub type DanglingLints = FxHashMap<(FileId, TextSize), Vec<Diagnostic>>;

impl CheckOptions {
    pub(crate) fn defers_lints(&self) -> bool {
        self.javac <= 25 && !self.ecj.active
    }
}

pub fn is_deferred(d: &Diagnostic, javac: u32) -> bool {
    if d.severity != Severity::Warning {
        return false;
    }
    match d.lint {
        None => d.key == crate::lint_messages::SUN_PROPRIETARY,
        Some("deprecation") => d.key != crate::lint_messages::DEPRECATED_ANNOTATION_HAS_NO_EFFECT,
        Some("preview") => javac <= 24 && !crate::lint::flags(d).root,
        Some(
            "removal"
            | "restricted"
            | "divzero"
            | "cast"
            | "lossy-conversions"
            | "strictfp"
            | "dangling-doc-comments"
            | "missing-explicit-ctor"
            | "module"
            | "opens"
            | "requires-automatic"
            | "requires-transitive-automatic",
        ) => true,
        _ => false,
    }
}

pub(crate) fn split_deferred(
    diags: &mut Vec<Diagnostic>,
    mark: usize,
    javac: u32,
) -> Vec<Diagnostic> {
    if !diags[mark..].iter().any(|d| is_deferred(d, javac)) {
        return Vec::new();
    }
    let (deferred, now): (Vec<_>, Vec<_>) =
        diags.drain(mark..).partition(|d| is_deferred(d, javac));
    diags.extend(now);
    deferred
}

fn needs_lazy_const_value(e: &ast::Expr) -> bool {
    use SyntaxKind::*;
    let lazy = |e: Option<ast::Expr>| e.is_none_or(|e| needs_lazy_const_value(&e));
    match e {
        ast::Expr::Literal(_)
        | ast::Expr::NameExpr(_)
        | ast::Expr::ThisExpr(_)
        | ast::Expr::SuperExpr(_) => true,
        ast::Expr::ClassLiteral(c) => !c
            .syntax()
            .descendants()
            .any(|n| matches!(n.kind(), PRIMITIVE_TYPE | VOID_TYPE | ARRAY_TYPE)),
        ast::Expr::FieldAccess(f) => lazy(f.receiver()),
        ast::Expr::CastExpr(c) => lazy(c.expr()),
        ast::Expr::ParenExpr(p) => lazy(p.expr()),
        ast::Expr::PrefixExpr(p) => !matches!(p.op(), Some(PLUS2 | MINUS2)) && lazy(p.operand()),
        ast::Expr::BinaryExpr(b) => lazy(b.lhs()) && lazy(b.rhs()),
        ast::Expr::ConditionalExpr(c) => {
            lazy(c.condition()) && lazy(c.then_expr()) && lazy(c.else_expr())
        }
        _ => false,
    }
}

#[derive(Default)]
pub(crate) struct MemberLints {
    pub own: Vec<Diagnostic>,
    pub rest: Vec<(TextRange, Vec<Diagnostic>)>,
}

#[derive(Default)]
pub(crate) struct RecordLints {
    pub components: MemberLints,
    pub implicit_constructor: bool,
}

impl RecordLints {
    pub(crate) fn drain(&mut self) -> Vec<Diagnostic> {
        let mut lints = self.components.drain();
        if self.implicit_constructor {
            lints.extend_from_within(..);
        }
        lints
    }
}

impl MemberLints {
    pub(crate) fn drain(&mut self) -> Vec<Diagnostic> {
        self.rest.drain(..).flat_map(|(_, queue)| queue).collect()
    }

    pub(crate) fn push(&mut self, range: TextRange, lints: Vec<Diagnostic>) {
        match self.rest.iter_mut().find(|(r, _)| *r == range) {
            Some((_, queue)) => queue.extend(lints),
            None => self.rest.push((range, lints)),
        }
    }

    pub(crate) fn add(&mut self, member: &ast::Member, at: TextSize, d: Diagnostic) {
        let params = match member {
            ast::Member::FieldDecl(f) => {
                let ranges: Vec<_> = f.declarators().map(|v| v.syntax().text_range()).collect();
                let range = ranges.iter().find(|r| r.contains(at)).or(ranges.first());
                if let Some(&range) = range
                    && !self.rest.iter().any(|(r, q)| *r == range && q.contains(&d))
                {
                    self.push(range, vec![d]);
                }
                return;
            }
            ast::Member::MethodDecl(m) => m.parameters(),
            ast::Member::ConstructorDecl(c) => c.parameters(),
            _ => None,
        };
        let range = params
            .iter()
            .flat_map(|l| l.params())
            .map(|p| p.syntax().text_range())
            .find(|r| r.contains(at));
        match range {
            Some(range) => self.push(range, vec![d]),
            None => self.own.push(d),
        }
    }

    pub(crate) fn take(&mut self, node: &SyntaxNode) -> Vec<Diagnostic> {
        if self.rest.is_empty() {
            return Vec::new();
        }
        let range = node.text_range();
        self.rest
            .iter_mut()
            .find(|(r, _)| *r == range)
            .map(|(_, queue)| std::mem::take(queue))
            .unwrap_or_default()
    }
}

pub(crate) fn parse_lints(
    cx: &ClassCx<'_>,
    node: &SyntaxNode,
    mods: Option<&ast::Modifiers>,
    pos: TextSize,
) -> Vec<Diagnostic> {
    let sources = cx.sources;
    let mut out = Vec::new();
    if sources.has_dangling() {
        out = sources.dangling_at(cx.file, start(node));
    }
    if let Some(mods) = mods {
        let at = crate::enter::node_span(cx.file, pos, node);
        out.extend(crate::enter::strictfp_warning(
            crate::enter::modifier_flags(Some(mods)),
            at,
        ));
    }
    out
}

#[derive(Default)]
pub(crate) struct VariableLints {
    queue: Vec<Diagnostic>,
    mark: usize,
    lazy: bool,
}

impl Attr<'_, '_> {
    pub(crate) fn defers_lints(&self) -> bool {
        self.cx.sources.options.defers_lints()
    }

    pub(crate) fn settle_lints(&mut self, mark: usize, declarator: Option<&SyntaxNode>) {
        if self.defers_lints() {
            let queue = split_deferred(&mut self.diags, mark, self.cx.sources.options.javac);
            self.dangling_lints(declarator);
            self.diags.extend(queue);
        }
    }

    fn dangling_lints(&mut self, declarator: Option<&SyntaxNode>) {
        if let Some(d) = declarator.filter(|_| !self.constant_only) {
            let at = d.text_range().start();
            self.diags
                .extend(self.cx.sources.dangling_at(self.cx.file, at));
        }
    }

    pub(crate) fn local_lints(
        &mut self,
        declarator: &ast::VariableDeclarator,
        types: &[Diagnostic],
        annotations: &mut Vec<Diagnostic>,
        is_final: bool,
        mods: Option<&ast::Modifiers>,
        at: Span,
    ) -> VariableLints {
        if !self.defers_lints() {
            return VariableLints::default();
        }
        let mark = self.diags.len();
        self.dangling_lints(Some(declarator.syntax()));
        let mut queue = self.diags.split_off(mark);
        queue.extend_from_slice(types);
        queue.append(annotations);
        let lints = VariableLints::new(
            &mut self.diags,
            queue,
            is_final,
            declarator.initializer().as_ref(),
        );
        if !lints.lazy {
            self.deprecated_no_effect(mods, at);
        }
        lints
    }

    pub(crate) fn finish_local_lints(
        &mut self,
        lints: VariableLints,
        mods: Option<&ast::Modifiers>,
        at: Span,
    ) {
        if lints.lazy {
            lints.finish(&mut self.diags, self.cx.sources.options.javac);
            self.deprecated_no_effect(mods, at);
        }
    }
}

impl VariableLints {
    pub(crate) fn new(
        diags: &mut Vec<Diagnostic>,
        queue: Vec<Diagnostic>,
        is_final: bool,
        init: Option<&ast::Expr>,
    ) -> VariableLints {
        let lazy = is_final && init.is_some_and(needs_lazy_const_value);
        let mut lints = VariableLints {
            queue,
            mark: diags.len(),
            lazy,
        };
        if !lazy {
            diags.append(&mut lints.queue);
        }
        lints
    }

    pub(crate) fn finish(mut self, diags: &mut Vec<Diagnostic>, javac: u32) {
        if self.lazy {
            let own = split_deferred(diags, self.mark, javac);
            diags.append(&mut self.queue);
            diags.extend(own);
        }
    }

    pub(crate) fn lazy(&self) -> bool {
        self.lazy
    }
}
