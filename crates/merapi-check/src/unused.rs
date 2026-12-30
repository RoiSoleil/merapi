use merapi_diag::{Diagnostic, MessageKey};
use merapi_model::{ClassId, FieldId, Flags, MethodId, Model, Nesting, Type, Wildcard};
use merapi_span::{FileId, Span, TextRange, TextSize};
use merapi_syntax::ast::{self, AstNode};
use merapi_syntax::{SyntaxKind, SyntaxNode};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::ecj_messages as em;
use crate::enter::{MethodSource, NestKind, Sources};
use crate::ir::{
    BinaryOp, ClassUnit, Expr, ExprKind, Initializer, LocalId, Operand, Stmt, StmtKind, VarKind,
};
use crate::lint_messages;
use crate::messages;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Used {
    Field(FieldId),
    Method(MethodId),
    Class(ClassId),
    Local(FileId, TextSize),
    Import(FileId, ImportUse),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ImportUse {
    Single(merapi_span::Symbol),
    OnDemand(merapi_span::Symbol),
    Static(ClassId, Option<merapi_span::Symbol>),
    Module(TextSize),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Use {
    pub what: Used,
    pub file: FileId,
    pub pos: TextSize,
}

pub fn class_uses(sources: &Sources, model: &Model) -> Vec<(FileId, TextSize, ClassId)> {
    fn class_of(ty: &merapi_model::Type) -> Option<ClassId> {
        match ty {
            merapi_model::Type::Array(component) => class_of(component),
            ty => ty.class_id(),
        }
    }
    let mut uses: Vec<Use> = sources.uses.lock().iter().copied().collect();
    uses.sort_by_cached_key(|u| {
        let (rank, class, member) = match u.what {
            Used::Class(class) => (0, Some(class), 0),
            Used::Field(field) => (1, Some(field.class), field.index),
            Used::Method(method) => (2, Some(method.class), method.index),
            _ => (3, None, 0),
        };
        let class = class.map_or("", |class| model.class_name(class).as_str());
        (u.file, u.pos, rank, class, member)
    });
    let mut out = Vec::new();
    for u in uses {
        let info = |class| model.complete(class).ok();
        let classes = match u.what {
            Used::Class(class) => vec![class],
            Used::Field(field) => {
                let info = info(field.class);
                let field = info.and_then(|i| i.fields.get(field.index as usize));
                field.and_then(|f| class_of(&f.ty)).into_iter().collect()
            }
            Used::Method(method) => {
                let info = info(method.class);
                let method = info.and_then(|i| i.methods.get(method.index as usize));
                let types = method
                    .into_iter()
                    .flat_map(|m| m.params.iter().chain([&m.ret]));
                types.filter_map(class_of).collect()
            }
            _ => Vec::new(),
        };
        out.extend(classes.into_iter().map(|class| (u.file, u.pos, class)));
    }
    out
}

pub struct UseIndex {
    sites: FxHashMap<Used, Vec<(FileId, TextSize)>>,
    order: FxHashMap<FileId, usize>,
}

impl Sources {
    pub fn record_static_import(
        &self,
        file_index: usize,
        class: ClassId,
        name: merapi_span::Symbol,
    ) {
        if !self.options.record_uses {
            return;
        }
        let file = self.files[file_index].file;
        let scope = self.scope_if_resolved(file_index);
        let single = scope.is_some_and(|s| {
            s.static_single
                .iter()
                .any(|&(c, n)| c == class && n == name)
        });
        let key = ImportUse::Static(class, single.then_some(name));
        self.record_use(Used::Import(file, key), file, TextSize::from(0));
    }
}

impl UseIndex {
    fn has(&self, what: Used) -> bool {
        self.sites.contains_key(&what)
    }

    pub fn new(sources: &Sources) -> UseIndex {
        let mut sites: FxHashMap<Used, Vec<(FileId, TextSize)>> = FxHashMap::default();
        for u in sources.uses.lock().iter() {
            sites.entry(u.what).or_default().push((u.file, u.pos));
        }
        let order = sources
            .files
            .iter()
            .enumerate()
            .map(|(i, f)| (f.file, i))
            .collect();
        UseIndex { sites, order }
    }

    fn sites_of_local(&self, file: FileId, at: TextSize) -> impl Iterator<Item = TextSize> {
        let sites = self.sites.get(&Used::Local(file, at));
        let sites = sites
            .into_iter()
            .flatten()
            .filter(move |&&(f, _)| f == file);
        sites.map(|&(_, pos)| pos).filter(move |&pos| pos != at)
    }

    fn used_outside(
        &self,
        what: Used,
        file: FileId,
        inside: TextRange,
        ignored: &FxHashSet<(FileId, TextSize)>,
    ) -> bool {
        let limit = self.order.get(&file).copied().unwrap_or(usize::MAX);
        self.sites.get(&what).is_some_and(|sites| {
            sites.iter().any(|&(f, pos)| {
                self.order.get(&f).is_some_and(|&i| i <= limit)
                    && !(f == file && (inside.contains(pos) || inside.start() == pos))
                    && !ignored.contains(&(f, pos))
            })
        })
    }
}

pub struct Tainted {
    ranges: FxHashSet<(FileId, TextRange)>,
    tagged_positions: FxHashMap<FileId, Vec<TextSize>>,
    files: FxHashSet<FileId>,
    flow: FxHashSet<(FileId, TextRange)>,
    dead_compounds: FxHashSet<(FileId, TextSize)>,
    dead_ranges: FxHashMap<FileId, Vec<TextRange>>,
    abandoned: Vec<(FileId, TextRange)>,
    collision: FxHashMap<FileId, Vec<TextRange>>,
    exempt: FxHashSet<(FileId, TextRange)>,
    nonexempt: FxHashSet<(FileId, TextRange)>,
    syntax: Vec<(FileId, TextRange)>,
    hard_syntax: Vec<(FileId, TextRange)>,
    unit_syntax: FxHashSet<FileId>,
    pub(crate) unparsed: FxHashSet<FileId>,
    broken_interfaces: FxHashSet<(FileId, TextRange)>,
}

fn context_node(node: &SyntaxNode) -> bool {
    use merapi_syntax::SyntaxKind::*;
    matches!(
        node.kind(),
        METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL
    ) || crate::enter::is_class_level(node)
}

fn creates_scope(node: &SyntaxNode) -> bool {
    use merapi_syntax::SyntaxKind::*;
    match node.kind() {
        FOR_STMT | FOREACH_STMT | SWITCH_STMT | SWITCH_EXPR | TRY_STMT | CATCH_CLAUSE
        | SYNCHRONIZED_STMT | LAMBDA_EXPR => true,
        BLOCK => {
            !node.parent().is_some_and(|p| context_node(&p))
                && node
                    .children()
                    .any(|c| c.kind() == LOCAL_VAR_DECL || crate::enter::class_decl_kind(c.kind()))
        }
        _ => false,
    }
}

fn lambda_syntax_range(lambda: &SyntaxNode, pos: TextSize) -> TextRange {
    use merapi_syntax::SyntaxKind::*;
    if let Some(block) = lambda.children().find(|c| c.kind() == BLOCK) {
        if let Some(stmt) = block.children().find(|c| c.text_range().contains(pos)) {
            return stmt.text_range();
        }
        return block.text_range();
    }
    lambda.text_range()
}

fn enclosing_type_is_local(node: &SyntaxNode) -> bool {
    use merapi_syntax::SyntaxKind::*;
    let Some(decl) = node.ancestors().skip(1).find(|n| {
        matches!(
            n.kind(),
            CLASS_DECL | INTERFACE_DECL | ENUM_DECL | RECORD_DECL | ANNOTATION_TYPE_DECL
        )
    }) else {
        return false;
    };
    match decl.parent() {
        Some(p) => !matches!(p.kind(), CLASS_BODY | ENUM_BODY | COMPILATION_UNIT),
        None => false,
    }
}

fn lambda_tags(lambda: &SyntaxNode, context: &SyntaxNode) -> SyntaxNode {
    use merapi_syntax::SyntaxKind::*;
    let Some(enclosing) = lambda
        .ancestors()
        .skip(1)
        .find(|n| n == context || creates_scope(n))
    else {
        return context.clone();
    };
    if enclosing == *context {
        if crate::enter::is_class_level(context) {
            return context.clone();
        }
        return context
            .ancestors()
            .skip(1)
            .find(|n| crate::enter::class_decl_kind(n.kind()))
            .unwrap_or_else(|| context.clone());
    }
    match enclosing
        .ancestors()
        .skip(1)
        .find(|n| n == context || n.kind() == LAMBDA_EXPR)
    {
        Some(outer) if outer != *context => lambda_tags(&outer, context),
        _ => context.clone(),
    }
}

pub(crate) fn duplicate_type_context(root: &SyntaxNode, pos: TextSize) -> Option<SyntaxNode> {
    if pos >= root.text_range().end() {
        return None;
    }
    use merapi_syntax::SyntaxKind::*;
    let token = root.token_at_offset(pos).right_biased()?;
    let mut ancestors = token.parent_ancestors();
    ancestors.find(|n| crate::enter::class_decl_kind(n.kind()))?;
    let mut immediate = None;
    let mut outermost = None;
    let mut initializer = false;
    for n in ancestors {
        if matches!(
            n.kind(),
            METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL
        ) {
            initializer = false;
            outermost = Some(n.clone());
        } else if matches!(n.kind(), FIELD_DECL | INITIALIZER | ENUM_CONSTANT) {
            initializer = true;
        } else if crate::enter::is_class_level(&n) {
            if initializer {
                initializer = false;
                outermost = Some(n.clone());
            }
        } else {
            continue;
        }
        if immediate.is_none() && context_node(&n) {
            immediate = Some(n);
        }
    }
    outermost.or(immediate)
}

pub fn in_method_body(green: &rowan::GreenNode, d: &Diagnostic) -> bool {
    use merapi_syntax::SyntaxKind::*;
    let Some(pos) = d.primary.as_ref().map(|l| l.span.range.start()) else {
        return false;
    };
    let root = SyntaxNode::new_root(green.clone());
    let token = root.token_at_offset(pos).right_biased();
    let member = token
        .into_iter()
        .flat_map(|t| t.parent_ancestors())
        .filter(|n| {
            matches!(
                n.kind(),
                METHOD_DECL
                    | CONSTRUCTOR_DECL
                    | COMPACT_CONSTRUCTOR_DECL
                    | INITIALIZER
                    | FIELD_DECL
            )
        });
    let method = member
        .last()
        .filter(|m| !matches!(m.kind(), INITIALIZER | FIELD_DECL));
    let body = method.and_then(|m| m.children().find(|c| c.kind() == BLOCK));
    body.is_some_and(|b| b.text_range().start() < pos && pos < b.text_range().end())
}

pub fn tag_position(sources: &Sources, d: &Diagnostic) -> Option<(FileId, TextSize)> {
    let label = d.primary.as_ref()?;
    let (file, pos) = (label.span.file, label.span.range.start());
    if d.key == em::DUPLICATE_METHOD
        || d.key == em::DUPLICATE_METHOD_ERASURE
        || d.key == em::ENUM_SPECIAL_METHOD
    {
        return None;
    }
    let local = d.key == messages::ILLEGAL_MODIFIER_FOR_LOCAL_CLASS;
    if d.key != messages::DUPLICATE_NESTED_TYPE && !local {
        return Some((file, pos));
    }
    let data = sources.files.iter().find(|f| f.file == file)?;
    let root = SyntaxNode::new_root(data.green.clone());
    if local {
        let token = root.token_at_offset(pos).right_biased()?;
        let mut parents = token.parent_ancestors();
        let block = parents.find(|n| n.kind() == merapi_syntax::SyntaxKind::BLOCK)?;
        return Some((file, block.text_range().start()));
    }
    Some((
        file,
        duplicate_type_context(&root, pos).map_or(pos, |n| n.text_range().start()),
    ))
}

fn error_tagged_range(root: &SyntaxNode, pos: TextSize) -> Option<TextRange> {
    if pos > root.text_range().end() {
        return None;
    }
    let token = root.token_at_offset(pos).right_biased()?;
    let context = token.parent_ancestors().find(context_node)?;
    let lambda = token
        .parent_ancestors()
        .take_while(|n| *n != context)
        .find(|n| n.kind() == merapi_syntax::SyntaxKind::LAMBDA_EXPR);
    let tagged = match lambda {
        Some(lambda) => lambda_tags(&lambda, &context),
        None => context,
    };
    Some(tagged.text_range())
}

fn lambda_at(sources: &Sources, file: FileId, pos: TextSize) -> Option<SyntaxNode> {
    let f = sources.files.iter().find(|f| f.file == file)?;
    let root = SyntaxNode::new_root(f.green.clone());
    if pos >= root.text_range().end() {
        return None;
    }
    let token = root.token_at_offset(pos).right_biased()?;
    token.parent_ancestors().find(|n| {
        n.kind() == merapi_syntax::SyntaxKind::LAMBDA_EXPR && n.text_range().start() == pos
    })
}

pub fn is_lambda_missing_return(sources: &Sources, d: &Diagnostic) -> bool {
    if d.key != messages::FUNCTIONAL_PROB
        || !d
            .args
            .first()
            .is_some_and(|a| a.contains("missing return value"))
    {
        return false;
    }
    let Some(l) = d.primary.as_ref() else {
        return false;
    };
    lambda_at(sources, l.span.file, l.span.range.start()).is_some()
}

pub fn is_lambda_should_return(sources: &Sources, d: &Diagnostic) -> bool {
    if d.key != messages::MISSING_RETURN {
        return false;
    }
    let Some(l) = d.primary.as_ref() else {
        return false;
    };
    lambda_at(sources, l.span.file, l.span.range.start()).is_some()
}

impl Tainted {
    pub fn new(
        sources: &Sources,
        model: &Model,
        errors: impl IntoIterator<Item = (FileId, TextSize, bool)>,
        tagged_errors: impl IntoIterator<Item = (FileId, TextSize)>,
        broken: &[FileId],
    ) -> Tainted {
        let mut ranges = FxHashSet::default();
        let mut tagged_positions: FxHashMap<FileId, Vec<TextSize>> = FxHashMap::default();
        let mut exempt = FxHashSet::default();
        let mut nonexempt = FxHashSet::default();
        let mut files = FxHashSet::default();
        let roots: FxHashMap<FileId, SyntaxNode> = sources
            .files
            .iter()
            .map(|f| (f.file, SyntaxNode::new_root(f.green.clone())))
            .collect();
        for file in broken {
            if let Some(root) = roots.get(file) {
                ranges.insert((*file, root.text_range()));
                nonexempt.insert((*file, root.text_range()));
            }
        }
        for (file, pos, is_exempt) in errors {
            files.insert(file);
            let Some(root) = roots.get(&file) else {
                continue;
            };
            let Some(range) = error_tagged_range(root, pos) else {
                continue;
            };
            ranges.insert((file, range));
            if is_exempt {
                exempt.insert((file, range));
            } else {
                nonexempt.insert((file, range));
            }
        }
        let mut promoted: Vec<(FileId, TextRange)> = Vec::new();
        for &(file, range) in &ranges {
            let Some(root) = roots.get(&file) else {
                continue;
            };
            if range.start() >= root.text_range().end() {
                continue;
            }
            let Some(token) = root.token_at_offset(range.start()).right_biased() else {
                continue;
            };
            let Some(node) = token.parent_ancestors().find(|n| n.text_range() == range) else {
                continue;
            };
            if !crate::enter::class_decl_kind(node.kind()) {
                continue;
            }
            for ancestor in node.ancestors().skip(1) {
                if crate::enter::class_decl_kind(ancestor.kind())
                    && ancestor
                        .parent()
                        .is_some_and(|p| p.kind() != merapi_syntax::SyntaxKind::COMPILATION_UNIT)
                {
                    promoted.push((file, ancestor.text_range()));
                }
            }
        }
        ranges.extend(promoted);
        for (file, pos) in tagged_errors {
            tagged_positions.entry(file).or_default().push(pos);
        }
        files.extend(broken.iter().copied());
        let mut collision = FxHashMap::default();
        let mut local_files = FxHashSet::default();
        for class in sources.classes() {
            if class.kind == NestKind::Local {
                local_files.insert(class.file);
            }
        }
        for idx in local_files {
            let ranges = crate::hiding::enclosing_collision_scopes(sources, model, idx);
            if !ranges.is_empty() {
                collision.insert(sources.files[idx].file, ranges);
            }
        }
        Tainted {
            ranges,
            tagged_positions,
            files,
            flow: FxHashSet::default(),
            dead_compounds: FxHashSet::default(),
            dead_ranges: FxHashMap::default(),
            abandoned: Vec::new(),
            collision,
            exempt,
            nonexempt,
            syntax: Vec::new(),
            hard_syntax: Vec::new(),
            unit_syntax: FxHashSet::default(),
            unparsed: FxHashSet::default(),
            broken_interfaces: FxHashSet::default(),
        }
    }

    pub fn add_dead_code(&mut self, dead: impl IntoIterator<Item = (FileId, TextRange)>) {
        for (file, range) in dead {
            if range.is_empty() {
                self.dead_compounds.insert((file, range.start()));
            } else {
                self.dead_ranges.entry(file).or_default().push(range);
            }
        }
    }

    pub fn add_abandoned_lambdas(
        &mut self,
        lambdas: impl IntoIterator<Item = (FileId, TextRange)>,
    ) {
        self.abandoned.extend(lambdas);
    }

    pub fn unreachable(&self, file: FileId, pos: TextSize) -> bool {
        let ranges = self.dead_ranges.get(&file);
        ranges.is_some_and(|r| r.iter().any(|r| r.contains(pos)))
    }

    pub fn dead(&self, file: FileId, pos: TextSize) -> bool {
        self.unreachable(file, pos)
            || self
                .abandoned
                .iter()
                .any(|(f, r)| *f == file && r.contains(pos))
    }

    pub fn add_flow_errors(
        &mut self,
        sources: &Sources,
        errors: impl IntoIterator<Item = (FileId, TextSize)>,
    ) {
        for (file, pos) in errors {
            let Some(f) = sources.files.iter().find(|f| f.file == file) else {
                continue;
            };
            let root = SyntaxNode::new_root(f.green.clone());
            if pos > root.text_range().end() {
                continue;
            }
            let Some(token) = root.token_at_offset(pos).right_biased() else {
                continue;
            };
            if let Some(context) = token.parent_ancestors().find(context_node) {
                self.flow.insert((file, context.text_range()));
            }
        }
    }

    pub fn add_body_syntax_errors(
        &mut self,
        sources: &Sources,
        errors: impl IntoIterator<Item = (FileId, TextRange)>,
    ) {
        use merapi_syntax::SyntaxKind::*;
        for (file, range) in errors {
            let Some(f) = sources.files.iter().find(|f| f.file == file) else {
                continue;
            };
            let root = SyntaxNode::new_root(f.green.clone());
            if range.start() > root.text_range().end() {
                continue;
            }
            let at = root.token_at_offset(range.start());
            let Some(token) = at.clone().right_biased().or_else(|| at.left_biased()) else {
                continue;
            };
            if token.kind() == EOF {
                continue;
            }
            let pos = range.start();
            let mut collected: Vec<TextRange> = Vec::new();
            let mut from_method = false;
            let mut from_lambda = false;
            let mut lambda: Option<SyntaxNode> = None;
            let mut annotation: Option<SyntaxNode> = None;
            let mut abort = false;
            for anc in token.parent_ancestors() {
                match anc.kind() {
                    ANNOTATION => {
                        if annotation.is_none() {
                            annotation = Some(anc.clone());
                        }
                    }
                    LAMBDA_EXPR => {
                        if lambda.is_none() {
                            lambda = Some(anc.clone());
                        }
                    }
                    METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL | INITIALIZER => {
                        let body = anc.children().find(|c| c.kind() == BLOCK);
                        if let Some(a) = &annotation {
                            let inside = body
                                .as_ref()
                                .is_some_and(|b| b.text_range().contains(a.text_range().start()));
                            if !inside {
                                abort = true;
                                break;
                            }
                            annotation = None;
                        }
                        if let Some(body) = body {
                            let body_range = body.text_range();
                            if body_range.start() < pos && pos < body_range.end() {
                                collected.push(body_range);
                                from_method = true;
                            }
                        }
                    }
                    FIELD_DECL => {
                        if annotation.is_some() {
                            abort = true;
                            break;
                        }
                        if collected.is_empty() {
                            if let Some(lam) = &lambda {
                                collected.push(lambda_syntax_range(lam, pos));
                                from_lambda = true;
                            } else if let Some(decl) = anc
                                .children()
                                .filter(|c| c.kind() == VARIABLE_DECLARATOR)
                                .filter(|d| d.text_range().start() <= pos)
                                .last()
                            {
                                collected.push(TextRange::new(
                                    decl.text_range().start(),
                                    anc.text_range().end(),
                                ));
                            } else {
                                abort = true;
                                break;
                            }
                        } else if !from_method {
                            if from_lambda {
                                if let Some(lam) = &lambda {
                                    let range = lam
                                        .children()
                                        .find(|c| c.kind() == BLOCK)
                                        .map(|b| b.text_range())
                                        .unwrap_or_else(|| lam.text_range());
                                    collected.push(range);
                                }
                            } else if lambda.is_none()
                                && let Some(decl) = anc
                                    .children()
                                    .filter(|c| c.kind() == VARIABLE_DECLARATOR)
                                    .filter(|d| d.text_range().start() <= pos)
                                    .last()
                            {
                                collected.push(TextRange::new(
                                    decl.text_range().start(),
                                    anc.text_range().end(),
                                ));
                            }
                        }
                    }
                    ENUM_CONSTANT => {
                        if annotation.is_some() {
                            abort = true;
                            break;
                        }
                        if collected.is_empty() {
                            if let Some(lam) = &lambda {
                                collected.push(lambda_syntax_range(lam, pos));
                                from_lambda = true;
                            } else {
                                collected.push(anc.text_range());
                            }
                        }
                        if !enclosing_type_is_local(&anc) {
                            break;
                        }
                    }
                    CLASS_BODY => {
                        if anc.parent().is_some_and(|p| p.kind() == NEW_EXPR) {
                            let range = anc.text_range();
                            if range.start() < pos && pos < range.end() {
                                collected.push(range);
                            }
                        }
                    }
                    CLASS_DECL | INTERFACE_DECL | ENUM_DECL | RECORD_DECL
                    | ANNOTATION_TYPE_DECL => match anc.parent() {
                        Some(p) if matches!(p.kind(), CLASS_BODY | ENUM_BODY) => break,
                        Some(_) => {}
                        None => break,
                    },
                    COMPILATION_UNIT => break,
                    _ => {}
                }
            }
            if !abort {
                self.syntax.extend(collected.into_iter().map(|r| (file, r)));
            }
        }
    }

    pub fn syntax_suppressed(&self, file: FileId, pos: TextSize) -> bool {
        self.syntax
            .iter()
            .any(|(f, r)| *f == file && r.start() <= pos && pos < r.end())
    }

    pub fn add_recovery_syntax(
        &mut self,
        sources: &Sources,
        errors: impl IntoIterator<Item = (FileId, TextRange, bool)>,
    ) {
        use merapi_syntax::SyntaxKind::*;
        for (file, range, insert_only) in errors {
            self.unparsed.insert(file);
            let Some(f) = sources.files.iter().find(|f| f.file == file) else {
                continue;
            };
            let root = SyntaxNode::new_root(f.green.clone());
            let pos = range.start();
            let at = root.token_at_offset(pos);
            let mut token = at.clone().right_biased().or_else(|| at.left_biased());
            if token.as_ref().is_none_or(|t| t.kind() == EOF) && pos > root.text_range().start() {
                let before = root.token_at_offset(pos - TextSize::from(1));
                token = before
                    .clone()
                    .right_biased()
                    .or_else(|| before.left_biased());
            }
            let Some(token) = token.filter(|t| t.kind() != EOF) else {
                self.unit_syntax.insert(file);
                continue;
            };
            let at = token.text_range().start();
            let mut collected: Vec<TextRange> = Vec::new();
            let mut ancestors = token.parent_ancestors();
            let class = ancestors.find(|n| {
                let opened = |b: &SyntaxNode| b.first_token().is_some_and(|t| t.text().is_empty());
                n.kind() == INTERFACE_DECL || n.kind() == CLASS_BODY && !opened(n)
            });
            if let Some(class) = class.filter(|c| c.kind() == INTERFACE_DECL) {
                self.broken_interfaces.insert((file, class.text_range()));
            }
            for anc in token.parent_ancestors() {
                if anc.kind() == BLOCK
                    && anc.parent().is_some_and(|p| {
                        matches!(
                            p.kind(),
                            METHOD_DECL
                                | CONSTRUCTOR_DECL
                                | COMPACT_CONSTRUCTOR_DECL
                                | INITIALIZER
                                | LAMBDA_EXPR
                        )
                    })
                    && anc.text_range().start() < at
                    && at < anc.text_range().end()
                {
                    collected.push(anc.text_range());
                }
            }
            if collected.is_empty() {
                self.unit_syntax.insert(file);
            } else if !insert_only {
                self.hard_syntax
                    .extend(collected.into_iter().map(|r| (file, r)));
            }
        }
    }

    pub fn body_of_broken_interface(&self, d: &Diagnostic) -> bool {
        d.key == messages::INTF_METH_CANT_HAVE_BODY
            && d.primary.as_ref().is_some_and(|l| {
                let mut interfaces = self.broken_interfaces.iter();
                interfaces.any(|(f, r)| *f == l.span.file && r.contains_range(l.span.range))
            })
    }

    pub fn hard_syntax_suppressed(&self, file: FileId, pos: TextSize) -> bool {
        self.hard_syntax
            .iter()
            .any(|(f, r)| *f == file && r.start() <= pos && pos < r.end())
    }

    pub fn unit_syntax(&self, file: FileId) -> bool {
        self.unit_syntax.contains(&file)
    }

    fn covers_flow(&self, file: FileId, node: &SyntaxNode) -> bool {
        !self.flow.is_empty()
            && node
                .ancestors()
                .any(|n| self.flow.contains(&(file, n.text_range())))
    }

    pub fn covers_at(&self, sources: &Sources, file: FileId, pos: TextSize) -> bool {
        if self.ranges.is_empty() {
            return false;
        }
        let Some(f) = sources.files.iter().find(|f| f.file == file) else {
            return false;
        };
        let root = SyntaxNode::new_root(f.green.clone());
        if pos >= root.text_range().end() {
            return false;
        }
        root.token_at_offset(pos)
            .right_biased()
            .and_then(|t| t.parent())
            .is_some_and(|n| self.covers(file, &n))
    }

    pub fn covers_flow_at(&self, sources: &Sources, file: FileId, pos: TextSize) -> bool {
        if self.flow.is_empty() {
            return false;
        }
        let Some(f) = sources.files.iter().find(|f| f.file == file) else {
            return false;
        };
        let root = SyntaxNode::new_root(f.green.clone());
        if pos >= root.text_range().end() {
            return false;
        }
        root.token_at_offset(pos)
            .right_biased()
            .and_then(|t| t.parent())
            .is_some_and(|n| self.covers_flow(file, &n))
    }

    pub fn collision_ranges(&self, file: FileId) -> &[TextRange] {
        self.collision.get(&file).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn in_collision(&self, file: FileId, range: TextRange) -> bool {
        self.collision_ranges(file)
            .iter()
            .any(|r| r.contains_range(range) || r.contains(range.start()))
    }

    pub fn flow_suppressed(&self, d: &Diagnostic) -> bool {
        if self.collision.is_empty() {
            return false;
        }
        const KEYS: &[MessageKey] = &[
            messages::UNREACHABLE,
            messages::MISSING_RETURN,
            messages::MISSING_RETURN_HINT_MISSING_DEFAULT,
            messages::INITIALIZER_MUST_COMPLETE,
            messages::RULE_COMPLETES_NORMALLY,
            messages::VAR_MIGHT_NOT_HAVE_BEEN_INITIALIZED,
            messages::FIELD_MIGHT_NOT_HAVE_BEEN_INITIALIZED,
            messages::VAR_MIGHT_NOT_HAVE_BEEN_INITIALIZED_HINT_MISSING_DEFAULT,
            messages::FIELD_MIGHT_NOT_HAVE_BEEN_INITIALIZED_HINT_MISSING_DEFAULT,
            messages::VAR_NOT_INITIALIZED_IN_DEFAULT_CTOR,
            crate::ecj_messages::UNINITIALIZED_NON_NULL_FIELD,
            crate::ecj_messages::UNINITIALIZED_NON_NULL_FIELD_HINT_MISSING_DEFAULT,
            crate::ecj_messages::UNINITIALIZED_FREE_TYPE_VARIABLE_FIELD,
            crate::ecj_messages::UNINITIALIZED_FREE_TYPE_VARIABLE_FIELD_HINT_MISSING_DEFAULT,
            messages::VAR_MIGHT_ALREADY_BE_ASSIGNED,
            messages::FIELD_MIGHT_ALREADY_BE_ASSIGNED,
            messages::VAR_MIGHT_BE_ASSIGNED_IN_LOOP,
            messages::FIELD_MIGHT_BE_ASSIGNED_IN_LOOP,
            messages::FINAL_PARAMETER_MAY_NOT_BE_ASSIGNED,
            messages::MULTICATCH_PARAMETER_MAY_NOT_BE_ASSIGNED,
            messages::UNREPORTED_EXCEPTION,
            messages::UNREPORTED_EXCEPTION_DEFAULT_CTOR,
            messages::UNREPORTED_EXCEPTION_IMPLICIT_CLOSE,
            messages::EXCEPT_NEVER_THROWN,
            messages::CANT_REF_NON_EFFECTIVELY_FINAL_VAR,
            messages::TRY_WITH_RESOURCES_EXPR_EFFECTIVELY_FINAL_VAR,
            messages::CANT_ASSIGN_FINAL,
            messages::CANT_ASSIGN_FINAL_FIELD,
            messages::ECJ_COMPACT_FINAL_FIELD_ASSIGNMENT,
            lint_messages::FINALLY_CANNOT_COMPLETE,
        ];
        KEYS.contains(&d.key)
            && d.primary
                .as_ref()
                .is_some_and(|l| self.in_collision(l.span.file, l.span.range))
    }

    pub fn exempt_at(&self, sources: &Sources, file: FileId, pos: TextSize) -> bool {
        if self.ranges.is_empty() {
            return false;
        }
        let Some(f) = sources.files.iter().find(|f| f.file == file) else {
            return false;
        };
        let root = SyntaxNode::new_root(f.green.clone());
        if pos >= root.text_range().end() {
            return false;
        }
        let Some(node) = root
            .token_at_offset(pos)
            .right_biased()
            .and_then(|t| t.parent())
        else {
            return false;
        };
        let mut covered = false;
        for n in node.ancestors() {
            let range = (file, n.text_range());
            if self.ranges.contains(&range) {
                covered = true;
                if !self.exempt.contains(&range) || self.nonexempt.contains(&range) {
                    return false;
                }
            }
        }
        covered
    }

    pub(crate) fn covers(&self, file: FileId, node: &SyntaxNode) -> bool {
        !self.ranges.is_empty()
            && node
                .ancestors()
                .any(|n| self.ranges.contains(&(file, n.text_range())))
    }

    pub(crate) fn covers_inside_direct(
        &self,
        sources: &Sources,
        file: FileId,
        node: &SyntaxNode,
    ) -> bool {
        if self.ranges.is_empty() {
            return false;
        }
        let Some(data) = sources.files.iter().find(|f| f.file == file) else {
            return false;
        };
        let root = SyntaxNode::new_root(data.green.clone());
        let decl = node.text_range();
        self.ranges.iter().any(|(f, range)| {
            if *f != file || *range == decl || !decl.contains_range(*range) {
                return false;
            }
            let Some(tok) = root.token_at_offset(range.start()).right_biased() else {
                return false;
            };
            let Some(err_node) = tok.parent_ancestors().find(|n| n.text_range() == *range) else {
                return false;
            };
            !err_node
                .ancestors()
                .skip(1)
                .take_while(|n| n.text_range() != decl)
                .any(|n| {
                    crate::enter::class_decl_kind(n.kind())
                        || matches!(
                            n.kind(),
                            merapi_syntax::SyntaxKind::METHOD_DECL
                                | merapi_syntax::SyntaxKind::CONSTRUCTOR_DECL
                                | merapi_syntax::SyntaxKind::COMPACT_CONSTRUCTOR_DECL
                        )
                })
        })
    }

    pub fn suppress_lambda_should_return(&self, sources: &Sources, d: &Diagnostic) -> bool {
        if d.key != messages::MISSING_RETURN {
            return false;
        }
        let Some(l) = d.primary.as_ref() else {
            return false;
        };
        let Some(lambda) = lambda_at(sources, l.span.file, l.span.range.start()) else {
            return false;
        };
        let lambda_range = lambda.text_range();
        if self.syntax.iter().any(|(f, r)| {
            *f == l.span.file && r.start() < lambda_range.end() && r.end() > lambda_range.start()
        }) {
            return true;
        }
        let Some(positions) = self.tagged_positions.get(&l.span.file) else {
            return false;
        };
        if positions.is_empty() {
            return false;
        }
        if positions.iter().any(|&pos| lambda_range.contains(pos)) {
            return true;
        }
        let Some(scope) = lambda.ancestors().skip(1).find(|n| {
            matches!(
                n.kind(),
                merapi_syntax::SyntaxKind::METHOD_DECL
                    | merapi_syntax::SyntaxKind::CONSTRUCTOR_DECL
                    | merapi_syntax::SyntaxKind::COMPACT_CONSTRUCTOR_DECL
                    | merapi_syntax::SyntaxKind::INITIALIZER
                    | merapi_syntax::SyntaxKind::FIELD_DECL
                    | merapi_syntax::SyntaxKind::ENUM_CONSTANT
            )
        }) else {
            return false;
        };
        let scope_range = scope.text_range();
        let Some(backing) = sources.files.iter().find(|f| f.file == l.span.file) else {
            return false;
        };
        let root = SyntaxNode::new_root(backing.green.clone());
        positions.iter().any(|&pos| {
            if !scope_range.contains(pos) {
                return false;
            }
            let Some(token) = root.token_at_offset(pos).right_biased() else {
                return false;
            };
            !token
                .parent_ancestors()
                .find(|n| {
                    n.kind() == merapi_syntax::SyntaxKind::LAMBDA_EXPR
                        && n.text_range().contains(pos)
                })
                .is_some_and(|n| n.text_range() == lambda_range)
        })
    }

    pub fn suppress_lambda_missing(&self, sources: &Sources, d: &Diagnostic) -> bool {
        if self.tagged_positions.is_empty()
            || d.key != messages::FUNCTIONAL_PROB
            || !d
                .args
                .first()
                .is_some_and(|a| a.contains("missing return value"))
        {
            return false;
        }
        let Some(l) = d.primary.as_ref() else {
            return false;
        };
        let Some(lambda) = lambda_at(sources, l.span.file, l.span.range.start()) else {
            return false;
        };
        let Some(positions) = self.tagged_positions.get(&l.span.file) else {
            return false;
        };
        let range = lambda.text_range();
        if positions.iter().any(|&pos| range.contains(pos)) {
            return true;
        }
        lambda
            .ancestors()
            .skip(1)
            .take_while(|n| {
                !matches!(
                    n.kind(),
                    merapi_syntax::SyntaxKind::METHOD_DECL
                        | merapi_syntax::SyntaxKind::CONSTRUCTOR_DECL
                        | merapi_syntax::SyntaxKind::COMPACT_CONSTRUCTOR_DECL
                        | merapi_syntax::SyntaxKind::FIELD_DECL
                        | merapi_syntax::SyntaxKind::INITIALIZER
                        | merapi_syntax::SyntaxKind::ENUM_CONSTANT
                )
            })
            .any(|n| {
                matches!(
                    n.kind(),
                    merapi_syntax::SyntaxKind::METHOD_CALL | merapi_syntax::SyntaxKind::NEW_EXPR
                ) && positions.iter().any(|&pos| n.text_range().contains(pos))
            })
    }
}

pub fn unused_imports(
    model: &Model,
    sources: &Sources,
    index: &UseIndex,
    tainted: &Tainted,
    file_index: usize,
    javadoc: bool,
) -> Vec<Diagnostic> {
    let data = &sources.files[file_index];
    let file = data.file;
    let mut out = Vec::new();
    if tainted.files.contains(&file) {
        return out;
    }
    let resolve = |texts: &[String]| -> Option<ClassId> {
        (0..texts.len()).find_map(|i| {
            let mut c = sources.find(model, file_index, &texts[..=i].join("/"))?;
            for t in &texts[i + 1..] {
                c = sources.find_member_type(model, c, t)?;
            }
            Some(c)
        })
    };
    let doc_refs_all = if javadoc {
        javadoc_references(sources.root(file_index).syntax())
    } else {
        FxHashSet::default()
    };
    let doc_refs = if javadoc && sources.options.ecj.invalid_docs.enabled {
        FxHashSet::default()
    } else {
        doc_refs_all.clone()
    };
    let clash_packages: Vec<merapi_span::Symbol> = model
        .visible_package_clash_sets(data.module)
        .into_iter()
        .map(|(package, _)| package)
        .collect();
    let mut seen: FxHashSet<(bool, bool, String)> = FxHashSet::default();
    let scope = sources.scope(model, file_index);
    for import in sources.root(file_index).imports() {
        let Some(name) = import.name() else {
            continue;
        };
        let texts: Vec<String> = name
            .segments()
            .map(|t| ast::token_name(&t).to_string())
            .collect();
        if import.is_module() {
            let start = name.syntax().text_range().start();
            let known = scope.ecj_module_imports.iter();
            let Some(i) = known.clone().position(|known| *known == Some(start)) else {
                continue;
            };
            let documented = |packages: &[(merapi_span::Symbol, bool)]| {
                packages.iter().any(|(p, _)| {
                    let mut names = doc_refs.iter().map(|r| format!("{p}/{r}"));
                    names.any(|n| sources.find(model, file_index, &n).is_some())
                })
            };
            let packages = &scope.ecj_module_packages;
            let provided = !doc_refs.is_empty()
                && documented(&packages[i])
                && !packages[..i].contains(&packages[i]);
            if !provided && !index.has(Used::Import(file, ImportUse::Module(start))) {
                out.push(
                    Diagnostic::warning(em::UNUSED_IMPORT)
                        .arg(texts.join("."))
                        .at(Span::new(file, name.syntax().text_range())),
                );
            }
            continue;
        }
        let Some(last) = texts.last() else {
            continue;
        };
        let is_static = import.is_static();
        let on_demand = import.is_on_demand();
        let duplicate = !seen.insert((is_static, on_demand, texts.join(".")));
        let clashing = match (is_static, on_demand) {
            (true, false) => resolve(&texts[..texts.len() - 1]).is_some_and(|c| {
                clash_packages.contains(&model.package_name(model.class_package(c)))
            }),
            (false, true) => match resolve(&texts) {
                Some(c) => clash_packages.contains(&model.package_name(model.class_package(c))),
                None => clash_packages.contains(&merapi_span::Symbol::intern(&texts.join("/"))),
            },
            _ => resolve(&texts).is_some_and(|c| {
                clash_packages.contains(&model.package_name(model.class_package(c)))
            }),
        };
        if clashing {
            continue;
        }
        let used = !duplicate
            && match (is_static, on_demand) {
                (true, true) => resolve(&texts).is_some_and(|c| {
                    let mut cited = doc_refs_all.iter().filter_map(|r| r.strip_prefix('#'));
                    index.has(Used::Import(file, ImportUse::Static(c, None)))
                        || cited.any(|name| cites_static_member(model, c, name))
                }),
                (true, false) => resolve(&texts[..texts.len() - 1]).is_some_and(|c| {
                    index.has(Used::Import(
                        file,
                        ImportUse::Static(c, Some(merapi_span::Symbol::intern(last))),
                    )) || doc_refs_all.contains(&format!("#{last}"))
                        && cites_static_member(model, c, last)
                }),
                (false, true) => {
                    let sym = match resolve(&texts) {
                        Some(c) => model.class_name(c),
                        None => merapi_span::Symbol::intern(&texts.join("/")),
                    };
                    index.has(Used::Import(file, ImportUse::OnDemand(sym)))
                        || doc_refs.iter().any(|r| match resolve(&texts) {
                            Some(c) => sources.find_member_type(model, c, r).is_some(),
                            None => sources
                                .find(model, file_index, &format!("{}/{r}", texts.join("/")))
                                .is_some(),
                        })
                }
                (false, false) => {
                    let same_package = resolve(&texts).is_some_and(|c| {
                        model.class_package(c)
                            == model.lookup_package(data.module, data.package.as_str())
                            && model
                                .complete(c)
                                .is_ok_and(|i| matches!(i.nesting, Nesting::TopLevel))
                    });
                    !same_package
                        && (index.has(Used::Import(
                            file,
                            ImportUse::Single(merapi_span::Symbol::intern(last)),
                        )) || doc_refs.contains(last))
                }
            };
        if used {
            continue;
        }
        out.push(
            Diagnostic::warning(em::UNUSED_IMPORT)
                .arg(texts.join("."))
                .at(Span::new(file, name.syntax().text_range())),
        );
    }
    out
}

pub(crate) fn trimmed_range(node: &SyntaxNode) -> TextRange {
    let mut tokens = node
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .filter(|t| !t.kind().is_trivia());
    let Some(first) = tokens.next() else {
        return node.text_range();
    };
    let last = tokens.last().unwrap_or_else(|| first.clone());
    TextRange::new(first.text_range().start(), last.text_range().end())
}

pub(crate) fn stmt_range(s: &SyntaxNode) -> TextRange {
    match s.kind() {
        merapi_syntax::SyntaxKind::EXPR_STMT => s
            .children()
            .next()
            .map(|e| trimmed_range(&e))
            .unwrap_or_else(|| trimmed_range(s)),
        k if crate::enter::class_decl_kind(k) => ast::TypeDecl::cast(s.clone())
            .and_then(|d| crate::enter::decl_name(&d))
            .map(|t| t.text_range())
            .unwrap_or_else(|| trimmed_range(s)),
        _ => trimmed_range(s),
    }
}

pub(crate) fn statement_range(node: &SyntaxNode) -> TextRange {
    let range = trimmed_range(node);
    let explicit_ctor = node.kind() == merapi_syntax::SyntaxKind::METHOD_CALL
        && node
            .children()
            .find(|n| n.kind() == merapi_syntax::SyntaxKind::ARG_LIST)
            .and_then(|args| args.first_token())
            .and_then(|t| {
                std::iter::successors(t.prev_token(), |t| t.prev_token())
                    .find(|t| !t.kind().is_trivia())
            })
            .is_some_and(|t| matches!(t.text(), "super" | "this"));
    if explicit_ctor
        && let Some(semi) = node
            .last_token()
            .and_then(|t| t.next_token())
            .into_iter()
            .flat_map(|t| std::iter::successors(Some(t), |t| t.next_token()))
            .find(|t| !t.kind().is_trivia())
            .filter(|t| t.text() == ";")
    {
        return TextRange::new(range.start(), semi.text_range().end());
    }
    range
}

fn structurally_required(binding: &SyntaxNode) -> bool {
    use merapi_syntax::SyntaxKind::*;
    for n in binding.ancestors() {
        match n.kind() {
            RECORD_PATTERN | CASE_PATTERN | SWITCH_LABEL => return true,
            INSTANCEOF_EXPR => return false,
            _ => {}
        }
    }
    false
}

fn cites_static_member(model: &Model, class: ClassId, name: &str) -> bool {
    let Ok(info) = model.complete(class) else {
        return false;
    };
    let fixed = |f: Flags| f.contains(Flags::STATIC);
    let field = |f: &merapi_model::FieldInfo| fixed(f.flags) && f.name.as_str() == name;
    let method = |m: &merapi_model::MethodInfo| {
        fixed(m.flags)
            && m.name.as_str() == name
            && (m.params.is_empty() || m.is_varargs() && m.params.len() == 1)
    };
    info.fields.iter().any(field)
        || info.methods.iter().any(method)
        || info
            .superclass
            .iter()
            .chain(&info.interfaces)
            .filter_map(Type::class_id)
            .any(|sup| cites_static_member(model, sup, name))
}

fn javadoc_references(root: &SyntaxNode) -> FxHashSet<String> {
    use merapi_syntax::SyntaxKind::*;
    let mut out = FxHashSet::default();
    for token in root
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
    {
        if token.kind() != DOC_COMMENT {
            continue;
        }
        let mut next = token.next_token();
        while let Some(t) = &next
            && t.kind().is_trivia()
        {
            next = t.next_token();
        }
        let attached = next.is_some_and(|t| {
            t.parent_ancestors().any(|n| {
                matches!(
                    n.kind(),
                    CLASS_DECL
                        | INTERFACE_DECL
                        | ENUM_DECL
                        | RECORD_DECL
                        | ANNOTATION_TYPE_DECL
                        | METHOD_DECL
                        | CONSTRUCTOR_DECL
                        | COMPACT_CONSTRUCTOR_DECL
                        | FIELD_DECL
                        | ENUM_CONSTANT
                ) && n
                    .descendants_with_tokens()
                    .filter_map(|e| e.into_token())
                    .find(|x| !x.kind().is_trivia())
                    .is_some_and(|x| x == t)
            })
        });
        if attached {
            doc_comment_references(token.text(), &mut out);
        }
    }
    out
}

fn doc_comment_references(text: &str, out: &mut FxHashSet<String>) {
    const TAGS: [&str; 6] = ["see", "link", "linkplain", "value", "throws", "exception"];
    let is_ident = |c: char| c.is_alphanumeric() || c == '_' || c == '$' || c == '.';
    let first_segment = |out: &mut FxHashSet<String>, name: &str| {
        if let Some(first) = name.split('.').next()
            && first.starts_with(|c: char| c.is_alphabetic() || c == '_' || c == '$')
        {
            out.insert(first.to_string());
        }
    };
    let mut i = 0;
    while let Some(at) = text[i..].find('@') {
        let start = i + at + 1;
        let end = text[start..]
            .find(|c: char| !c.is_ascii_alphabetic())
            .map_or(text.len(), |n| start + n);
        i = end;
        if !TAGS.contains(&&text[start..end]) {
            continue;
        }
        let rest = text[end..].trim_start_matches(|c: char| c.is_whitespace() || c == '*');
        let type_end = rest.find(|c: char| !is_ident(c)).unwrap_or(rest.len());
        first_segment(out, &rest[..type_end]);
        if let Some(member) = rest.strip_prefix('#') {
            let end = member.find(|c: char| !is_ident(c)).unwrap_or(member.len());
            if !member[end..].starts_with('(') {
                out.insert(format!("#{}", &member[..end]));
            }
        }
        if let Some(member) = rest[type_end..].strip_prefix('#')
            && let Some(open) = member.find('(')
            && member[..open].chars().all(is_ident)
            && let Some(close) = member[open..].find(')')
        {
            for param in member[open + 1..open + close].split(',') {
                first_segment(
                    out,
                    param
                        .trim()
                        .split(|c: char| !is_ident(c))
                        .next()
                        .unwrap_or(""),
                );
            }
        }
    }
}

pub fn missing_instance(d: &Diagnostic) -> bool {
    d.key == em::MISSING_ENCLOSING_INSTANCE || d.key == em::MISSING_ENCLOSING_INSTANCE_FOR_SUPER
}

pub fn abandoned_lambdas(sources: &Sources, d: &Diagnostic) -> Vec<(FileId, TextRange)> {
    use merapi_syntax::SyntaxKind::LAMBDA_EXPR;
    let label = d.primary.as_ref().filter(|_| missing_instance(d));
    let Some(at) = label.map(|l| l.span) else {
        return Vec::new();
    };
    let Some(data) = sources.files.iter().find(|f| f.file == at.file) else {
        return Vec::new();
    };
    let root = SyntaxNode::new_root(data.green.clone());
    let token = root.token_at_offset(at.range.start()).right_biased();
    let body = |n: &SyntaxNode| n.kind() == merapi_syntax::SyntaxKind::CLASS_BODY;
    let mut around = token.iter().flat_map(|t| t.parent_ancestors());
    let lambda = around.find(|n| n.kind() == LAMBDA_EXPR || body(n));
    let Some(lambda) = lambda.filter(|n| n.kind() == LAMBDA_EXPR) else {
        return Vec::new();
    };
    let class = lambda.ancestors().find(|n| body(n));
    let start = lambda.text_range().start();
    let later = class.iter().flat_map(|c| c.descendants()).filter(|n| {
        n.kind() == LAMBDA_EXPR
            && n.text_range().start() > start
            && n.ancestors().find(|a| body(a)) == class
    });
    later.map(|n| (at.file, n.text_range())).collect()
}

pub(crate) fn declares_lambda_parameter(node: &SyntaxNode) -> bool {
    let mut around = node.ancestors();
    around
        .find(|n| {
            let scope = n.kind() == merapi_syntax::SyntaxKind::LAMBDA_EXPR || context_node(n);
            scope || ast::Stmt::can_cast(n.kind())
        })
        .is_some_and(|n| n.kind() == merapi_syntax::SyntaxKind::LAMBDA_EXPR)
}

struct Unused<'a> {
    null_annotations: &'a [String],
    types: &'a crate::types::Types<'a>,
    checks: SignatureChecks,
    model: &'a Model,
    mtypes: &'a merapi_types::Types<'a>,
    sources: &'a Sources,
    index: &'a UseIndex,
    tainted: &'a Tainted,
    writes: FxHashSet<(FileId, TextSize)>,
    assigned: FxHashSet<(FileId, TextSize)>,
    out: Vec<Diagnostic>,
}

#[derive(Clone, Copy, Default)]
pub struct SignatureChecks {
    pub preserved_locals: bool,
    pub parameters: bool,
    pub implementing_parameters: bool,
    pub overriding_parameters: bool,
    pub documented_parameters: bool,
    pub exception_parameters: bool,
    pub type_parameters: bool,
    pub thrown: bool,
    pub overriding_thrown: bool,
    pub documented_thrown: bool,
    pub exempt_thrown: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn unused_declarations(
    model: &Model,
    mtypes: &merapi_types::Types<'_>,
    sources: &Sources,
    index: &UseIndex,
    tainted: &Tainted,
    units: &[ClassUnit],
    null_annotations: &[String],
    types: &crate::types::Types<'_>,
    checks: SignatureChecks,
) -> Vec<Diagnostic> {
    let mut u = Unused {
        null_annotations,
        types,
        checks,
        model,
        mtypes,
        sources,
        index,
        tainted,
        writes: FxHashSet::default(),
        assigned: FxHashSet::default(),
        out: Vec::new(),
    };
    for unit in units {
        u.collect_writes(unit);
    }
    for unit in units {
        u.locals(unit);
    }
    if checks.thrown {
        for unit in units {
            u.thrown(unit);
        }
    }
    if checks.type_parameters {
        for unit in units {
            u.type_parameters(unit);
        }
    }
    let mut classes: Vec<usize> = units
        .iter()
        .filter_map(|unit| sources.class_index(unit.class))
        .collect();
    classes.sort_unstable();
    classes.dedup();
    let indirect = u.indirectly_used(&classes);
    for &i in &classes {
        u.class(i, &indirect);
    }
    u.out
}

impl Unused<'_> {
    fn collect_writes<'u>(&mut self, unit: &'u ClassUnit) {
        let file = unit.file;
        let Some(index) = self.sources.class_index(unit.class) else {
            return;
        };
        let data = &self.sources.files[self.sources.classes()[index].file];
        let mut w = Writes {
            file,
            root: SyntaxNode::new_root(data.green.clone()),
            out: &mut self.writes,
            assigned: &mut self.assigned,
            dead: &self.tainted.dead_compounds,
            symtab: self.types.syms,
            model: self.model,
            preserved: self.checks.preserved_locals,
            locals: &[],
            compounds: 0,
            in_lambda: false,
            appended: FxHashSet::default(),
            initialized: Vec::new(),
        };
        let mut discarded: Vec<Discarded<'u>> = Vec::new();
        let mut keep = |initialized: Vec<Initialized<'u>>, locals: &'u [crate::ir::LocalVar]| {
            let named = initialized.into_iter().filter_map(|(id, init, in_lambda)| {
                let var = locals.get(id.index()).filter(|v| !v.synthetic)?;
                matches!(var.kind, VarKind::Local).then_some((var.pos, init, in_lambda, locals))
            });
            discarded.extend(named);
        };
        for m in &unit.methods {
            if let Some(body) = &m.body {
                w.locals = &m.locals;
                body.stmts.iter().for_each(|s| w.stmt(s));
                keep(std::mem::take(&mut w.initialized), &m.locals);
                w.appended.clear();
            }
        }
        for init in &unit.initializers {
            let locals = match init {
                Initializer::Field { value, locals, .. } => {
                    w.locals = locals;
                    w.expr(value, true);
                    locals
                }
                Initializer::Block { body, locals, .. } => {
                    w.locals = locals;
                    body.stmts.iter().for_each(|s| w.stmt(s));
                    locals
                }
            };
            keep(std::mem::take(&mut w.initialized), locals);
            w.appended.clear();
        }
        if self.checks.preserved_locals {
            return;
        }
        loop {
            let before = discarded.len();
            discarded.retain(|&(pos, init, in_lambda, locals)| {
                let none = TextRange::empty(pos);
                let read = self
                    .index
                    .used_outside(Used::Local(file, pos), file, none, w.out);
                if !read {
                    w.in_lambda = in_lambda;
                    w.locals = locals;
                    w.appended.clear();
                    w.discard(init);
                }
                read
            });
            if discarded.len() == before {
                break;
            }
        }
    }

    fn locals(&mut self, unit: &ClassUnit) {
        let file = unit.file;
        let Some(file_index) = self.sources.files.iter().position(|f| f.file == file) else {
            return;
        };
        let root = SyntaxNode::new_root(self.sources.files[file_index].green.clone());
        let mut groups: Vec<(&[crate::ir::LocalVar], TextSize)> = Vec::new();
        for m in &unit.methods {
            if m.body.is_some() {
                groups.push((&m.locals, m.body_pos));
                if self.checks.parameters {
                    self.parameters(unit, m, file_index, &root);
                }
            }
        }
        for init in &unit.initializers {
            match init {
                Initializer::Field { locals, .. } | Initializer::Block { locals, .. } => {
                    groups.push((locals, TextSize::default()))
                }
            }
        }
        let unnamed_vars = self.sources.options.source >= 22
            || (self.sources.options.source == 21 && self.sources.options.preview);
        let mut lambda_parameters = FxHashSet::default();
        for (locals, start) in groups {
            for var in locals {
                let checked = match var.kind {
                    VarKind::Local => true,
                    VarKind::Resource => unnamed_vars,
                    VarKind::Param => unnamed_vars && var.pos > start,
                    VarKind::Binding | VarKind::PreservedBinding => true,
                    VarKind::CatchParam | VarKind::MultiCatchParam => {
                        self.checks.exception_parameters
                    }
                };
                if var.synthetic || !checked || var.name.as_str() == "_" {
                    continue;
                }
                let Some(token) = root.token_at_offset(var.pos).right_biased() else {
                    continue;
                };
                let caught = matches!(var.kind, VarKind::CatchParam | VarKind::MultiCatchParam);
                if token.text_range().start() != var.pos
                    || caught && token.text() != var.name.as_str()
                {
                    continue;
                }
                let Some(parent) = token.parent() else {
                    continue;
                };
                let parameter = matches!(var.kind, VarKind::Param);
                let declared = |known: &mut FxHashSet<TextSize>| {
                    declares_lambda_parameter(&parent) && known.insert(var.pos)
                };
                if parameter && !declared(&mut lambda_parameters) {
                    continue;
                }
                if self.tainted.covers(file, &parent)
                    || self.tainted.covers_flow(file, &parent)
                    || self.tainted.syntax_suppressed(file, var.pos)
                {
                    continue;
                }
                if self.tainted.dead(file, var.pos) || self.suppressed_at(file_index, var.pos) {
                    continue;
                }
                if matches!(var.kind, VarKind::Binding | VarKind::PreservedBinding)
                    && !unnamed_vars
                    && structurally_required(&parent)
                {
                    continue;
                }
                let ignored = match parameter {
                    true => &self.assigned,
                    false => &self.writes,
                };
                if self.index.sites_of_local(file, var.pos).any(|pos| {
                    !ignored.contains(&(file, pos))
                        && !root
                            .token_at_offset(pos)
                            .right_biased()
                            .and_then(|token| token.parent())
                            .is_some_and(|node| self.tainted.covers(file, &node))
                }) {
                    continue;
                }
                self.out.push(
                    Diagnostic::warning(match parameter {
                        true => em::UNUSED_LAMBDA_PARAMETER,
                        false if caught => em::UNUSED_EXCEPTION_PARAMETER,
                        false => em::UNUSED_LOCAL,
                    })
                    .arg(var.name.as_str())
                    .at(Span::new(file, token.text_range())),
                );
            }
        }
    }

    fn parameters(
        &mut self,
        unit: &ClassUnit,
        m: &crate::ir::MethodUnit,
        file_index: usize,
        root: &SyntaxNode,
    ) {
        let file = unit.file;
        let string = |t: &Type| t.class_id() == Some(self.types.syms.string);
        let main = m.name.as_str() == "main"
            && m.flags.intersects(Flags(Flags::PUBLIC.0 | Flags::STATIC.0))
            && matches!(m.ret, Type::Void)
            && matches!(&m.params[..], [p] if matches!(&m.locals[p.index()].ty, Type::Array(e) if string(e)));
        if main {
            return;
        }
        let Some(decl) = declaration(self.sources, unit, m) else {
            return;
        };
        let mut unused = Vec::new();
        for p in &m.params {
            let Some(var) = m.locals.get(p.index()).filter(|v| !v.synthetic) else {
                continue;
            };
            let token = root.token_at_offset(var.pos).right_biased();
            let Some(token) = token.filter(|t| {
                t.text_range().start() == var.pos
                    && t.text() == var.name.as_str()
                    && t.parent_ancestors().any(|n| n == decl)
            }) else {
                continue;
            };
            let read = self.index.used_outside(
                Used::Local(file, var.pos),
                file,
                TextRange::empty(var.pos),
                &self.writes,
            );
            if !read && var.name.as_str() != "_" {
                unused.push((var.name, token.text_range()));
            }
        }
        if unused.is_empty()
            || self.tainted.covers(file, &decl)
            || self.suppressed_at(file_index, decl.text_range().start())
        {
            return;
        }
        let (implementing, overriding) = method_id(self.model, unit, m)
            .map_or((false, false), |id| overridden(self.model, self.mtypes, id));
        if implementing && !self.checks.implementing_parameters
            || overriding && !implementing && !self.checks.overriding_parameters
        {
            return;
        }
        let documented = match self.checks.documented_parameters {
            true => documented(&decl, &["param"]),
            false => Vec::new(),
        };
        for (name, range) in unused {
            if documented.iter().any(|d| d == name.as_str()) {
                continue;
            }
            self.out.push(
                Diagnostic::warning(em::UNUSED_PARAMETER)
                    .arg(name.as_str())
                    .at(Span::new(file, range)),
            );
        }
    }

    fn thrown(&mut self, unit: &ClassUnit) {
        let file = unit.file;
        for m in &unit.methods {
            let (Some(body), false) = (&m.body, m.throws.is_empty()) else {
                continue;
            };
            let Some(decl) = declaration(self.sources, unit, m) else {
                continue;
            };
            let clause = decl.children().find_map(ast::ThrowsClause::cast);
            let nodes: Vec<ast::Type> = clause.map(|c| c.types().collect()).unwrap_or_default();
            if nodes.len() != m.throws.len() || self.tainted.covers(file, &decl) {
                continue;
            }
            let assigned = |pos: TextSize| {
                self.index
                    .sites
                    .get(&Used::Local(file, pos))
                    .is_some_and(|sites| {
                        sites
                            .iter()
                            .any(|s| self.assigned.contains(s) || self.writes.contains(s))
                    })
            };
            let mut thrown = crate::ecj_thrown::Thrown {
                types: self.types,
                file,
                locals: &m.locals,
                assigned: &assigned,
                caught: FxHashMap::default(),
                raised: Vec::new(),
            };
            thrown.block(body);
            let mut raised = std::mem::take(&mut thrown.raised);
            let creates = matches!(
                m.kind,
                crate::ir::MethodKind::Constructor {
                    calls_this: false,
                    ..
                }
            );
            for init in unit
                .initializers
                .iter()
                .filter(|i| creates && !i.is_static())
            {
                let (Initializer::Field { locals, .. } | Initializer::Block { locals, .. }) = init;
                let mut inner = crate::ecj_thrown::Thrown {
                    types: self.types,
                    file,
                    locals,
                    assigned: &assigned,
                    caught: FxHashMap::default(),
                    raised: Vec::new(),
                };
                match init {
                    Initializer::Field { value, .. } => inner.expr(value),
                    Initializer::Block { body, .. } => inner.block(body),
                }
                raised.append(&mut inner.raised);
            }
            let syms = self.types.syms;
            let exempt = |t: &Type| {
                let general = t
                    .class_id()
                    .is_some_and(|c| c == syms.exception || c == syms.throwable);
                match general {
                    true => self.checks.exempt_thrown,
                    false => [syms.runtime_exception, syms.error]
                        .iter()
                        .any(|c| self.types.is_subtype(t, &Type::class(*c))),
                }
            };
            let unused: Vec<usize> = (0..nodes.len())
                .filter(|&i| {
                    let declared = &m.throws[i];
                    !matches!(declared, Type::Error)
                        && !exempt(declared)
                        && !raised.iter().any(|r| {
                            self.types.is_subtype(r, declared) || self.types.is_subtype(declared, r)
                        })
                })
                .collect();
            if unused.is_empty() {
                continue;
            }
            let Some(id) = method_id(self.model, unit, m) else {
                continue;
            };
            if !self.checks.overriding_thrown
                && overridden(self.model, self.mtypes, id) != (false, false)
            {
                continue;
            }
            let documented = match self.checks.documented_thrown {
                true => documented(&decl, &["throws", "exception"]),
                false => Vec::new(),
            };
            let short = Short(self.model);
            for i in unused {
                let shown = short.short_type(&m.throws[i]);
                let simple = |name: &str| name.rsplit('.').next().map(str::to_string);
                if documented.iter().any(|d| simple(d) == simple(&shown)) {
                    continue;
                }
                let owner = short.short_class(unit.class);
                let d = match m.name.as_str() {
                    "<init>" => Diagnostic::warning(em::UNUSED_CONSTRUCTOR_THROWN_EXCEPTION)
                        .arg(owner)
                        .arg(short.params(id)),
                    name => Diagnostic::warning(em::UNUSED_METHOD_THROWN_EXCEPTION)
                        .arg(owner)
                        .arg(name)
                        .arg(short.params(id)),
                };
                let range = trimmed_range(nodes[i].syntax());
                self.out.push(d.arg(shown).at(Span::new(file, range)));
            }
        }
    }

    fn type_parameters(&mut self, unit: &ClassUnit) {
        use merapi_syntax::SyntaxKind::*;
        let Some(node) = self
            .sources
            .class_index(unit.class)
            .and_then(|i| self.sources.class_node(i))
        else {
            return;
        };
        let file = unit.file;
        if self.tainted.unparsed.contains(&file) || self.tainted.covers(file, &node) {
            return;
        }
        let body = node
            .children()
            .filter(|n| matches!(n.kind(), CLASS_BODY | ENUM_BODY));
        let methods = body.flat_map(|b| b.children()).filter(|n| {
            matches!(n.kind(), METHOD_DECL | CONSTRUCTOR_DECL)
                && n.children().any(|c| c.kind() == BLOCK)
        });
        let decls: Vec<SyntaxNode> = std::iter::once(node.clone()).chain(methods).collect();
        for decl in decls {
            let Some(list) = decl.children().find(|n| n.kind() == TYPE_PARAMETERS) else {
                continue;
            };
            if self.tainted.covers(file, &decl) {
                continue;
            }
            let documented = match self.checks.documented_parameters {
                true => documented(&decl, &["param"]),
                false => Vec::new(),
            };
            for parameter in list.children().filter(|n| n.kind() == TYPE_PARAMETER) {
                let Some(name) = ast::TypeParameter::cast(parameter).and_then(|p| p.name()) else {
                    continue;
                };
                let shown = ast::token_name(&name).to_string();
                let tagged = format!("<{shown}>");
                if documented.contains(&tagged) || mentions_type(&decl, &name, &shown) {
                    continue;
                }
                self.out.push(
                    Diagnostic::warning(em::UNUSED_TYPE_PARAMETER)
                        .arg(shown)
                        .at(Span::new(file, name.text_range())),
                );
            }
        }
    }

    fn enclosed_by_private(&self, index: usize) -> bool {
        let classes = self.sources.classes();
        let mut current = Some(index);
        while let Some(i) = current {
            let class = &classes[i];
            if matches!(class.kind, NestKind::Local | NestKind::Anonymous) {
                return true;
            }
            if self.class_flags(class.id).contains(Flags::PRIVATE) {
                return true;
            }
            current = class.outer;
        }
        false
    }

    fn class_flags(&self, class: ClassId) -> Flags {
        self.model
            .complete(class)
            .map(|i| i.flags)
            .unwrap_or(Flags(0))
    }

    fn indirectly_used(&self, classes: &[usize]) -> FxHashSet<ClassId> {
        let mut out = FxHashSet::default();
        for &i in classes {
            let id = self.sources.classes()[i].id;
            if self.class_flags(id).contains(Flags::PRIVATE) {
                continue;
            }
            let mut sup = self.model.complete(id).ok().and_then(|c| c.superclass_id());
            while let Some(s) = sup
                && self.sources.class_index(s).is_some()
                && self.class_flags(s).contains(Flags::PRIVATE)
            {
                out.insert(s);
                sup = self.model.complete(s).ok().and_then(|c| c.superclass_id());
            }
        }
        out
    }

    fn collision_ranges(&self, file_index: usize) -> Vec<TextRange> {
        self.tainted
            .collision_ranges(self.sources.files[file_index].file)
            .to_vec()
    }

    fn suppressed_by_enclosing_collision(&self, file_index: usize, node: &SyntaxNode) -> bool {
        let range = node.text_range();
        self.collision_ranges(file_index)
            .iter()
            .any(|r| r.contains_range(range))
    }

    fn suppressed_at(&self, file_index: usize, pos: TextSize) -> bool {
        self.collision_ranges(file_index)
            .iter()
            .any(|r| r.contains(pos))
    }

    fn class(&mut self, index: usize, indirect_set: &FxHashSet<ClassId>) {
        let class = &self.sources.classes()[index];
        let id = class.id;
        let Some(node) = self.sources.class_node(index) else {
            return;
        };
        let file = self.sources.files[class.file].file;
        if self.tainted.unparsed.contains(&file) || self.tainted.covers(file, &node) {
            return;
        }
        if self.suppressed_by_enclosing_collision(class.file, &node) {
            return;
        }
        let Ok(info) = self.model.complete(id) else {
            return;
        };
        let private_scope = self.enclosed_by_private(index);
        let indirect = indirect_set.contains(&id);
        if private_scope && matches!(class.kind, NestKind::Member | NestKind::Local) {
            let mods = decl_modifiers(&node);
            let indirectly = class
                .outer
                .is_some_and(|o| indirect_set.contains(&self.sources.classes()[o].id))
                && !info.flags.contains(Flags::PRIVATE);
            if !indirectly
                && !self.index.used_outside(
                    Used::Class(id),
                    file,
                    node.text_range(),
                    &FxHashSet::default(),
                )
                && !excluded_by_annotation(mods.as_ref(), Kind::Type, self.null_annotations)
                && (class.kind != NestKind::Local
                    || !self.suppressed_by_enclosing_collision(class.file, &node))
                && (class.kind != NestKind::Member
                    || class.outer.is_none_or(|o| {
                        ast::TypeDecl::cast(node.clone())
                            .and_then(|d| crate::enter::decl_name(&d))
                            .is_none_or(|name| {
                                !crate::hiding::member_collides_with_enclosing(
                                    self.sources,
                                    o,
                                    merapi_span::Symbol::intern(&ast::token_name(&name)),
                                )
                            })
                    }))
                && let Some(name) =
                    ast::TypeDecl::cast(node.clone()).and_then(|d| crate::enter::decl_name(&d))
            {
                let at = Span::new(file, name.text_range());
                self.out.push(
                    Diagnostic::warning(em::UNUSED_PRIVATE_TYPE)
                        .arg(Short(self.model).short_class(id))
                        .at(at),
                );
            }
        }
        let Some(header) = self.sources.header(self.model, index) else {
            return;
        };
        let members = self.sources.members(index);
        if info.methods.iter().any(|m| m.flags.contains(Flags::NATIVE)) {
            return;
        }
        const METHOD_SOURCE: &str = "org/junit/jupiter/params/provider/MethodSource";
        let scope = self.sources.scope(self.model, class.file);
        let junit = scope
            .single
            .get(&merapi_span::Symbol::intern("MethodSource"))
            .is_some_and(|c| self.model.class_name(*c).as_str() == METHOD_SOURCE);
        let method_sources = junit_method_sources(&members, junit);
        for (i, source) in header.fields.iter().enumerate() {
            if source.member == usize::MAX {
                continue;
            }
            let Some(ast::Member::FieldDecl(decl)) = members.get(source.member) else {
                continue;
            };
            let Some(declarator) = decl.declarators().nth(source.declarator) else {
                continue;
            };
            let Some(field) = info.fields.get(i) else {
                continue;
            };
            if !field.flags.contains(Flags::PRIVATE) && !private_scope {
                continue;
            }
            if indirect && !field.flags.contains(Flags::PRIVATE) {
                continue;
            }
            let fid = FieldId {
                class: id,
                index: i as u32,
            };
            if self.index.used_outside(
                Used::Field(fid),
                file,
                declarator.syntax().text_range(),
                &self.writes,
            ) {
                continue;
            }
            if self.serial_field(id, field) {
                continue;
            }
            if excluded_by_annotation(
                decl.modifiers().as_ref(),
                Kind::Field,
                self.null_annotations,
            ) {
                continue;
            }
            let Some(name) = declarator.name() else {
                continue;
            };
            if self.suppressed_at(class.file, name.text_range().start()) {
                continue;
            }
            self.out.push(
                Diagnostic::warning(em::UNUSED_PRIVATE_FIELD)
                    .arg(Short(self.model).short_class(id))
                    .arg(field.name.as_str())
                    .at(Span::new(file, name.text_range())),
            );
        }
        let ctors_non_private = info
            .methods
            .iter()
            .zip(header.methods.iter())
            .any(|(m, s)| {
                m.name.as_str() == "<init>"
                    && !m.flags.contains(Flags::PRIVATE)
                    && matches!(s, MethodSource::Declared { .. })
            });
        for (i, source) in header.methods.iter().enumerate() {
            let MethodSource::Declared { member } = *source else {
                continue;
            };
            let Some(m) = info.methods.get(i) else {
                continue;
            };
            let mid = MethodId {
                class: id,
                index: i as u32,
            };
            let (decl, mods, name, end) = match members.get(member) {
                Some(ast::Member::MethodDecl(d)) => (
                    d.syntax().clone(),
                    d.modifiers(),
                    d.name(),
                    header_end(d.syntax()),
                ),
                Some(ast::Member::ConstructorDecl(d)) => (
                    d.syntax().clone(),
                    d.modifiers(),
                    d.name(),
                    header_end(d.syntax()),
                ),
                _ => continue,
            };
            let Some(name) = name else {
                continue;
            };
            if self.tainted.covers(file, &decl)
                || self.sources.options.ecj.active
                    && self.tainted.covers_inside_direct(self.sources, file, &decl)
            {
                continue;
            }
            if self.suppressed_by_enclosing_collision(class.file, &decl) {
                continue;
            }
            if self.index.used_outside(
                Used::Method(mid),
                file,
                decl.text_range(),
                &FxHashSet::default(),
            ) {
                continue;
            }
            let ctor = m.name.as_str() == "<init>";
            if ctor {
                if m.flags.contains(Flags::PRIVATE) {
                    if !ctors_non_private {
                        continue;
                    }
                } else if !private_scope {
                    continue;
                }
                if !self.ctor_reportable(id, mid, &decl, m) {
                    continue;
                }
                if excluded_by_annotation(mods.as_ref(), Kind::Method, self.null_annotations) {
                    continue;
                }
                let end = end.unwrap_or_else(|| name.text_range().end());
                self.out.push(
                    Diagnostic::warning(em::UNUSED_PRIVATE_CONSTRUCTOR)
                        .arg(Short(self.model).short_class(id))
                        .arg(Short(self.model).params(mid))
                        .at(Span::new(
                            file,
                            TextRange::new(name.text_range().start(), end),
                        )),
                );
                continue;
            }
            if m.flags.contains(Flags::ABSTRACT)
                || (m.params.is_empty() && method_sources.contains(m.name.as_str()))
            {
                continue;
            }
            if !m.flags.contains(Flags::PRIVATE)
                && (!private_scope
                    || self.overrides(id, mid, m)
                    || self.inherited_implementation(id, mid, m))
            {
                continue;
            }
            if self.serial_method(m) {
                continue;
            }
            if excluded_by_annotation(mods.as_ref(), Kind::Method, self.null_annotations) {
                continue;
            }
            let end = end.unwrap_or_else(|| name.text_range().end());
            self.out.push(
                Diagnostic::warning(em::UNUSED_PRIVATE_METHOD)
                    .arg(Short(self.model).short_class(id))
                    .arg(m.name.as_str())
                    .arg(Short(self.model).params(mid))
                    .at(Span::new(
                        file,
                        TextRange::new(name.text_range().start(), end),
                    )),
            );
        }
    }

    fn ctor_reportable(
        &self,
        class: ClassId,
        ctor: MethodId,
        decl: &SyntaxNode,
        m: &merapi_model::MethodInfo,
    ) -> bool {
        if calls_this(decl) {
            return true;
        }
        let Ok(info) = self.model.complete(class) else {
            return false;
        };
        let Some(sup) = info.superclass_id() else {
            return false;
        };
        let Ok(sinfo) = self.model.complete(sup) else {
            return false;
        };
        let Some(no_arg) = sinfo
            .methods
            .iter()
            .find(|s| s.name.as_str() == "<init>" && s.params.is_empty())
        else {
            return false;
        };
        if no_arg.flags.contains(Flags::PRIVATE) && !self.same_outermost(class, sup) {
            return false;
        }
        if !no_arg.flags.intersects(Flags(
            Flags::PUBLIC.0 | Flags::PROTECTED.0 | Flags::PRIVATE.0,
        )) && self.model.class_package(class) != self.model.class_package(sup)
        {
            return false;
        }
        if m.flags.contains(Flags::PUBLIC)
            && m.params.is_empty()
            && info.flags.contains(Flags::STATIC)
            && self.is_subclass_of(class, "java/io/Externalizable")
        {
            return false;
        }
        let _ = ctor;
        true
    }

    fn same_outermost(&self, a: ClassId, b: ClassId) -> bool {
        self.outermost(a) == self.outermost(b)
    }

    fn outermost(&self, class: ClassId) -> ClassId {
        let mut c = class;
        while let Ok(info) = self.model.complete(c) {
            match info.nesting {
                Nesting::Member { outer: o } => c = o,
                Nesting::Local { enclosing: o } | Nesting::Anonymous { enclosing: o } => c = o,
                Nesting::TopLevel => break,
            }
        }
        c
    }

    fn is_subclass_of(&self, class: ClassId, name: &str) -> bool {
        self.model
            .find(name)
            .is_some_and(|base| self.mtypes.is_subclass(class, base))
    }

    fn serial_field(&self, class: ClassId, field: &merapi_model::FieldInfo) -> bool {
        let flags = Flags(Flags::STATIC.0 | Flags::FINAL.0);
        if !field.flags.contains(flags) {
            return false;
        }
        let serial = match field.name.as_str() {
            "serialVersionUID" => {
                matches!(field.ty, Type::Primitive(merapi_model::PrimitiveType::Long))
            }
            "serialPersistentFields" => match &field.ty {
                Type::Array(e) => {
                    e.class_id().map(|c| self.model.class_name(c).to_string())
                        == Some("java/io/ObjectStreamField".to_string())
                }
                _ => false,
            },
            _ => false,
        };
        serial && self.is_subclass_of(class, "java/io/Serializable")
    }

    fn serial_method(&self, m: &merapi_model::MethodInfo) -> bool {
        if m.flags.contains(Flags::STATIC) {
            return false;
        }
        matches!(
            (m.name.as_str(), m.descriptor.as_str()),
            ("readObject", "(Ljava/io/ObjectInputStream;)V")
                | ("writeObject", "(Ljava/io/ObjectOutputStream;)V")
                | ("readResolve", "()Ljava/lang/Object;")
                | ("writeReplace", "()Ljava/lang/Object;")
        )
    }

    fn overrides(&self, class: ClassId, mid: MethodId, m: &merapi_model::MethodInfo) -> bool {
        let this = self.mtypes.declared_type(class);
        for sup in self.mtypes.closure(&this).iter() {
            let Some(sc) = sup.class_id() else {
                continue;
            };
            if sc == class {
                continue;
            }
            let Ok(info) = self.model.complete(sc) else {
                continue;
            };
            for (j, other) in info.methods.iter().enumerate() {
                if other.name != m.name
                    || other.params.len() != m.params.len()
                    || other.flags.contains(Flags::PRIVATE)
                    || other.flags.contains(Flags::STATIC) != m.flags.contains(Flags::STATIC)
                {
                    continue;
                }
                let oid = MethodId {
                    class: sc,
                    index: j as u32,
                };
                if self.mtypes.overrides(mid, oid, class, false) {
                    return true;
                }
            }
        }
        false
    }

    fn inherits(&self, sub: ClassId, class: ClassId, m: &merapi_model::MethodInfo) -> bool {
        let mut current = Some(sub);
        while let Some(c) = current.filter(|c| *c != class) {
            let hidden = self.model.complete(c).is_ok_and(|info| {
                let mut same = info.methods.iter().filter(|o| o.name == m.name);
                same.any(|o| o.params.len() == m.params.len())
            });
            if hidden {
                return false;
            }
            current = self.model.superclass(c).ok().flatten();
        }
        current.is_some()
    }

    fn inherited_implementation(
        &self,
        class: ClassId,
        mid: MethodId,
        m: &merapi_model::MethodInfo,
    ) -> bool {
        for (index, sub) in self.sources.classes().iter().enumerate() {
            if sub.id == class || !self.mtypes.is_subclass(sub.id, class) {
                continue;
            }
            if !self.enclosed_by_private(index) && self.inherits(sub.id, class, m) {
                return true;
            }
            if m.flags.contains(Flags::STATIC) || m.flags.contains(Flags::ABSTRACT) {
                continue;
            }
            let site = self.mtypes.declared_type(sub.id);
            for sup in self.mtypes.closure(&site).iter() {
                let Some(sc) = sup.class_id() else {
                    continue;
                };
                if sc == class {
                    continue;
                }
                let Ok(info) = self.model.complete(sc) else {
                    continue;
                };
                for (j, other) in info.methods.iter().enumerate() {
                    if other.name != m.name
                        || other.params.len() != m.params.len()
                        || other.flags.contains(Flags::PRIVATE)
                        || other.flags.contains(Flags::STATIC)
                        || !(other.flags.contains(Flags::ABSTRACT)
                            || other.flags.contains(Flags::DEFAULT))
                    {
                        continue;
                    }
                    let oid = MethodId {
                        class: sc,
                        index: j as u32,
                    };
                    if self.mtypes.overrides(mid, oid, sub.id, false) {
                        return true;
                    }
                }
            }
        }
        false
    }
}

pub(crate) fn declaration(
    sources: &Sources,
    unit: &ClassUnit,
    m: &crate::ir::MethodUnit,
) -> Option<SyntaxNode> {
    use merapi_syntax::SyntaxKind::*;
    let index = sources.class_index(unit.class)?;
    let class = sources.class_node(index)?;
    let root = class.ancestors().last()?;
    inside(&root, &class, m.pos).find(|n| matches!(n.kind(), METHOD_DECL | CONSTRUCTOR_DECL))
}

pub(crate) fn inside(
    root: &SyntaxNode,
    class: &SyntaxNode,
    pos: TextSize,
) -> impl Iterator<Item = SyntaxNode> {
    let whole = class.text_range();
    let token = root.token_at_offset(pos).right_biased();
    let around = token.into_iter().flat_map(|t| t.parent_ancestors());
    around.take_while(move |n| whole.contains_range(n.text_range()))
}

pub(crate) fn method_id(
    model: &Model,
    unit: &ClassUnit,
    m: &crate::ir::MethodUnit,
) -> Option<MethodId> {
    let info = model.complete(unit.class).ok()?;
    let index = info
        .methods
        .iter()
        .position(|i| i.name == m.name && i.descriptor == m.descriptor)?;
    Some(MethodId {
        class: unit.class,
        index: index as u32,
    })
}

pub(crate) fn overridden(
    model: &Model,
    mtypes: &merapi_types::Types<'_>,
    id: MethodId,
) -> (bool, bool) {
    let Some(m) = model.method(id) else {
        return (false, false);
    };
    if m.is_constructor() || m.flags.contains(Flags::PRIVATE) {
        return (false, false);
    }
    let mut inherited: Vec<(ClassId, Flags)> = Vec::new();
    for sup in mtypes.closure(&mtypes.declared_type(id.class)).iter() {
        let Some(class) = sup.class_id().filter(|c| *c != id.class) else {
            continue;
        };
        let Ok(info) = model.complete(class) else {
            continue;
        };
        for (j, other) in info.methods.iter().enumerate() {
            let other_id = MethodId {
                class,
                index: j as u32,
            };
            if other.name == m.name
                && other.params.len() == m.params.len()
                && !other.flags.contains(Flags::PRIVATE)
                && other.flags.contains(Flags::STATIC) == m.flags.contains(Flags::STATIC)
                && mtypes.overrides(id, other_id, id.class, false)
            {
                inherited.push((class, other.flags));
            }
        }
    }
    let replaced = |class: ClassId| {
        inherited
            .iter()
            .any(|&(other, _)| other != class && mtypes.is_subclass(other, class))
    };
    let mut found = (false, false);
    for &(class, flags) in &inherited {
        if replaced(class) {
            continue;
        }
        let interface = model
            .complete(class)
            .is_ok_and(|info| info.flags.contains(Flags::INTERFACE));
        match interface || flags.contains(Flags::ABSTRACT) {
            true => found.0 = true,
            false => found.1 = true,
        }
    }
    found
}

fn mentions_type(decl: &SyntaxNode, declared: &merapi_syntax::SyntaxToken, name: &str) -> bool {
    use merapi_syntax::SyntaxKind::*;
    let hides = |n: &SyntaxNode| {
        let own = ast::TypeDecl::cast(n.clone()).and_then(|d| crate::enter::decl_name(&d));
        if own.is_some_and(|t| t.text() == name) {
            return true;
        }
        let parameters = n.children().filter(|c| c.kind() == TYPE_PARAMETERS);
        parameters.flat_map(|p| p.children()).any(|p| {
            ast::TypeParameter::cast(p)
                .and_then(|p| p.name())
                .is_some_and(|t| t.text() == name)
        })
    };
    let tokens = decl
        .descendants_with_tokens()
        .filter_map(|e| e.into_token());
    tokens
        .filter(|t| t.kind() == IDENT && t.text() == name && t != declared)
        .any(|t| {
            let first = std::iter::successors(t.prev_token(), |t| t.prev_token())
                .find(|t| !t.kind().is_trivia())
                .is_none_or(|t| t.kind() != DOT);
            let type_use = t
                .parent()
                .is_some_and(|p| ast::Type::can_cast(p.kind()) || p.kind() == NAME);
            first
                && type_use
                && !t
                    .parent_ancestors()
                    .take_while(|n| n != decl)
                    .any(|n| hides(&n))
        })
}

pub(crate) fn doc_comment(decl: &SyntaxNode) -> Option<merapi_syntax::SyntaxToken> {
    let first = decl
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .find(|t| !t.kind().is_trivia())?;
    std::iter::successors(first.prev_token(), |t| t.prev_token())
        .take_while(|t| t.kind().is_trivia())
        .find(|t| t.kind() == merapi_syntax::SyntaxKind::DOC_COMMENT)
}

fn documented(decl: &SyntaxNode, tags: &[&str]) -> Vec<String> {
    let Some(comment) = doc_comment(decl) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in comment.text().lines() {
        let line = line.trim_start_matches(|c: char| c.is_whitespace() || c == '*' || c == '/');
        let Some((tag, rest)) = line
            .strip_prefix('@')
            .and_then(|l| l.split_once(char::is_whitespace))
        else {
            continue;
        };
        if tags.contains(&tag) {
            let name = rest.split_whitespace().next().unwrap_or_default();
            out.push(name.trim_end_matches("*/").to_string());
        }
    }
    out
}

pub(crate) struct Short<'a>(pub(crate) &'a Model);

