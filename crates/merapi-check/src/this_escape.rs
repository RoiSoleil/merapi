use merapi_diag::Diagnostic;
use merapi_model::{ClassId, Flags, Model, Nesting, Type};
use merapi_span::{Span, Symbol, TextRange, TextSize};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::enter::{NestKind, Sources};
use crate::generics::TypeOps;
use crate::ir::*;
use crate::lint_messages as lm;
use crate::types::Types;
use merapi_syntax::ast::AstNode;

const DIRECT: u8 = 1;
const OUTER: u8 = 2;
const INDIRECT: u8 = 4;

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
enum Kind {
    This,
    Outer,
    Expr(i32),
    Return,
    Yield,
    Var(u32),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
struct Ref {
    kind: Kind,
    tsym: Option<ClassId>,
    ind: u8,
}

impl Ref {
    fn with(self, kind: Kind) -> Ref {
        Ref { kind, ..self }
    }

    fn to_outer(self, tsym: Option<ClassId>) -> Option<Ref> {
        (self.ind & DIRECT != 0).then_some(Ref {
            kind: Kind::This,
            tsym,
            ind: (self.ind & !(DIRECT | INDIRECT)) | OUTER,
        })
    }

    fn to_indirect(self, tsym: Option<ClassId>) -> Option<Ref> {
        (self.ind & (DIRECT | INDIRECT) != 0).then_some(Ref {
            kind: self.kind,
            tsym,
            ind: (self.ind & !(DIRECT | OUTER)) | INDIRECT,
        })
    }

