use merapi_diag::Diagnostic;
use merapi_model::{ClassId, Flags, PrimitiveType, Type};
use merapi_span::{FileId, Span, TextRange, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};
use rustc_hash::FxHashMap;

use crate::ecj_messages as em;
use crate::enter::Sources;
use crate::ir::{
    ClassUnit, Expr, ExprKind, Initializer, LocalVar, Operand, Stmt, StmtKind, SwitchStmt,
};
use crate::types::Types;
use crate::unused::{Short, Tainted, Used, declares_lambda_parameter, trimmed_range};

#[derive(Clone, Copy, Default)]
pub struct Options {
    pub parameter_assignment: bool,
    pub boxing: bool,
    pub redundant_superinterface: bool,
}

impl Options {
    pub fn any(&self) -> bool {
        self.needs_uses() || self.boxing || self.redundant_superinterface
    }

    pub fn needs_uses(&self) -> bool {
        self.parameter_assignment
    }
}

pub struct Uses {
    files: FxHashMap<FileId, Vec<(TextSize, Used)>>,
}

impl Uses {
    pub fn new(sources: &Sources) -> Uses {
        let mut files: FxHashMap<FileId, Vec<(TextSize, Used)>> = FxHashMap::default();
        for u in sources.uses.lock().iter() {
            if matches!(u.what, Used::Local(..)) {
                files.entry(u.file).or_default().push((u.pos, u.what));
            }
        }
        for sites in files.values_mut() {
            sites.sort_unstable_by_key(|(pos, _)| *pos);
        }
        Uses { files }
    }
}

struct Analysis<'a> {
    sources: &'a Sources,
    types: &'a Types<'a>,
    tainted: &'a Tainted,
    file: FileId,
    root: SyntaxNode,
    out: Vec<Diagnostic>,
}

pub fn analyse(
    sources: &Sources,
    types: &Types<'_>,
    units: &[ClassUnit],
    uses: &Uses,
    tainted: &Tainted,
    options: Options,
) -> Vec<Diagnostic> {
    let Some(first) = units.first() else {
        return Vec::new();
    };
    let Some(file_index) = sources.files.iter().position(|f| f.file == first.file) else {
        return Vec::new();
    };
    if tainted.unit_syntax(first.file) {
        return Vec::new();
    }
    let mut a = Analysis {
        sources,
        types,
        tainted,
        file: first.file,
        root: SyntaxNode::new_root(sources.files[file_index].green.clone()),
        out: Vec::new(),
    };
    if options.boxing {
        for unit in units {
            a.boxing(unit);
        }
    }
    if options.needs_uses() {
        a.uses(units, uses, options);
    }
    if options.redundant_superinterface {
        for unit in units {
            a.redundant_superinterfaces(unit.class);
        }
    }
    a.out
}

fn outer_parens(node: &SyntaxNode) -> SyntaxNode {
    let mut node = node.clone();
    while let Some(parent) = node.parent().filter(|p| p.kind() == PAREN_EXPR) {
        if parent.parent().is_some_and(|p| {
            matches!(
                p.kind(),
                IF_STMT | WHILE_STMT | DO_STMT | SWITCH_STMT | SWITCH_EXPR | SYNCHRONIZED_STMT
            )
        }) {
            break;
        }
        node = parent;
    }
    node
}

fn type_name_range(ty: &SyntaxNode) -> TextRange {
    let range = trimmed_range(ty);
    let arguments = ty.children().filter(|n| n.kind() == TYPE_ARGUMENTS).last();
    let end = arguments
        .filter(|a| a.text_range().end() >= range.end())
        .and_then(|a| a.first_token())
        .and_then(|t| {
            std::iter::successors(t.prev_token(), |t| t.prev_token())
                .find(|t| !t.kind().is_trivia())
        });
    end.map_or(range, |t| {
        TextRange::new(range.start(), t.text_range().end())
    })
}

fn is_assigned(name: &SyntaxNode) -> bool {
    let node = outer_parens(name);
    let Some(parent) = node.parent() else {
        return false;
    };
    match parent.kind() {
        ASSIGN_EXPR => parent.children().next().as_ref() == Some(&node),
        POSTFIX_EXPR => true,
        PREFIX_EXPR => parent
            .first_token()
            .is_some_and(|t| matches!(t.kind(), PLUS2 | MINUS2)),
        _ => false,
    }
}