impl Short<'_> {
    pub(crate) fn short_class(&self, class: ClassId) -> String {
        let Ok(info) = self.0.complete(class) else {
            return String::new();
        };
        let mut name = match info.nesting {
            Nesting::Member { outer }
                if info
                    .flags
                    .intersects(Flags(Flags::STATIC.0 | Flags::INTERFACE.0)) =>
            {
                format!("{}.{}", self.raw_short(outer), info.simple_name)
            }
            Nesting::Member { outer } => {
                format!("{}.{}", self.short_class(outer), info.simple_name)
            }
            Nesting::Anonymous { .. } => {
                let base = info
                    .interfaces
                    .first()
                    .or(info.superclass.as_ref())
                    .map(|t| self.short_type(t))
                    .unwrap_or_default();
                return format!("new {base}(){{}}");
            }
            _ => info.simple_name.to_string(),
        };
        if !info.type_params.is_empty() {
            let vars: Vec<String> = info
                .type_params
                .iter()
                .map(|v| self.type_var_name(*v))
                .collect();
            name.push('<');
            name.push_str(&vars.join(","));
            name.push('>');
        }
        name
    }

    pub(crate) fn type_var_name(&self, v: merapi_model::TypeVarId) -> String {
        if let Ok(info) = self.0.complete(v.class)
            && let Some(var) = info.type_vars.get(v.index as usize)
        {
            return var.name.to_string();
        }
        self.0
            .type_var_info(v)
            .map(|i| i.name.to_string())
            .unwrap_or_default()
    }

    pub(crate) fn short_type(&self, t: &Type) -> String {
        match t {
            Type::Primitive(p) => p.keyword().to_string(),
            Type::Array(e) => format!("{}[]", self.short_type(e)),
            Type::TypeVar(v) => self.type_var_name(*v),
            Type::Class(c) => {
                if matches!(
                    self.0.complete(c.class).map(|i| i.nesting),
                    Ok(Nesting::Anonymous { .. })
                ) {
                    return self.short_class(c.class);
                }
                let base = match (&c.outer, self.0.complete(c.class).map(|i| i.nesting)) {
                    (Some(outer), _) => {
                        format!("{}.{}", self.short_type(outer), self.simple(c.class))
                    }
                    (None, Ok(Nesting::Member { outer })) => {
                        format!("{}.{}", self.raw_short(outer), self.simple(c.class))
                    }
                    _ => self.simple(c.class),
                };
                if c.args.is_empty() {
                    base
                } else {
                    let args: Vec<String> = c.args.iter().map(|a| self.short_type(a)).collect();
                    format!("{base}<{}>", args.join(","))
                }
            }
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => "?".to_string(),
                Wildcard::Extends(b) => format!("? extends {}", self.short_type(b)),
                Wildcard::Super(b) => format!("? super {}", self.short_type(b)),
            },
            Type::Void => "void".to_string(),
            _ => String::new(),
        }
    }

    pub(crate) fn raw_short(&self, class: ClassId) -> String {
        match self.0.complete(class).map(|i| i.nesting) {
            Ok(Nesting::Member { outer }) => {
                format!("{}.{}", self.raw_short(outer), self.simple(class))
            }
            Ok(Nesting::Anonymous { .. }) => self.short_class(class),
            _ => self.simple(class),
        }
    }

    pub(crate) fn simple(&self, class: ClassId) -> String {
        if let Ok(info) = self.0.complete(class) {
            return info.simple_name.to_string();
        }
        let name = self.0.class_name(class).as_str();
        let simple = name.rsplit('/').next().unwrap_or(name);
        let last = simple.rsplit('$').next().unwrap_or(simple);
        last.trim_start_matches(|c: char| c.is_ascii_digit())
            .to_string()
    }

    pub(crate) fn params(&self, m: MethodId) -> String {
        let Some(info) = self.0.method(m) else {
            return String::new();
        };
        let varargs = info.flags.contains(Flags::VARARGS);
        let n = info.params.len();
        info.params
            .iter()
            .enumerate()
            .map(|(i, p)| match p {
                Type::Array(e) if varargs && i + 1 == n => format!("{}...", self.short_type(e)),
                _ => self.short_type(p),
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn junit_method_sources(members: &[ast::Member], imported: bool) -> FxHashSet<String> {
    let mut out = FxHashSet::default();
    for member in members {
        let ast::Member::MethodDecl(m) = member else {
            continue;
        };
        let Some(mods) = m.modifiers() else {
            continue;
        };
        for a in mods.annotations() {
            let is_source = a.name().is_some_and(|n| {
                let text = n.text();
                (imported && text == "MethodSource")
                    || text == "org.junit.jupiter.params.provider.MethodSource"
            });
            if !is_source {
                continue;
            }
            let value = a.args().and_then(|args| {
                let pairs: Vec<SyntaxNode> = args
                    .syntax()
                    .children()
                    .filter(|c| c.kind() == merapi_syntax::SyntaxKind::ANNOTATION_PAIR)
                    .collect();
                if pairs.is_empty() {
                    return Some(args.syntax().clone());
                }
                pairs.into_iter().find(|p| {
                    ast::AnnotationPair::cast(p.clone())
                        .and_then(|p| p.name())
                        .is_some_and(|n| n.text() == "value")
                })
            });
            match value {
                Some(node) => out.extend(string_values(&node, members)),
                None => {
                    if let Some(name) = m.name() {
                        out.insert(name.text().to_string());
                    }
                }
            }
        }
    }
    out
}

fn string_values(node: &SyntaxNode, members: &[ast::Member]) -> Vec<String> {
    use merapi_syntax::SyntaxKind::*;
    let constant = |name: &str| -> Option<String> {
        members.iter().find_map(|m| {
            let ast::Member::FieldDecl(f) = m else {
                return None;
            };
            let d = f
                .declarators()
                .find(|d| d.name().is_some_and(|n| n.text() == name))?;
            let init = d.initializer()?;
            let tok = init.syntax().first_token()?;
            (init.syntax().kind() == LITERAL && tok.kind() == STRING_LITERAL)
                .then(|| tok.text().trim_matches('"').to_string())
        })
    };
    let concat = |e: &SyntaxNode| -> Option<String> {
        let mut out = String::new();
        for t in e
            .descendants_with_tokens()
            .filter_map(|t| t.into_token())
            .filter(|t| !t.kind().is_trivia())
        {
            match t.kind() {
                STRING_LITERAL => out.push_str(t.text().trim_matches('"')),
                IDENT => out.push_str(&constant(t.text())?),
                PLUS | L_PAREN | R_PAREN => {}
                _ => return None,
            }
        }
        Some(out)
    };
    let mut values = Vec::new();
    for e in node.children() {
        if e.kind() == ELEMENT_VALUE_ARRAY {
            values.extend(e.children().filter_map(|c| concat(&c)));
        } else if e.kind() != NAME {
            values.extend(concat(&e));
        }
    }
    values
}

fn calls_this(decl: &SyntaxNode) -> bool {
    let Some(body) = decl.children().find_map(ast::Block::cast) else {
        return false;
    };
    let Some(first) = body.syntax().children().next() else {
        return false;
    };
    first
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .find(|t| !t.kind().is_trivia())
        .is_some_and(|t| t.kind() == merapi_syntax::SyntaxKind::THIS_KW)
        && first
            .descendants()
            .any(|n| n.kind() == merapi_syntax::SyntaxKind::METHOD_CALL)
}

pub fn header_end(decl: &SyntaxNode) -> Option<TextSize> {
    decl.children()
        .filter(|c| {
            matches!(
                c.kind(),
                merapi_syntax::SyntaxKind::PARAMETER_LIST
                    | merapi_syntax::SyntaxKind::THROWS_CLAUSE
                    | merapi_syntax::SyntaxKind::DIMS
            )
        })
        .map(|c| c.text_range().end())
        .max()
}

pub(crate) fn member_names(member: &SyntaxNode) -> Vec<TextRange> {
    let mut names: Vec<TextRange> = Vec::new();
    if let Some(d) = ast::FieldDecl::cast(member.clone()) {
        names.extend(d.declarators().filter_map(|v| Some(v.name()?.text_range())));
        return names;
    }
    let mut tokens = member.children_with_tokens().filter_map(|e| e.into_token());
    let Some(name) = tokens.find(|t| t.kind() == merapi_syntax::SyntaxKind::IDENT) else {
        return names;
    };
    let end = match crate::enter::class_decl_kind(member.kind()) {
        true => name.text_range().end(),
        false => header_end(member).unwrap_or(name.text_range().end()),
    };
    names.push(TextRange::new(name.text_range().start(), end));
    names
}

fn decl_modifiers(node: &SyntaxNode) -> Option<ast::Modifiers> {
    node.children().find_map(ast::Modifiers::cast)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Type,
    Field,
    Method,
}

fn excluded_by_annotation(
    mods: Option<&ast::Modifiers>,
    kind: Kind,
    null_annotations: &[String],
) -> bool {
    let Some(mods) = mods else {
        return false;
    };
    for a in mods.annotations() {
        let Some(name) = a.name() else {
            continue;
        };
        let text = name.text();
        let simple = text.rsplit('.').next().unwrap_or(&text).to_string();
        match simple.as_str() {
            "SuppressWarnings" | "Deprecated" | "SafeVarargs" => {}
            s if null_annotations.iter().any(|n| n == s) => {}
            "Inject" | "Autowired" => {
                if kind != Kind::Field {
                    return true;
                }
            }
            _ => return true,
        }
    }
    false
}

fn unboxes(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::IncDec { target, .. } => !matches!(target.ty, Type::Primitive(_)),
        ExprKind::CompoundAssign {
            target, operand, ..
        } => !matches!(target.ty, Type::Primitive(_)) && matches!(operand, Operand::Prim(_)),
        _ => false,
    }
}

fn implicit(receiver: &Expr, field: &Expr) -> bool {
    receiver.pos == field.pos
        && matches!(receiver.kind, ExprKind::This | ExprKind::OuterThis { .. })
}

fn named(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Local(_) | ExprKind::Captured { .. } | ExprKind::StaticField { .. } => true,
        ExprKind::Field { receiver, .. } => implicit(receiver, e) || named(receiver),
        _ => false,
    }
}

type Initialized<'u> = (LocalId, &'u Expr, bool);
type Discarded<'u> = (TextSize, &'u Expr, bool, &'u [crate::ir::LocalVar]);