    fn to_direct(self, tsym: Option<ClassId>) -> Option<Ref> {
        (self.ind & INDIRECT != 0).then_some(Ref {
            kind: self.kind,
            tsym,
            ind: (self.ind & !OUTER) | DIRECT,
        })
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
struct RefSet(FxHashSet<Ref>);

impl RefSet {
    fn add(&mut self, r: Ref) {
        self.0.insert(r);
    }

    fn find(&self, pred: impl Fn(&Ref) -> bool) -> Vec<Ref> {
        self.0.iter().copied().filter(|r| pred(r)).collect()
    }

    fn remove(&mut self, pred: impl Fn(&Ref) -> bool) -> Vec<Ref> {
        let out = self.find(&pred);
        self.0.retain(|r| !pred(r));
        out
    }

    fn this_refs(&self) -> Vec<Ref> {
        self.find(|r| r.kind == Kind::This)
    }

    fn remove_exprs(&mut self, depth: i32) -> Vec<Ref> {
        self.remove(|r| r.kind == Kind::Expr(depth))
    }

    fn discard_exprs(&mut self, depth: i32) -> bool {
        let before = self.0.len();
        self.0.retain(|r| r.kind != Kind::Expr(depth));
        self.0.len() != before
    }

    fn replace_exprs(&mut self, depth: i32, kind: Kind) {
        for r in self.remove_exprs(depth) {
            self.add(r.with(kind));
        }
    }

    fn sorted(&self) -> Vec<Ref> {
        let mut v: Vec<Ref> = self.0.iter().copied().collect();
        v.sort();
        v
    }
}

struct MInfo {
    unit: usize,
    method: usize,
    ctor: bool,
    analyzable: bool,
    invokable: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Origin {
    Ctor(usize),
    Init(usize, usize),
}

#[derive(Clone, Copy)]
struct Frame {
    method: usize,
    init: Option<(usize, usize)>,
    site: TextSize,
    suppressible: bool,
}

struct Warning {
    stack: Vec<Frame>,
    origin: Origin,
}

impl Warning {
    fn redundant_with(&self, that: &Warning) -> bool {
        let Some(extra) = self.stack.len().checked_sub(that.stack.len()) else {
            return false;
        };
        (0..that.stack.len()).all(|i| self.stack[extra + i].site == that.stack[i].site)
    }

    fn compare(&self, other: &Warning) -> std::cmp::Ordering {
        let mut a = self.stack.iter().rev();
        let mut b = other.stack.iter().rev();
        loop {
            match (a.next(), b.next()) {
                (None, None) => return std::cmp::Ordering::Equal,
                (None, Some(_)) => return std::cmp::Ordering::Less,
                (Some(_), None) => return std::cmp::Ordering::Greater,
                (Some(x), Some(y)) => {
                    let c = x.site.cmp(&y.site);
                    if c != std::cmp::Ordering::Equal {
                        return c;
                    }
                }
            }
        }
    }
}

struct Analyzer<'a> {
    model: &'a Model,
    types: &'a Types<'a>,
    sources: &'a Sources,
    units: &'a [ClassUnit],
    methods: Vec<MInfo>,
    by_key: FxHashMap<(ClassId, Symbol, Symbol), usize>,
    non_public_outers: FxHashSet<ClassId>,
    object: Option<ClassId>,
    target: usize,
    current: usize,
    warnings: Vec<Warning>,
    stack: Vec<Frame>,
    invocations: FxHashSet<(usize, Vec<Ref>)>,
    depth: i32,
    refs: RefSet,
    legacy: bool,
    pending: Option<Vec<Frame>>,
    ranges: Vec<(TextRange, crate::lint::LintSet)>,
}

fn tsym(ty: &Type) -> Option<ClassId> {
    match ty {
        Type::Class(c) => Some(c.class),
        _ => None,
    }
}

fn param_count(descriptor: &str) -> usize {
    let mut chars = descriptor.chars().skip(1).peekable();
    let mut count = 0;
    while let Some(c) = chars.next() {
        match c {
            ')' => break,
            '[' => continue,
            'L' => {
                for c in chars.by_ref() {
                    if c == ';' {
                        break;
                    }
                }
                count += 1;
            }
            _ => count += 1,
        }
    }
    count
}

fn exported_packages(model: &Model, sources: &Sources, class: ClassId) -> Option<Vec<Symbol>> {
    let module = model.class_module(class);
    crate::modules::effective_module_info(model, sources, module)
        .map(|info| info.exports.iter().map(|e| e.package).collect())
}

impl<'a> Analyzer<'a> {
    fn new(types: &'a Types<'a>, sources: &'a Sources, units: &'a [ClassUnit]) -> Analyzer<'a> {
        let model = types.model;
        Analyzer {
            model,
            types,
            sources,
            units,
            methods: Vec::new(),
            by_key: FxHashMap::default(),
            non_public_outers: FxHashSet::default(),
            object: model.find("java/lang/Object"),
            target: 0,
            current: 0,
            warnings: Vec::new(),
            stack: Vec::new(),
            invocations: FxHashSet::default(),
            depth: -1,
            refs: RefSet::default(),
            legacy: sources.options.javac < 23,
            pending: None,
            ranges: units
                .first()
                .and_then(|u| sources.class_index(u.class))
                .map(|i| &sources.files[sources.classes()[i].file])
                .map(|f| crate::lint::suppression_ranges(&f.green))
                .unwrap_or_default(),
        }
    }

    fn suppressed(&self, pos: TextSize) -> bool {
        let bit = const { crate::lint::category_bit("this-escape") };
        self.ranges
            .iter()
            .any(|(range, set)| set & bit != 0 && (range.start() == pos || range.contains(pos)))
    }

    fn source_index(&self, class: ClassId) -> Option<usize> {
        self.sources.class_index(class)
    }

    fn lexical_chain(&self, class: ClassId) -> Vec<usize> {
        let mut out = Vec::new();
        let mut cur = self.source_index(class);
        while let Some(i) = cur {
            if out.len() > 64 {
                break;
            }
            out.push(i);
            cur = self.sources.classes()[i].outer;
        }
        out
    }

    fn class_flags(&self, class: ClassId) -> Flags {
        self.model
            .complete(class)
            .map(|i| i.flags)
            .unwrap_or(Flags(0))
    }

    fn enclosed_by(&self, class: ClassId, outer: ClassId) -> bool {
        self.lexical_chain(class)
            .iter()
            .any(|&i| self.sources.classes()[i].id == outer)
    }

    fn enclosing_class(&self, class: ClassId) -> Option<ClassId> {
        if let Some(i) = self.source_index(class) {
            return self.sources.classes()[i]
                .outer
                .map(|o| self.sources.classes()[o].id);
        }
        match self.model.complete(class).ok()?.nesting {
            Nesting::Member { outer } => Some(outer),
            Nesting::Local { enclosing } | Nesting::Anonymous { enclosing } => Some(enclosing),
            Nesting::TopLevel => None,
        }
    }

    fn has_outer_instance(&self, class: ClassId) -> bool {
        let Some(i) = self.source_index(class) else {
            return false;
        };
        let c = &self.sources.classes()[i];
        match c.kind {
            NestKind::Top => false,
            NestKind::Member => {
                let flags = self.class_flags(class);
                !flags.contains(Flags::STATIC)
                    && !flags.contains(Flags::INTERFACE)
                    && !flags.contains(Flags::ENUM)
                    && !flags.contains(Flags::RECORD)
            }
            NestKind::Local | NestKind::Anonymous => !c.static_ctx,
        }
    }

    fn collect(&mut self) {
        let first = &self.units[0];
        let exported = exported_packages(self.model, self.sources, first.class);
        for (ui, unit) in self.units.iter().enumerate() {
            let chain = self.lexical_chain(unit.class);
            let non_public_outer = chain.iter().any(|&i| {
                let c = &self.sources.classes()[i];
                c.kind == NestKind::Anonymous || !self.class_flags(c.id).contains(Flags::PUBLIC)
            });
            if non_public_outer {
                self.non_public_outers.insert(unit.class);
            }
            let flags = self.class_flags(unit.class);
            let local = chain.iter().any(|&i| {
                matches!(
                    self.sources.classes()[i].kind,
                    NestKind::Local | NestKind::Anonymous
                )
            });
            let package_exported = exported.as_ref().is_none_or(|pkgs| {
                let name = self.model.class_name(unit.class);
                let package = name.as_str().rsplit_once('/').map_or("", |(p, _)| p);
                pkgs.iter().any(|p| p.as_str() == package)
            });
            let extendable = !flags.contains(Flags::FINAL)
                && flags.contains(Flags::PUBLIC)
                && package_exported
                && !flags.contains(Flags::SEALED)
                && !local
                && !non_public_outer;
            for (mi, m) in unit.methods.iter().enumerate() {
                let ctor = matches!(m.kind, MethodKind::Constructor { .. });
                if !ctor
                    && m.flags
                        .intersects(Flags(Flags::SYNTHETIC.0 | Flags::BRIDGE.0))
                {
                    continue;
                }
                let non_private = m
                    .flags
                    .intersects(Flags(Flags::PUBLIC.0 | Flags::PROTECTED.0));
                let finalish = m
                    .flags
                    .intersects(Flags(Flags::STATIC.0 | Flags::PRIVATE.0 | Flags::FINAL.0));
                self.by_key
                    .insert((unit.class, m.name, m.descriptor), self.methods.len());
                self.methods.push(MInfo {
                    unit: ui,
                    method: mi,
                    ctor,
                    analyzable: extendable && ctor && non_private,
                    invokable: !extendable || ctor || finalish,
                });
            }
        }
    }

    fn method(&self, m: usize) -> &'a MethodUnit {
        let info = &self.methods[m];
        &self.units[info.unit].methods[info.method]
    }