impl Analysis<'_> {
    fn report(&mut self, d: Diagnostic, range: TextRange) {
        self.out.push(d.at(Span::new(self.file, range)));
    }

    fn uses(&mut self, units: &[ClassUnit], uses: &Uses, options: Options) {
        let ranges: Vec<TextRange> = units
            .iter()
            .filter_map(|unit| self.sources.class_index(unit.class))
            .filter_map(|index| self.sources.class_node(index))
            .map(|node| node.text_range())
            .collect();
        let Some(sites) = uses.files.get(&self.file) else {
            return;
        };
        for &(pos, what) in sites {
            if !ranges.iter().any(|r| r.contains(pos)) {
                continue;
            }
            let Some(token) = self.root.token_at_offset(pos).right_biased() else {
                continue;
            };
            let Some(name) = token.parent().filter(|n| n.kind() == NAME_EXPR) else {
                continue;
            };
            if let Used::Local(file, declared) = what
                && options.parameter_assignment
                && file == self.file
                && is_assigned(&name)
            {
                self.parameter_assignment(&name, declared, token.text());
            }
        }
    }

    fn parameter_assignment(&mut self, name: &SyntaxNode, declared: TextSize, shown: &str) {
        let Some(parameter) = self
            .root
            .token_at_offset(declared)
            .right_biased()
            .and_then(|t| t.parent())
        else {
            return;
        };
        let is_parameter = match parameter.kind() {
            PARAMETER => !ast::Parameter::cast(parameter.clone())
                .and_then(|p| p.modifiers())
                .is_some_and(|m| m.has(FINAL_KW)),
            _ => declares_lambda_parameter(&parameter),
        };
        let pos = name.text_range().start();
        if !is_parameter
            || self.tainted.dead(self.file, pos)
            || self.tainted.covers(self.file, name)
            || self.tainted.covers_flow_at(self.sources, self.file, pos)
        {
            return;
        }
        let range = trimmed_range(&outer_parens(name));
        let d = Diagnostic::warning(em::PARAMETER_ASSIGNMENT).arg(shown);
        self.report(d, range);
    }

    fn boxing(&mut self, unit: &ClassUnit) {
        for m in &unit.methods {
            if let Some(body) = &m.body {
                for s in &body.stmts {
                    self.boxing_stmt(s, &m.locals);
                }
            }
        }
        for init in &unit.initializers {
            match init {
                Initializer::Field { value, locals, .. } => self.boxing_expr(value, None, locals),
                Initializer::Block { body, locals, .. } => {
                    for s in &body.stmts {
                        self.boxing_stmt(s, locals);
                    }
                }
            }
        }
    }

    fn boxing_stmt(&mut self, s: &Stmt, locals: &[LocalVar]) {
        if let StmtKind::Local { local, init } = &s.kind
            && let Some(init) = init
            && locals
                .get(local.index())
                .is_some_and(|l| self.is_iteration_variable(l.pos))
        {
            let mut value = init;
            while let ExprKind::Box { expr, .. }
            | ExprKind::Unbox { expr, .. }
            | ExprKind::Convert { expr, .. } = &value.kind
            {
                value = expr;
            }
            self.boxing_expr(value, None, locals);
            return;
        }
        if let StmtKind::Switch(sw) = &s.kind {
            self.boxing_switch(sw, locals);
            return;
        }
        let mut exprs: Vec<&Expr> = Vec::new();
        let mut stmts: Vec<&Stmt> = Vec::new();
        s.for_each_part(&mut |e| exprs.push(e), &mut |st| stmts.push(st));
        for e in exprs {
            self.boxing_expr(e, None, locals);
        }
        for st in stmts {
            self.boxing_stmt(st, locals);
        }
    }

    fn boxing_switch(&mut self, sw: &SwitchStmt, locals: &[LocalVar]) {
        self.boxing_expr(&sw.selector, None, locals);
        for c in &sw.cases {
            if let Some(g) = &c.guard {
                self.boxing_expr(g, None, locals);
            }
            for s in &c.stmts {
                self.boxing_stmt(s, locals);
            }
        }
    }

    fn is_iteration_variable(&self, pos: TextSize) -> bool {
        let token = self.root.token_at_offset(pos).right_biased();
        let decl = token.and_then(|t| t.parent()).and_then(|n| {
            n.ancestors()
                .find(|n| !matches!(n.kind(), LOCAL_VAR_DECL | VARIABLE_DECLARATOR))
        });
        decl.is_some_and(|p| p.kind() == FOREACH_STMT)
    }

    fn boxing_expr(&mut self, e: &Expr, target: Option<PrimitiveType>, locals: &[LocalVar]) {
        match &e.kind {
            ExprKind::Convert { expr, to, .. } => {
                self.boxing_expr(expr, target.or(Some(*to)), locals);
                return;
            }
            ExprKind::Unbox { expr, prim } => {
                let shown = Type::Primitive(target.unwrap_or(*prim));
                let from = match &expr.kind {
                    ExprKind::CheckCast(cast) if cast.pos == expr.pos => &cast.ty,
                    _ => &expr.ty,
                };
                self.boxing_expr(expr, None, locals);
                self.boxing_conversion(em::UNBOXING_CONVERSION, expr, from, &shown);
                return;
            }
            ExprKind::Box { expr, prim } => {
                let mut value: &Expr = expr;
                while let ExprKind::Convert { expr: inner, .. } = &value.kind
                    && inner.pos == value.pos
                {
                    value = inner;
                }
                let from = match self.literal_type(value) {
                    Some(p) => Type::Primitive(p),
                    None => value.ty.clone(),
                };
                self.boxing_expr(value, None, locals);
                self.boxing_conversion(
                    em::BOXING_CONVERSION,
                    value,
                    &from,
                    &self.types.syms.boxed(*prim),
                );
                return;
            }
            ExprKind::CompoundAssign {
                target: assigned,
                operand: Operand::Prim(prim),
                ..
            } => self.boxed_update(e, assigned, *prim),
            ExprKind::IncDec {
                target: assigned,
                operand,
                ..
            } => self.boxed_update(e, assigned, *operand),
            ExprKind::Lambda(l) => {
                if !l.from_method_ref {
                    for s in &l.body.stmts {
                        self.boxing_stmt(s, locals);
                    }
                }
                return;
            }
            ExprKind::Let { stmts, expr } => {
                for s in stmts {
                    self.boxing_stmt(s, locals);
                }
                self.boxing_expr(expr, None, locals);
                return;
            }
            ExprKind::Switch(sw) => {
                self.boxing_switch(sw, locals);
                return;
            }
            _ => {}
        }
        let mut children: Vec<&Expr> = Vec::new();
        e.for_each_child(&mut |c| children.push(c));
        for c in children {
            self.boxing_expr(c, None, locals);
        }
    }

    fn boxed_update(&mut self, e: &Expr, target: &Expr, operand: PrimitiveType) {
        let Some(prim) = self.types.syms.unboxed(&target.ty) else {
            return;
        };
        self.boxing_conversion(
            em::UNBOXING_CONVERSION,
            target,
            &target.ty,
            &Type::Primitive(operand),
        );
        self.boxing_conversion(em::BOXING_CONVERSION, e, &Type::Primitive(prim), &target.ty);
    }

    fn boxing_conversion(
        &mut self,
        key: merapi_diag::MessageKey,
        e: &Expr,
        from: &Type,
        to: &Type,
    ) {
        let Some(node) = self.expression(e) else {
            return;
        };
        let short = Short(self.types.model);
        let d = Diagnostic::warning(key)
            .arg(short.short_type(from))
            .arg(short.short_type(to));
        self.report(d, trimmed_range(&node));
    }

    fn literal_type(&self, e: &Expr) -> Option<PrimitiveType> {
        if !matches!(e.kind, ExprKind::Const) {
            return None;
        }
        let node = self.expression(e)?;
        let small = matches!(
            e.ty,
            Type::Primitive(PrimitiveType::Byte | PrimitiveType::Short | PrimitiveType::Char)
        );
        let integer = node.kind() != CAST_EXPR
            && node
                .descendants_with_tokens()
                .filter_map(|t| t.into_token())
                .any(|t| t.kind() == INT_LITERAL);
        (small && integer).then_some(PrimitiveType::Int)
    }

    fn expression(&self, e: &Expr) -> Option<SyntaxNode> {
        let token = self.root.token_at_offset(e.pos).right_biased()?;
        let start = e.start();
        let mut nodes = token
            .parent_ancestors()
            .take_while(|n| !ast::Stmt::can_cast(n.kind()))
            .filter(|n| ast::Expr::can_cast(n.kind()) && n.kind() != PAREN_EXPR);
        let first = nodes.next()?;
        let begins = |n: &SyntaxNode| trimmed_range(&outer_parens(n)).start() <= start;
        let node = match begins(&first) {
            true => first,
            false => nodes.find(begins).unwrap_or(first),
        };
        let mut node = outer_parens(&node);
        while matches!(e.kind, ExprKind::Const)
            && let Some(cast) = node.parent().filter(|p| p.kind() == CAST_EXPR)
        {
            node = outer_parens(&cast);
        }
        Some(node)
    }

    fn redundant_superinterfaces(&mut self, class: ClassId) {
        let model = self.types.model;
        let Ok(info) = model.complete(class) else {
            return;
        };
        if info.interfaces.is_empty() {
            return;
        }
        let Some(mt) = self.types.mt else {
            return;
        };
        let Some(node) = self
            .sources
            .class_index(class)
            .and_then(|i| self.sources.class_node(i))
        else {
            return;
        };
        let interface = info.flags.contains(Flags::INTERFACE);
        let Some(clause) = ast::TypeDecl::cast(node).and_then(|d| match d {
            ast::TypeDecl::InterfaceDecl(d) if interface => {
                d.extends_clause().map(|c| c.types().collect::<Vec<_>>())
            }
            d => super_interfaces(&d),
        }) else {
            return;
        };
        let interfaces = &info.interfaces;
        if clause.len() != interfaces.len() {
            return;
        }
        let mut found: Vec<Type> = Vec::new();
        let mut reports: Vec<(usize, Type)> = Vec::new();
        for (i, checked) in interfaces.iter().enumerate() {
            for (j, implemented) in interfaces.iter().enumerate() {
                let Some(id) = implemented.class_id() else {
                    continue;
                };
                if i != j
                    && checked.class_id() != Some(id)
                    && checked.class_id().is_some_and(|c| mt.is_subclass(c, id))
                    && !found.contains(implemented)
                {
                    found.push(implemented.clone());
                    reports.push((j, checked.clone()));
                }
            }
        }
        let mut seen: Vec<Type> = Vec::new();
        let mut inherited = |from: &Type, seen: &mut Vec<Type>| {
            for sup in mt.interfaces(from) {
                if seen.contains(&sup) {
                    continue;
                }
                match interfaces.iter().position(|i| *i == sup) {
                    Some(at) => {
                        if !found.contains(&sup) {
                            found.push(sup);
                            reports.push((at, from.clone()));
                        }
                    }
                    None => seen.push(sup),
                }
            }
        };
        let mut superclass = info.superclass.clone().filter(|_| !interface);
        while let Some(c) = superclass {
            inherited(&c, &mut seen);
            superclass = mt.supertype(&c);
        }
        let mut next = 0;
        while let Some(from) = seen.get(next).cloned() {
            next += 1;
            inherited(&from, &mut seen);
        }
        let short = Short(model);
        for (at, by) in reports {
            let d = Diagnostic::warning(em::REDUNDANT_SUPERINTERFACE)
                .arg(short.short_type(&interfaces[at]))
                .arg(short.short_class(class))
                .arg(short.short_type(&by));
            self.report(d, type_name_range(clause[at].syntax()));
        }
    }
}

fn super_interfaces(decl: &ast::TypeDecl) -> Option<Vec<ast::Type>> {
    let clause = match decl {
        ast::TypeDecl::ClassDecl(d) => d.implements_clause(),
        ast::TypeDecl::EnumDecl(d) => d.implements_clause(),
        ast::TypeDecl::RecordDecl(d) => d.implements_clause(),
        _ => None,
    };
    clause.map(|c| c.types().collect())
}