struct Writes<'o, 'u> {
    file: FileId,
    root: SyntaxNode,
    out: &'o mut FxHashSet<(FileId, TextSize)>,
    assigned: &'o mut FxHashSet<(FileId, TextSize)>,
    dead: &'o FxHashSet<(FileId, TextSize)>,
    symtab: &'o crate::types::Symtab,
    model: &'o Model,
    preserved: bool,
    locals: &'u [crate::ir::LocalVar],
    compounds: usize,
    in_lambda: bool,
    appended: FxHashSet<LocalId>,
    initialized: Vec<Initialized<'u>>,
}

impl<'u> Writes<'_, 'u> {
    fn stmt(&mut self, s: &'u Stmt) {
        match &s.kind {
            StmtKind::Expr(e) => return self.expr(e, false),
            StmtKind::Local {
                local,
                init: Some(init),
            } => {
                let before = self.compounds;
                self.expr(init, true);
                if self.compounds != before {
                    self.initialized.push((*local, init, self.in_lambda));
                }
                return;
            }
            _ => {}
        }
        let mut exprs: Vec<&Expr> = Vec::new();
        let mut stmts: Vec<&Stmt> = Vec::new();
        s.for_each_part(&mut |e| exprs.push(e), &mut |st| stmts.push(st));
        for e in exprs {
            self.expr(e, true);
        }
        for st in stmts {
            self.stmt(st);
        }
    }

    fn discard(&mut self, e: &'u Expr) {
        match &e.kind {
            ExprKind::CompoundAssign { .. } | ExprKind::IncDec { .. } => self.expr(e, false),
            ExprKind::Binary {
                op: BinaryOp::Div | BinaryOp::Rem,
                operand: merapi_model::PrimitiveType::Int | merapi_model::PrimitiveType::Long,
                ..
            } => {}
            ExprKind::Binary { lhs, rhs, .. } | ExprKind::RefCompare { lhs, rhs, .. } => {
                self.discard(lhs);
                self.discard(rhs);
            }
            ExprKind::Conditional {
                then, otherwise, ..
            } => {
                self.discard(then);
                self.discard(otherwise);
            }
            ExprKind::Unary { operand, .. } => self.discard(operand),
            ExprKind::Not(expr)
            | ExprKind::Convert { expr, .. }
            | ExprKind::Box { expr, .. }
            | ExprKind::Guarded(expr) => self.discard(expr),
            _ => {}
        }
    }

    fn restarts(&mut self, target: &Expr) -> bool {
        match target.kind {
            ExprKind::Local(id)
                if !self.preserved
                    && self.symtab.is_string(&target.ty)
                    && matches!(self.locals[id.index()].kind, VarKind::Local) =>
            {
                !self.in_lambda || !self.appended.insert(id)
            }
            _ => false,
        }
    }

    fn parenthesized(&self, target: &Expr) -> bool {
        let access = self.root.token_at_offset(target.pos).right_biased();
        let access = access.and_then(|t| t.parent());
        std::iter::successors(access, |n| n.children().next())
            .take_while(|n| {
                matches!(
                    n.kind(),
                    SyntaxKind::NAME_EXPR | SyntaxKind::FIELD_ACCESS | SyntaxKind::PAREN_EXPR
                )
            })
            .any(|n| n.kind() == SyntaxKind::PAREN_EXPR)
    }

    fn parameterized(&self, target: &Expr) -> bool {
        let (field, access, reference) = match &target.kind {
            ExprKind::Field {
                receiver, field, ..
            } => (
                field,
                target,
                implicit(receiver, target) || !named(receiver),
            ),
            ExprKind::StaticField { field, simple, .. } => (field, target, *simple),
            ExprKind::Seq { first, then } => match &then.kind {
                ExprKind::StaticField { field, .. } => (field, &**then, !named(first)),
                _ => return false,
            },
            _ => return false,
        };
        self.generic(field.owner) && (reference || self.parenthesized(access))
    }

    fn generic(&self, mut class: ClassId) -> bool {
        while let Ok(info) = self.model.complete(class) {
            if !info.type_params.is_empty() {
                return true;
            }
            class = match info.nesting {
                Nesting::Member { outer } if !info.flags.contains(Flags::STATIC) => outer,
                Nesting::Local { enclosing } | Nesting::Anonymous { enclosing } => enclosing,
                _ => return false,
            };
        }
        false
    }

    fn target(&mut self, t: &Expr) {
        let t = match &t.kind {
            ExprKind::Seq { then, .. } => then,
            _ => t,
        };
        if matches!(
            t.kind,
            ExprKind::Field { .. }
                | ExprKind::StaticField { .. }
                | ExprKind::Local(_)
                | ExprKind::Captured { .. }
        ) {
            self.out.insert((self.file, t.pos));
        }
    }

    fn expr(&mut self, e: &'u Expr, value: bool) {
        if matches!(
            e.kind,
            ExprKind::CompoundAssign { .. } | ExprKind::IncDec { .. }
        ) {
            self.compounds += 1;
        }
        match &e.kind {
            ExprKind::Assign { target, value } if target.pos != value.pos => {
                self.assigned.insert((self.file, target.pos));
                self.target(target)
            }
            ExprKind::CompoundAssign { target, .. } | ExprKind::IncDec { target, .. }
                if !self.restarts(target)
                    && !value
                    && !self.parameterized(target)
                    && !self.dead.contains(&(self.file, target.pos))
                    && !unboxes(e) =>
            {
                self.target(target)
            }
            ExprKind::Lambda(l) => {
                let enclosing = std::mem::replace(&mut self.in_lambda, true);
                l.body.stmts.iter().for_each(|s| match &s.kind {
                    StmtKind::Expr(e) if l.expression => self.expr(e, true),
                    _ => self.stmt(s),
                });
                self.in_lambda = enclosing;
                return;
            }
            ExprKind::Let { stmts, expr } => {
                stmts.iter().for_each(|s| self.stmt(s));
                self.expr(expr, value);
                return;
            }
            ExprKind::Switch(sw) => {
                self.expr(&sw.selector, true);
                for c in &sw.cases {
                    if let Some(g) = &c.guard {
                        self.expr(g, true);
                    }
                    c.stmts.iter().for_each(|s| self.stmt(s));
                }
                return;
            }
            _ => {}
        }
        let mut children: Vec<&Expr> = Vec::new();
        e.for_each_child(&mut |c| children.push(c));
        for c in children {
            self.expr(c, true);
        }
    }
}