    fn lookup(&self, member: &MemberRef) -> Option<usize> {
        let mut queue = vec![member.owner];
        let mut seen = FxHashSet::default();
        while let Some(c) = queue.pop() {
            if !seen.insert(c) || seen.len() > 256 {
                continue;
            }
            if let Some(&m) = self.by_key.get(&(c, member.name, member.descriptor)) {
                return Some(m);
            }
            if member.name.as_str() == "<init>" {
                return None;
            }
            let Ok(info) = self.model.complete(c) else {
                continue;
            };
            for i in info.interfaces.iter().rev() {
                if let Some(id) = i.class_id() {
                    queue.push(id);
                }
            }
            if let Some(s) = info.superclass_id() {
                queue.push(s);
            }
        }
        None
    }

    fn object_final(&self, member: &MemberRef) -> bool {
        let Some(object) = self.object else {
            return false;
        };
        self.model.complete(object).is_ok_and(|info| {
            info.methods.iter().any(|m| {
                m.name == member.name
                    && m.descriptor == member.descriptor
                    && m.flags.contains(Flags::FINAL)
            })
        })
    }

    fn is_target(&self, m: usize, member: &MemberRef, receiver: Option<ClassId>) -> bool {
        let info = &self.methods[m];
        let unit = &self.units[info.unit];
        let decl = self.method(m);
        decl.name == member.name
            && Some(unit.class) == receiver
            && !info.ctor
            && !decl.flags.contains(Flags::STATIC)
            && (decl.descriptor == member.descriptor || self.overrides(unit, decl, member))
    }

    fn overrides(&self, unit: &ClassUnit, decl: &MethodUnit, member: &MemberRef) -> bool {
        let Some((owner, params)) = self.declaration(member) else {
            return false;
        };
        let site = self.types.this_type(unit.class);
        let erased = |t: &Type| t.erasure(self.model);
        decl.params.len() == params.len()
            && decl.params.iter().zip(&params).all(|(local, param)| {
                let own = &decl.locals[local.index()].ty;
                erased(own) == erased(&self.types.member_type(&site, owner, param))
            })
    }

    fn declaration(&self, member: &MemberRef) -> Option<(ClassId, Vec<Type>)> {
        let mut queue = vec![member.owner];
        let mut seen = FxHashSet::default();
        while let Some(class) = queue.pop() {
            if !seen.insert(class) || seen.len() > 256 {
                continue;
            }
            let Ok(info) = self.model.complete(class) else {
                continue;
            };
            let declared = info
                .methods
                .iter()
                .find(|m| m.name == member.name && m.descriptor == member.descriptor);
            if let Some(m) = declared {
                return Some((class, m.params.to_vec()));
            }
            queue.extend(info.interfaces.iter().rev().filter_map(Type::class_id));
            queue.extend(info.superclass_id());
        }
        None
    }

    fn inherited_by_outer(&self, receiver: &Expr, method: &MemberRef, class: ClassId) -> bool {
        if !matches!(receiver.kind, ExprKind::OuterThis { .. }) || method.name.as_str() == "<init>"
        {
            return false;
        }
        let Some(index) = self.source_index(class) else {
            return false;
        };
        let file = &self.sources.files[self.sources.classes()[index].file];
        let root = merapi_syntax::SyntaxNode::new_root(file.green.clone());
        let token = root.token_at_offset(receiver.pos).right_biased();
        token.is_some_and(|t| t.kind() != merapi_syntax::SyntaxKind::DOT)
            && self
                .declaration(method)
                .is_some_and(|(owner, _)| !self.enclosed_by(class, owner))
    }

    fn triggers(&self, r: &Ref) -> bool {
        r.tsym.is_none_or(|c| !self.non_public_outers.contains(&c)) || r.ind & !OUTER != 0
    }

    fn argument_pos(&self, pos: TextSize) -> TextSize {
        let unit = self.methods[self.current].unit;
        let Some(index) = self.source_index(self.units[unit].class) else {
            return pos;
        };
        let file = &self.sources.files[self.sources.classes()[index].file];
        let root = merapi_syntax::SyntaxNode::new_root(file.green.clone());
        let Some(token) = root.token_at_offset(pos).right_biased() else {
            return pos;
        };
        let mut out = pos;
        for parent in token.parent_ancestors() {
            if matches!(
                parent.kind(),
                merapi_syntax::SyntaxKind::ARG_LIST | merapi_syntax::SyntaxKind::ARRAY_INITIALIZER
            ) {
                break;
            }
            if merapi_syntax::ast::Expr::can_cast(parent.kind()) {
                let qualified_this = merapi_syntax::ast::ThisExpr::cast(parent.clone())
                    .filter(|t| t.qualifier().is_some())
                    .and_then(|t| {
                        t.syntax()
                            .children_with_tokens()
                            .find_map(|e| e.into_token())
                            .filter(|tok| tok.kind() == merapi_syntax::SyntaxKind::DOT)
                    })
                    .map(|dot| dot.text_range().start());
                out = qualified_this.unwrap_or_else(|| parent.text_range().start());
            }
        }
        out
    }

    fn leak_at(&mut self, pos: TextSize) {
        if self.legacy {
            if self.pending.is_none() {
                let mut stack = self.stack.clone();
                stack.push(self.frame(None, pos));
                self.pending = Some(stack);
            }
            return;
        }
        let mut stack = self.stack.clone();
        stack.push(self.frame(None, pos));
        let origin = stack
            .iter()
            .find_map(|f| f.init.map(|(u, i)| Origin::Init(u, i)))
            .unwrap_or(Origin::Ctor(stack[0].method));
        self.warnings.push(Warning { stack, origin });
    }

    fn frame(&self, init: Option<(usize, usize)>, site: TextSize) -> Frame {
        let info = &self.methods[self.current];
        Frame {
            method: self.current,
            init,
            site,
            suppressible: init.is_some() || (info.ctor && info.unit == self.target),
        }
    }

    fn scoped(&mut self, promote: bool, f: impl FnOnce(&mut Self)) {
        self.depth += 1;
        f(self);
        if promote {
            let depth = self.depth;
            for r in self.refs.remove_exprs(depth) {
                self.refs.add(r.with(Kind::Expr(depth - 1)));
            }
        }
        let depth = self.depth;
        self.refs.discard_exprs(depth);
        self.depth -= 1;
    }

    fn looped(&mut self, mut f: impl FnMut(&mut Self)) {
        self.scoped(false, |a| {
            for _ in 0..10_000 {
                let prev = a.refs.clone();
                f(a);
                if a.refs == prev {
                    break;
                }
            }
        });
    }

    fn deferred(&mut self, f: impl FnOnce(&mut Self)) {
        if self.legacy {
            let pending = self.pending.take();
            let prev = self.refs.clone();
            f(self);
            let leaks = self.pending.is_some();
            self.refs = prev;
            self.pending = pending;
            if leaks {
                self.refs.add(Ref {
                    kind: Kind::Expr(self.depth),
                    tsym: None,
                    ind: INDIRECT,
                });
            }
            return;
        }
        let count = self.warnings.len();
        let prev = self.refs.clone();
        f(self);
        let mut leaks = self.warnings.len() > count;
        let depth = self.depth;
        leaks |= self.refs.discard_exprs(depth);
        self.refs = prev;
        self.warnings.truncate(count);
        if leaks {
            self.refs.add(Ref {
                kind: Kind::Expr(self.depth),
                tsym: self.object,
                ind: INDIRECT,
            });
        }
    }

    fn block(&mut self, b: &Block) {
        self.scoped(false, |a| {
            for s in &b.stmts {
                a.stmt(s);
            }
        });
    }

    fn discard(&mut self) -> bool {
        let depth = self.depth;
        self.refs.discard_exprs(depth)
    }

    fn take(&mut self) -> Vec<Ref> {
        let depth = self.depth;
        self.refs.remove_exprs(depth)
    }

    fn push_exprs(&mut self, refs: impl IntoIterator<Item = Ref>) {
        let depth = self.depth;
        for r in refs {
            self.refs.add(r.with(Kind::Expr(depth)));
        }
    }

    fn bind_var(&mut self, local: LocalId) {
        let depth = self.depth;
        self.refs.replace_exprs(depth, Kind::Var(local.0));
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Expr(e) => {
                self.expr(e);
                self.discard();
            }
            StmtKind::Local { local, init } => {
                if let Some(e) = init {
                    self.expr(e);
                }
                self.bind_var(*local);
            }
            StmtKind::Block(b) => self.block(b),
            StmtKind::If {
                cond,
                then,
                otherwise,
            } => {
                self.expr(cond);
                self.discard();
                self.stmt(then);
                if let Some(o) = otherwise {
                    self.stmt(o);
                }
            }
            StmtKind::While { cond, body, .. } => self.looped(|a| {
                a.expr(cond);
                a.stmt(body);
            }),
            StmtKind::DoWhile { body, cond, .. } => self.looped(|a| {
                a.stmt(body);
                a.expr(cond);
            }),
            StmtKind::For {
                init,
                cond,
                update,
                body,
                ..
            } if self.iterable_foreach(init, cond.as_ref(), update, body) => {}
            StmtKind::For {
                init,
                cond,
                update,
                body,
                ..
            } => self.looped(|a| {
                for s in init {
                    a.stmt(s);
                }
                if let Some(c) = cond {
                    a.expr(c);
                }
                for s in update {
                    a.stmt(s);
                }
                a.stmt(body);
            }),
            StmtKind::ForEachArray {
                var, array, body, ..
            } => {
                let element = match &array.ty {
                    Type::Array(e) => tsym(e),
                    _ => None,
                };
                if self.legacy {
                    self.looped(|a| {
                        a.expr(array);
                        a.discard();
                        a.stmt(body);
                    });
                    return;
                }
                self.looped(|a| {
                    a.expr(array);
                    let refs: Vec<Ref> = a
                        .take()
                        .into_iter()
                        .filter_map(|r| r.to_indirect(element))
                        .collect();
                    for r in refs {
                        a.refs.add(r.with(Kind::Var(var.0)));
                    }
                    a.stmt(body);
                });
            }
            StmtKind::Labeled { body, .. } => self.stmt(body),
            StmtKind::Break(_) | StmtKind::Continue(_) | StmtKind::Empty => {}
            StmtKind::Yield { value, .. } => {
                self.expr(value);
                let depth = self.depth;
                self.refs.replace_exprs(depth, Kind::Yield);
            }
            StmtKind::Return(e) => {
                if let Some(e) = e {
                    self.expr(e);
                }
                let depth = self.depth;
                self.refs.replace_exprs(depth, Kind::Return);
            }
            StmtKind::Throw(e) => {
                self.expr(e);
                if self.discard() {
                    self.leak_at(s.pos);
                }
            }
            StmtKind::Try(t) => {
                for r in &t.resources {
                    self.expr(&r.init);
                    if r.declared {
                        self.bind_var(r.var);
                    }
                }
                self.block(&t.body);
                for c in &t.catches {
                    self.block(&c.body);
                }
                if let Some(f) = &t.finalizer {
                    self.block(f);
                }
            }
            StmtKind::Switch(sw) => self.scoped(false, |a| {
                a.expr(&sw.selector);
                a.discard();
                for c in &sw.cases {
                    for s in &c.stmts {
                        a.stmt(s);
                    }
                }
            }),
            StmtKind::Synchronized { lock, body, .. } => {
                self.expr(lock);
                self.discard();
                self.block(body);
            }
            StmtKind::Assert { cond, detail, .. } => {
                self.expr(cond);
                self.discard();
                if let Some(d) = detail {
                    self.expr(d);
                }
                self.discard();
            }
            StmtKind::LocalClass { .. } => {}
            StmtKind::PatternCatch { body, .. } => {
                for s in &body.stmts {
                    self.stmt(s);
                }
            }
        }
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Const
            | ExprKind::Null
            | ExprKind::ClassLit(_)
            | ExprKind::AssertionsDisabled
            | ExprKind::StaticField { .. }
            | ExprKind::Captured { .. }
            | ExprKind::NewArray { .. }
            | ExprKind::Error => {}
            ExprKind::Local(id) => {
                let found = self.refs.find(|r| r.kind == Kind::Var(id.0));
                self.push_exprs(found);
            }
            ExprKind::This => {
                let found = self.refs.this_refs();
                self.push_exprs(found);
            }
            ExprKind::OuterThis { .. } if self.legacy => {
                let found = self.refs.find(|r| r.kind == Kind::Outer);
                self.push_exprs(found);
            }
            ExprKind::OuterThis { class } => self.outer_this(*class),
            ExprKind::Field { receiver, .. } | ExprKind::ArrayLength(receiver) => {
                self.expr(receiver);
                self.discard();
            }
            ExprKind::ArrayElement { array, index } if self.legacy => {
                self.expr(array);
                let indirect = self.take().iter().any(|r| r.ind == INDIRECT);
                self.expr(index);
                self.discard();
                if indirect {
                    let depth = self.depth;
                    for ind in [DIRECT, INDIRECT] {
                        self.refs.add(Ref {
                            kind: Kind::Expr(depth),
                            tsym: None,
                            ind,
                        });
                    }
                }
            }
            ExprKind::ArrayElement { array, index } => {
                self.expr(index);
                self.discard();
                self.expr(array);
                let t = tsym(&e.ty);
                let refs: Vec<Ref> = self
                    .take()
                    .into_iter()
                    .filter_map(|r| r.to_direct(t))
                    .collect();
                for r in refs {
                    self.refs.add(r);
                }
            }
            ExprKind::Invoke {
                kind,
                receiver,
                method,
                args,
                ..
            } => self.apply(e.pos, *kind, receiver.as_deref(), method, args),
            ExprKind::New {
                class, ctor, args, ..
            } => self.new_class(e.pos, *class, ctor, args),
            ExprKind::ArrayLiteral { elements } if self.legacy => {
                let mut any = false;
                for el in elements {
                    self.expr(el);
                    any |= self.discard();
                }
                if any {
                    let depth = self.depth;
                    self.refs.add(Ref {
                        kind: Kind::Expr(depth),
                        tsym: None,
                        ind: INDIRECT,
                    });
                }
            }
            ExprKind::ArrayLiteral { elements } => {
                let t = tsym(&e.ty);
                let mut combined = Vec::new();
                for el in elements {
                    self.expr(el);
                    combined.extend(self.take().into_iter().filter_map(|r| r.to_indirect(t)));
                }
                for r in combined {
                    self.refs.add(r);
                }
            }
            ExprKind::Unary { operand: a, .. }
            | ExprKind::Not(a)
            | ExprKind::IncDec { target: a, .. }
            | ExprKind::InstanceOf { expr: a, .. }
            | ExprKind::PatternTest { expr: a, .. } => {
                self.expr(a);
                self.discard();
            }
            ExprKind::Binary { lhs, rhs, .. }
            | ExprKind::RefCompare { lhs, rhs, .. }
            | ExprKind::CondAnd(lhs, rhs)
            | ExprKind::CondOr(lhs, rhs)
            | ExprKind::CompoundAssign {
                target: lhs,
                value: rhs,
                ..
            } => {
                self.expr(lhs);
                self.discard();
                self.expr(rhs);
                self.discard();
            }
            ExprKind::StringConcat(parts) => {
                for p in parts {
                    self.expr(p);
                    self.discard();
                }
            }
            ExprKind::Conditional {
                cond,
                then,
                otherwise,
                ..
            } => {
                self.expr(cond);
                self.discard();
                self.expr(then);
                let mut combined = self.take();
                self.expr(otherwise);
                combined.extend(self.take());
                for r in combined {
                    self.refs.add(r);
                }
            }
            ExprKind::CheckCast(inner) if self.legacy => self.expr(inner),
            ExprKind::CheckCast(inner) => {
                self.expr(inner);
                let t = tsym(&inner.ty);
                for r in self.take() {
                    self.refs.add(Ref { tsym: t, ..r });
                }
            }
            ExprKind::Convert { expr: a, .. }
            | ExprKind::Box { expr: a, .. }
            | ExprKind::Unbox { expr: a, .. }
            | ExprKind::NullCheck(a)
            | ExprKind::SelectorCheck(a)
            | ExprKind::Guarded(a) => self.expr(a),
            ExprKind::Seq { first, then } => {
                self.expr(first);
                self.discard();
                self.expr(then);
            }
            ExprKind::Assign { target, value } => {
                self.expr(target);
                self.discard();
                self.expr(value);
                match target.kind {
                    ExprKind::Local(id) => self.bind_var(id),
                    _ => {
                        self.discard();
                    }
                }
            }
            ExprKind::Lambda(l) => self.lambda(l),
            ExprKind::MethodRef(m) => self.reference(e.pos, m),
            ExprKind::Indy(i) => {
                for a in &i.args {
                    self.expr(a);
                    self.discard();
                }
            }
            ExprKind::Bootstrap(b) => {
                for a in &b.args {
                    self.expr(a);
                    self.discard();
                }
            }
            ExprKind::Switch(sw) => self.scoped(true, |a| {
                a.expr(&sw.selector);
                a.discard();
                let mut combined = Vec::new();
                for c in &sw.cases {
                    for s in &c.stmts {
                        a.stmt(s);
                    }
                    let depth = a.depth;
                    combined.extend(
                        a.refs
                            .remove(|r| r.kind == Kind::Yield)
                            .into_iter()
                            .map(|r| r.with(Kind::Expr(depth))),
                    );
                    combined.extend(a.take());
                }
                for r in combined {
                    a.refs.add(r);
                }
            }),
            ExprKind::Let { stmts, expr } => self.scoped(true, |a| {
                for s in stmts {
                    a.stmt(s);
                }
                a.expr(expr);
            }),
        }
    }

    fn outer_this(&mut self, requested: ClassId) {
        let current_unit = self.methods[self.current].unit;
        let current_class = self.units[current_unit].class;
        if self.enclosing_class(current_class) != Some(requested) {
            return;
        }
        let depth = self.depth;
        for r in self.refs.this_refs() {
            if r.ind & OUTER == 0 {
                continue;
            }
            let Some(outer) = r.tsym.and_then(|c| self.enclosing_class(c)) else {
                continue;
            };
            self.refs.add(Ref {
                kind: Kind::Expr(depth),
                tsym: Some(outer),
                ind: (r.ind & !(OUTER | INDIRECT)) | DIRECT,
            });
        }
    }

    fn lambda(&mut self, l: &Lambda) {
        if self.legacy {
            self.deferred(|a| {
                a.scoped(false, |a| {
                    if l.expression
                        && let [only] = l.body.stmts.as_slice()
                        && let StmtKind::Return(Some(e)) | StmtKind::Expr(e) = &only.kind
                    {
                        a.expr(e);
                    } else {
                        a.block(&l.body);
                    }
                    a.discard();
                })
            });
            return;
        }
        self.deferred(|a| {
            a.scoped(true, |a| {
                if l.expression
                    && let [only] = l.body.stmts.as_slice()
                    && let StmtKind::Return(Some(e)) | StmtKind::Expr(e) = &only.kind
                {
                    a.expr(e);
                } else {
                    a.block(&l.body);
                }
            })
        });
    }

    fn reference(&mut self, pos: TextSize, m: &MethodRef) {
        if let Some(r) = &m.receiver {
            self.expr(r);
        }
        let receivers: Vec<Ref> = match m.kind {
            RefKind::Bound => self
                .take()
                .into_iter()
                .map(|r| r.with(Kind::This))
                .collect(),
            _ => {
                self.discard();
                return;
            }
        };
        let method = m.method;
        self.deferred(|a| a.invoke(pos, &method, &[], receivers, false));
    }

    fn apply(
        &mut self,
        pos: TextSize,
        kind: InvokeKind,
        receiver: Option<&Expr>,
        method: &MemberRef,
        args: &[Expr],
    ) {
        let ctor_call = method.name.as_str() == "<init>";
        if let Some(r) = receiver {
            self.expr(r);
        } else if ctor_call {
            let found = self.refs.this_refs();
            self.push_exprs(found);
        }
        let receivers: Vec<Ref> = if kind == InvokeKind::Static {
            self.discard();
            Vec::new()
        } else {
            self.take()
                .into_iter()
                .map(|r| r.with(Kind::This))
                .collect()
        };
        let current_unit = self.methods[self.current].unit;
        let current_class = self.units[current_unit].class;
        let inherited = !self.legacy
            && !receivers.is_empty()
            && receiver.is_some_and(|r| self.inherited_by_outer(r, method, current_class));
        let receivers = if inherited { Vec::new() } else { receivers };
        if ctor_call && method.owner != current_class {
            if self.legacy {
                return;
            }
            let unit = &self.units[current_unit];
            for (ii, init) in unit.initializers.iter().enumerate() {
                if init.is_static() {
                    continue;
                }
                self.initializer(pos, current_unit, ii, init, &receivers);
            }
            return;
        }
        let args = if ctor_call {
            let declared = match self.lookup(method) {
                Some(m) if self.methods[m].invokable => self.method(m).params.len(),
                _ => param_count(method.descriptor.as_str()),
            };
            let k = args.len().saturating_sub(declared);
            &args[k..]
        } else {
            args
        };
        self.invoke(pos, method, args, receivers, false);
    }

    fn initializer(
        &mut self,
        site: TextSize,
        unit: usize,
        index: usize,
        init: &Initializer,
        receivers: &[Ref],
    ) {
        let prev_refs = std::mem::take(&mut self.refs);
        let prev_depth = self.depth;
        self.depth = 0;
        self.stack.push(self.frame(Some((unit, index)), site));
        for r in receivers {
            self.refs.add(*r);
        }
        match init {
            Initializer::Field { value, .. } => {
                self.expr(value);
                self.discard();
            }
            Initializer::Block { body, .. } => self.block(body),
        }
        self.stack.pop();
        self.depth = prev_depth;
        self.refs = prev_refs;
    }

    fn invoke(
        &mut self,
        site: TextSize,
        method: &MemberRef,
        args: &[Expr],
        receivers: Vec<Ref>,
        is_new: bool,
    ) {
        let mut info = self.lookup(method);
        if self.legacy
            && let Some(m) = info
            && self.methods[m].ctor
            && self.suppressed(self.method(m).pos)
        {
            return;
        }
        if !is_new && self.object_final(method) {
            return;
        }
        if !self.legacy && info.is_none() && receivers.len() == 1 {
            let receiver = receivers[0].tsym;
            info = (0..self.methods.len()).find(|&m| self.is_target(m, method, receiver));
        }
        match info {
            Some(m) if self.methods[m].invokable => self.invoke_invokable(site, args, receivers, m),
            _ => self.invoke_unknown(site, args, receivers, is_new),
        }
    }

    fn invoke_invokable(&mut self, site: TextSize, args: &[Expr], receivers: Vec<Ref>, m: usize) {
        let decl = self.method(m);
        let mut param_refs = Vec::new();
        for (arg, param) in args.iter().zip(&decl.params) {
            self.expr(arg);
            param_refs.extend(self.take().into_iter().map(|r| r.with(Kind::Var(param.0))));
        }
        self.stack.push(self.frame(None, site));
        let prev_current = std::mem::replace(&mut self.current, m);
        let prev_refs = std::mem::take(&mut self.refs);
        let prev_depth = self.depth;
        self.depth = 0;
        for r in receivers.into_iter().chain(param_refs) {
            self.refs.add(r);
        }
        if !self.refs.0.is_empty() {
            let key = (m, self.refs.sorted());
            if self.invocations.insert(key.clone()) {
                if let Some(body) = &decl.body {
                    self.block(body);
                }
                self.invocations.remove(&key);
                if self.methods[m].ctor && !self.legacy {
                    for r in self.refs.remove(|r| r.kind == Kind::This) {
                        self.refs.add(r.with(Kind::Return));
                    }
                }
                let returned = self.refs.remove(|r| r.kind == Kind::Return);
                self.stack.pop();
                self.current = prev_current;
                self.depth = prev_depth;
                self.refs = prev_refs;
                self.push_exprs(returned);
                return;
            }
        }
        self.stack.pop();
        self.current = prev_current;
        self.depth = prev_depth;
        self.refs = prev_refs;
    }

    fn invoke_unknown<'e>(
        &mut self,
        site: TextSize,
        args: &'e [Expr],
        receivers: Vec<Ref>,
        is_new: bool,
    ) {
        let legacy = self.legacy;
        if receivers.iter().any(|r| legacy || self.triggers(r)) {
            self.leak_at(site);
        }
        let spread = |arg: &'e Expr| match &arg.kind {
            ExprKind::ArrayLiteral { elements } if arg.pos == site => elements.as_slice(),
            _ => std::slice::from_ref(arg),
        };
        for arg in args.iter().flat_map(spread) {
            self.expr(arg);
            let refs = self.take();
            if refs.iter().any(|r| legacy || self.triggers(r)) {
                let at = self.argument_pos(arg.pos);
                self.leak_at(at);
            }
        }
        if is_new && !legacy {
            self.push_exprs(receivers);
        }
    }

    fn new_class(&mut self, pos: TextSize, class: ClassId, ctor: &MemberRef, args: &[Expr]) {
        let target = self
            .by_key
            .get(&(ctor.owner, ctor.name, ctor.descriptor))
            .copied();
        let declared = match target {
            Some(m) if self.methods[m].invokable => self.method(m).params.len(),
            _ => param_count(ctor.descriptor.as_str()),
        };
        let k = args.len().saturating_sub(declared);
        let receivers: Vec<Ref> = match args.first() {
            Some(Expr {
                kind: ExprKind::NullCheck(q),
                ..
            }) if k > 0 && self.legacy => {
                self.expr(q);
                self.take()
                    .into_iter()
                    .map(|r| r.with(Kind::Outer))
                    .collect()
            }
            _ if self.legacy => {
                let current = self.units[self.methods[self.current].unit].class;
                if class != current && self.enclosed_by(class, current) {
                    self.refs
                        .this_refs()
                        .into_iter()
                        .map(|r| r.with(Kind::Outer))
                        .collect()
                } else {
                    Vec::new()
                }
            }
            Some(Expr {
                kind: ExprKind::NullCheck(q),
                ..
            }) if k > 0 => {
                self.expr(q);
                let t = tsym(&q.ty);
                self.take()
                    .into_iter()
                    .filter_map(|r| r.to_outer(t))
                    .collect()
            }
            _ => {
                let current = self.units[self.methods[self.current].unit].class;
                if class != current
                    && (k > 0 || self.has_outer_instance(class))
                    && self.enclosed_by(class, current)
                {
                    self.refs
                        .this_refs()
                        .into_iter()
                        .filter_map(|r| r.to_outer(Some(class)))
                        .collect()
                } else {
                    Vec::new()
                }
            }
        };
        let user = &args[k.min(args.len())..];
        match target {
            Some(m) if self.methods[m].invokable => self.invoke_invokable(pos, user, receivers, m),
            _ => self.invoke_unknown(pos, user, receivers, true),
        }
    }

    fn iterable_foreach(
        &mut self,
        init: &[Stmt],
        cond: Option<&Expr>,
        update: &[Stmt],
        body: &Stmt,
    ) -> bool {
        let [
            Stmt {
                kind:
                    StmtKind::Local {
                        local: temp,
                        init: Some(start),
                    },
                ..
            },
        ] = init
        else {
            return false;
        };
        let ExprKind::Invoke {
            receiver: Some(iterable),
            method: iterator,
            ..
        } = &start.kind
        else {
            return false;
        };
        let Some(Expr {
            kind:
                ExprKind::Invoke {
                    receiver: Some(has_next_recv),
                    method: has_next,
                    ..
                },
            ..
        }) = cond
        else {
            return false;
        };
        let StmtKind::Block(b) = &body.kind else {
            return false;
        };
        let [
            Stmt {
                kind:
                    StmtKind::Local {
                        local: var,
                        init: Some(value),
                    },
                ..
            },
            rest,
        ] = b.stmts.as_slice()
        else {
            return false;
        };
        let mut next = value;
        while let ExprKind::CheckCast(e)
        | ExprKind::Unbox { expr: e, .. }
        | ExprKind::Box { expr: e, .. }
        | ExprKind::Convert { expr: e, .. } = &next.kind
        {
            next = e;
        }
        let ExprKind::Invoke { method: next_m, .. } = &next.kind else {
            return false;
        };
        if !update.is_empty()
            || iterator.name.as_str() != "iterator"
            || has_next.name.as_str() != "hasNext"
            || next_m.name.as_str() != "next"
            || !matches!(has_next_recv.kind, ExprKind::Local(l) if l == *temp)
        {
            return false;
        }
        let site = iterable.pos;
        let (iterator, has_next, next_m, var) = (*iterator, *has_next, *next_m, *var);
        if self.legacy {
            self.looped(|a| {
                a.expr(iterable);
                a.discard();
                a.stmt(rest);
            });
            return true;
        }
        self.looped(|a| {
            a.expr(iterable);
            let receivers: Vec<Ref> = a.take().into_iter().map(|r| r.with(Kind::This)).collect();
            a.invoke(site, &iterator, &[], receivers, false);
            let receivers: Vec<Ref> = a.take().into_iter().map(|r| r.with(Kind::This)).collect();
            a.invoke(site, &has_next, &[], receivers.clone(), false);
            a.discard();
            a.invoke(site, &next_m, &[], receivers, false);
            a.bind_var(var);
            a.stmt(rest);
        });
        true
    }

    fn start(&mut self, m: usize) {
        let info = &self.methods[m];
        self.target = info.unit;
        self.current = m;
        self.depth = -1;
        self.refs = RefSet::default();
        self.refs.add(Ref {
            kind: Kind::This,
            tsym: (!self.legacy).then_some(self.units[info.unit].class),
            ind: DIRECT,
        });
    }

    fn analyze(&mut self, m: usize) {
        self.start(m);
        let decl = self.method(m);
        self.scoped(false, |a| {
            if let Some(body) = &decl.body {
                a.block(body);
            }
        });
        self.refs = RefSet::default();
    }

    fn copy_pending(&mut self) -> bool {
        match self.pending.take() {
            Some(stack) => {
                let origin = Origin::Ctor(stack[0].method);
                self.warnings.push(Warning { stack, origin });
                true
            }
            None => false,
        }
    }

    fn analyze_legacy(&mut self) {
        let mut classes: Vec<(usize, usize)> = Vec::new();
        for m in 0..self.methods.len() {
            let info = &self.methods[m];
            if info.analyzable
                && !self.suppressed(self.method(m).pos)
                && !classes.iter().any(|(u, _)| *u == info.unit)
            {
                classes.push((info.unit, m));
            }
        }
        for &(unit, ctor) in &classes {
            let units = self.units;
            for init in units[unit].initializers.iter() {
                if init.is_static() {
                    continue;
                }
                self.start(ctor);
                self.scoped(false, |a| match init {
                    Initializer::Field { value, pos, .. } => {
                        if !a.suppressed(*pos) {
                            a.expr(value);
                            a.discard();
                        }
                        a.copy_pending();
                    }
                    Initializer::Block { body, .. } => a.statements(&body.stmts),
                });
            }
        }
        for m in 0..self.methods.len() {
            if !self.methods[m].analyzable || self.suppressed(self.method(m).pos) {
                continue;
            }
            self.start(m);
            let decl = self.method(m);
            self.scoped(false, |a| {
                if let Some(body) = &decl.body {
                    a.statements(&body.stmts);
                }
            });
        }
        self.refs = RefSet::default();
    }

    fn statements(&mut self, stmts: &[Stmt]) {
        for s in stmts {
            self.stmt(s);
            if self.copy_pending() {
                break;
            }
        }
    }
}

pub fn this_escape(types: &Types<'_>, sources: &Sources, units: &[ClassUnit]) -> Vec<Diagnostic> {
    if units.is_empty() {
        return Vec::new();
    }
    let mut a = Analyzer::new(types, sources, units);
    a.collect();
    let mut warnings = if a.legacy {
        a.analyze_legacy();
        std::mem::take(&mut a.warnings)
    } else {
        for m in 0..a.methods.len() {
            if a.methods[m].analyzable {
                a.analyze(m);
            }
        }
        let mut warnings = std::mem::take(&mut a.warnings);
        warnings.retain(|w| {
            !w.stack
                .iter()
                .rev()
                .any(|f| f.suppressible && a.suppressed(f.site))
        });
        for w in &mut warnings {
            if let Some(i) = w.stack.iter().position(|f| f.init.is_some()) {
                w.stack.drain(..=i);
            }
        }
        warnings
    };
    warnings.sort_by(|x, y| x.compare(y));
    let mut kept: Vec<Warning> = Vec::new();
    let mut previous: Option<usize> = None;
    for w in warnings {
        if let Some(p) = previous
            && w.redundant_with(&kept[p])
        {
            continue;
        }
        previous = Some(kept.len());
        kept.push(w);
    }
    if !a.legacy {
        let mut origins = FxHashSet::default();
        kept.retain(|w| origins.insert(w.origin));
    }
    let mut out = Vec::new();
    for w in kept {
        for (i, f) in w.stack.iter().enumerate() {
            let key = if i == 0 {
                lm::POSSIBLE_THIS_ESCAPE
            } else {
                lm::POSSIBLE_THIS_ESCAPE_LOCATION
            };
            let unit = &units[a.methods[f.method].unit];
            out.push(
                Diagnostic::warning(key)
                    .lint("this-escape")
                    .at(Span::new(unit.file, TextRange::empty(f.site))),
            );
        }
    }
    out
}
