use merapi_model::{ClassId, Flags, PrimitiveType, Type};
use merapi_span::{Symbol, TextSize};

use crate::ir::*;
use crate::types::Types;
use crate::walk::PartMut;

enum Ctx {
    Fence { prepend: Vec<LocalId> },
    Basic { declared: Vec<LocalId> },
}

const TYPE_TEST_LINES_SINCE: u32 = 28;
pub(crate) const TYPE_TEST_WITHOUT_VARIABLE_SINCE: u32 = 26;
const PRIMITIVE_PATTERNS_SINCE: u32 = 23;
const UNNAMED_VARIABLES_SINCE: u32 = 22;
const CONSTANT_TEMPORARIES_SINCE: u32 = 27;

struct Tp<'a, 't> {
    types: &'a Types<'t>,
    locals: &'a mut Vec<LocalVar>,
    ctx: Vec<Ctx>,
    index: u32,
    deconstructors: bool,
    major: u16,
    javac: u32,
    last_pos: TextSize,
    next_target: u32,
    lambdas: Vec<Vec<LocalId>>,
    dropped: Vec<ClassId>,
}

fn bool_ty() -> Type {
    Type::Primitive(PrimitiveType::Boolean)
}

fn int_ty() -> Type {
    Type::Primitive(PrimitiveType::Int)
}

fn take(e: &mut Expr) -> Expr {
    std::mem::replace(e, Expr::error(e.pos))
}

fn take_stmt(s: &mut Stmt) -> Stmt {
    std::mem::replace(
        s,
        Stmt {
            kind: StmtKind::Empty,
            pos: s.pos,
        },
    )
}

fn true_lit(pos: TextSize) -> Expr {
    Expr::constant(Const::Int(1), bool_ty(), pos)
}

fn exact_true(pos: TextSize) -> Expr {
    materialize(true_lit(pos))
}

fn captured_value(value: &Expr) -> bool {
    matches!(value.kind, ExprKind::Captured { .. }) && value.constant.is_none()
}

fn read_value(e: &mut Expr, local: LocalId, value: &Expr) {
    if matches!(e.kind, ExprKind::Local(id) if id == local) {
        let pos = e.pos;
        *e = value.clone();
        e.pos = pos;
        return;
    }
    if let ExprKind::Let { stmts, expr } = &mut e.kind {
        for s in stmts {
            crate::walk::stmt_exprs_mut(s, &mut |e| read_value(e, local, value));
        }
        read_value(expr, local, value);
        return;
    }
    e.for_each_child_mut(&mut |c| read_value(c, local, value));
}

fn read_constant(e: &mut Expr, local: LocalId, constant: &Const) {
    if matches!(e.kind, ExprKind::Local(id) if id == local) {
        *e = Expr::constant(constant.clone(), e.ty.clone(), e.pos);
        return;
    }
    if let ExprKind::Let { stmts, expr } = &mut e.kind {
        for s in stmts {
            crate::walk::stmt_exprs_mut(s, &mut |e| read_constant(e, local, constant));
        }
        read_constant(expr, local, constant);
        return;
    }
    e.for_each_child_mut(&mut |c| read_constant(c, local, constant));
}

pub(crate) fn materialize(e: Expr) -> Expr {
    let pos = e.pos;
    Expr::new(
        ExprKind::Convert {
            expr: Box::new(e),
            from: PrimitiveType::Boolean,
            to: PrimitiveType::Boolean,
        },
        bool_ty(),
        pos,
    )
}

fn not_null(value: Expr, pos: TextSize) -> Expr {
    Expr::new(
        ExprKind::RefCompare {
            equal: false,
            lhs: Box::new(value),
            rhs: Box::new(Expr::new(ExprKind::Null, Type::Null, pos)),
        },
        bool_ty(),
        pos,
    )
}

pub(crate) fn exact_conversion_invoke(
    owner: merapi_model::ClassId,
    value: Expr,
    src: merapi_model::PrimitiveType,
    dst: merapi_model::PrimitiveType,
    pos: TextSize,
) -> Option<Expr> {
    use merapi_model::PrimitiveType::*;
    let (method, arg_prim, descriptor) = match (src, dst) {
        (Byte | Short | Char | Int, Byte) => ("isIntToByteExact", Int, "(I)Z"),
        (Byte | Short | Char | Int, Short) => ("isIntToShortExact", Int, "(I)Z"),
        (Byte | Short | Char | Int, Char) => ("isIntToCharExact", Int, "(I)Z"),
        (Byte | Short | Char | Int, Float) => ("isIntToFloatExact", Int, "(I)Z"),
        (Long, Byte) => ("isLongToByteExact", Long, "(J)Z"),
        (Long, Short) => ("isLongToShortExact", Long, "(J)Z"),
        (Long, Char) => ("isLongToCharExact", Long, "(J)Z"),
        (Long, Int) => ("isLongToIntExact", Long, "(J)Z"),
        (Long, Float) => ("isLongToFloatExact", Long, "(J)Z"),
        (Long, Double) => ("isLongToDoubleExact", Long, "(J)Z"),
        (Float, Byte) => ("isFloatToByteExact", Float, "(F)Z"),
        (Float, Short) => ("isFloatToShortExact", Float, "(F)Z"),
        (Float, Char) => ("isFloatToCharExact", Float, "(F)Z"),
        (Float, Int) => ("isFloatToIntExact", Float, "(F)Z"),
        (Float, Long) => ("isFloatToLongExact", Float, "(F)Z"),
        (Double, Byte) => ("isDoubleToByteExact", Double, "(D)Z"),
        (Double, Short) => ("isDoubleToShortExact", Double, "(D)Z"),
        (Double, Char) => ("isDoubleToCharExact", Double, "(D)Z"),
        (Double, Int) => ("isDoubleToIntExact", Double, "(D)Z"),
        (Double, Long) => ("isDoubleToLongExact", Double, "(D)Z"),
        (Double, Float) => ("isDoubleToFloatExact", Double, "(D)Z"),
        _ => return None,
    };
    let arg = if src == arg_prim {
        value
    } else {
        Expr::new(
            ExprKind::Convert {
                expr: Box::new(value),
                from: src,
                to: arg_prim,
            },
            Type::Primitive(arg_prim),
            pos,
        )
    };
    Some(Expr::new(
        ExprKind::Invoke {
            kind: InvokeKind::Static,
            receiver: None,
            method: MemberRef {
                owner,
                name: merapi_span::Symbol::intern(method),
                descriptor: merapi_span::Symbol::intern(descriptor),
                owner_is_interface: false,
            },
            args: vec![arg],
            thrown: Box::new([]),
            param_types: Box::new([Type::Primitive(arg_prim)]),
        },
        bool_ty(),
        pos,
    ))
}

pub(crate) fn exact_conversions_owner(
    model: &merapi_model::Model,
    string: merapi_model::ClassId,
) -> merapi_model::ClassId {
    let module = model.class_module(string);
    model
        .find_class(module, "java/lang/runtime/ExactConversionsSupport")
        .unwrap_or_else(|| model.enter_class(module, "java/lang/runtime/ExactConversionsSupport"))
}

fn and(a: Expr, b: Expr) -> Expr {
    let pos = a.pos;
    Expr::new(ExprKind::CondAnd(Box::new(a), Box::new(b)), bool_ty(), pos)
}

fn local(id: LocalId, ty: Type, pos: TextSize) -> Expr {
    Expr::new(ExprKind::Local(id), ty, pos)
}

fn decl(id: LocalId, init: Option<Expr>, pos: TextSize) -> Stmt {
    Stmt {
        kind: StmtKind::Local { local: id, init },
        pos,
    }
}

fn is_unconditional_default(sw: &SwitchStmt) -> bool {
    sw.cases.iter().any(|c| c.is_default)
}

enum Guard {
    Test {
        value: Box<Expr>,
        pattern: Box<Pattern>,
        allow_null: bool,
    },
    And(Box<Guard>, Box<Guard>),
}

fn merge_guard(left: Guard, right: Guard) -> Guard {
    match left {
        Guard::And(a, b) => Guard::And(a, Box::new(merge_guard(*b, right))),
        other => Guard::And(Box::new(other), Box::new(right)),
    }
}

enum WLabel {
    Boolean(bool),
    Const(Const),
    Enum { class: ClassId, name: Symbol },
    Null,
    Pat(Box<Pattern>, Option<Box<Guard>>),
    Default,
}

struct WCase {
    labels: Vec<(WLabel, TextSize)>,
    guard: Option<Expr>,
    stmts: Vec<Stmt>,
    rule: bool,
    completes: bool,
    pos: TextSize,
    end: TextSize,
    nested: Option<Box<NestedSwitch>>,
}

struct NestedSwitch {
    shell: SwitchStmt,
    cases: Vec<WCase>,
    seltype: Type,
}

impl<'a, 't> Tp<'a, 't> {
    fn erase(&self, t: &Type) -> Type {
        self.types.erasure(t)
    }

    fn subtype(&self, s: &Type, t: &Type) -> bool {
        s == t || self.types.is_subtype(s, t)
    }

    fn synthetic(&mut self, name: String, ty: Type, pos: TextSize, kind: VarKind) -> LocalId {
        let id = LocalId(self.locals.len() as u32);
        for l in self.lambdas.iter_mut() {
            l.push(id);
        }
        self.locals.push(LocalVar {
            name: Symbol::intern(&name),
            ty,
            pos,
            synthetic: true,
            is_final: false,
            constant: false,
            kind,
            annos: Vec::new(),
            decl_annos: Vec::new(),
        });
        id
    }

    fn unnamed(&mut self, ty: &Type, pos: TextSize) -> LocalId {
        let ty = self.erase(ty);
        self.synthetic("_".to_string(), ty, pos, VarKind::Binding)
    }

    fn skipped(&self, id: LocalId) -> bool {
        self.javac >= UNNAMED_VARIABLES_SINCE && self.locals[id.index()].name.as_str() == "_"
    }

    fn declare_binding(&mut self, id: LocalId) {
        let fence = self
            .ctx
            .iter()
            .rposition(|c| matches!(c, Ctx::Fence { .. }))
            .map(|i| i + 1)
            .unwrap_or(0);
        for c in self.ctx[fence..].iter_mut() {
            if let Ctx::Basic { declared } = c {
                if !declared.contains(&id) {
                    declared.push(id);
                }
                return;
            }
        }
    }

    fn already_declared(&self, id: LocalId) -> bool {
        self.ctx.iter().any(|c| match c {
            Ctx::Basic { declared } => declared.contains(&id),
            Ctx::Fence { prepend } => prepend.contains(&id),
        })
    }

    fn pop_basic(&mut self) -> Vec<LocalId> {
        match self.ctx.pop() {
            Some(Ctx::Basic { declared }) => declared,
            _ => Vec::new(),
        }
    }

    fn decorate_expr(&mut self, mut e: Expr, vars: Vec<LocalId>) -> Expr {
        if vars.is_empty() {
            return e;
        }
        let pos = if self.javac >= TYPE_TEST_LINES_SINCE {
            e.start()
        } else {
            e.pos
        };
        self.last_pos = pos;
        for v in vars {
            let ty = e.ty.clone();
            let constant = e.constant.take();
            let mut l = Expr::new(
                ExprKind::Let {
                    stmts: vec![decl(v, None, pos)],
                    expr: Box::new(e),
                },
                ty,
                pos,
            );
            l.constant = constant;
            e = l;
        }
        e
    }

    fn decorate_stmt(&mut self, s: Stmt, vars: Vec<LocalId>) -> Stmt {
        let mut decls = Vec::new();
        if !vars.is_empty() {
            self.last_pos = s.pos;
        }
        for v in vars {
            if self.skipped(v) {
                continue;
            }
            let preserved = self.locals[v.index()].kind == VarKind::PreservedBinding;
            if preserved && let Some(Ctx::Fence { prepend }) = self.ctx.last_mut() {
                prepend.push(v);
                continue;
            }
            decls.push(decl(v, None, s.pos));
        }
        if decls.is_empty() {
            return s;
        }
        let pos = s.pos;
        decls.push(s);
        Stmt {
            kind: StmtKind::Block(Block {
                stmts: decls,
                end: Block::NO_END,
            }),
            pos,
        }
    }

    fn block(&mut self, stmts: &mut Vec<Stmt>) {
        self.ctx.push(Ctx::Fence {
            prepend: Vec::new(),
        });
        let old = std::mem::take(stmts);
        let mut out = Vec::with_capacity(old.len());
        for mut s in old {
            self.stmt(&mut s);
            if let Some(Ctx::Fence { prepend }) = self.ctx.last_mut() {
                for id in std::mem::take(prepend) {
                    out.push(decl(id, None, s.pos));
                }
            }
            out.push(s);
        }
        self.ctx.pop();
        *stmts = out;
    }

    fn catch_owner(&mut self, body: &mut Block, scoped: bool) {
        let saved = std::mem::replace(&mut self.deconstructors, false);
        self.block(&mut body.stmts);
        if self.deconstructors {
            let stmts = std::mem::take(&mut body.stmts);
            let pos = self.last_pos;
            body.stmts = vec![Stmt {
                kind: StmtKind::PatternCatch {
                    body: Block {
                        stmts,
                        end: body.end,
                    },
                    scoped,
                },
                pos,
            }];
        }
        self.deconstructors = saved;
    }

    fn stmt(&mut self, s: &mut Stmt) {
        match &mut s.kind {
            StmtKind::If { .. }
            | StmtKind::While { .. }
            | StmtKind::DoWhile { .. }
            | StmtKind::For { .. } => {
                self.ctx.push(Ctx::Basic {
                    declared: Vec::new(),
                });
                self.children(s);
                let vars = self.pop_basic();
                if !vars.is_empty() {
                    let old = take_stmt(s);
                    *s = self.decorate_stmt(old, vars);
                }
            }
            StmtKind::Block(b) => self.block(&mut b.stmts),
            StmtKind::Try(t) => {
                for r in t.resources.iter_mut() {
                    self.expr(&mut r.init);
                }
                self.catch_owner(&mut t.body, true);
                for c in t.catches.iter_mut() {
                    self.block(&mut c.body.stmts);
                }
                if let Some(f) = &mut t.finalizer {
                    self.block(&mut f.stmts);
                }
            }
            StmtKind::Switch(sw) => {
                if sw.info.pattern {
                    let pos = s.pos;
                    let StmtKind::Switch(sw) = std::mem::replace(&mut s.kind, StmtKind::Empty)
                    else {
                        return;
                    };
                    let mut sw = *sw;
                    let decls = self.pattern_switch(&mut sw, false);
                    let end = sw.end;
                    let mut stmts = decls;
                    stmts.push(Stmt {
                        kind: StmtKind::Switch(Box::new(sw)),
                        pos,
                    });
                    s.kind = StmtKind::Block(Block { stmts, end });
                } else {
                    self.classic_switch(sw);
                }
            }
            _ => self.children(s),
        }
    }

    fn children(&mut self, s: &mut Stmt) {
        for part in s.parts_mut() {
            match part {
                PartMut::Expr(e) => self.expr(e),
                PartMut::Stmt(st) => self.stmt(st),
            }
        }
    }

    fn classic_switch(&mut self, sw: &mut SwitchStmt) {
        self.expr(&mut sw.selector);
        for c in sw.cases.iter_mut() {
            for st in c.stmts.iter_mut() {
                self.stmt(st);
            }
        }
    }

    fn expr(&mut self, e: &mut Expr) {
        match &mut e.kind {
            ExprKind::Local(id)
                if matches!(
                    self.locals[id.index()].kind,
                    VarKind::Binding | VarKind::PreservedBinding
                ) =>
            {
                self.last_pos = e.pos;
            }
            ExprKind::PatternTest { .. } => {
                let pos = e.pos;
                let start = (e.before != [0; 3]).then(|| e.start());
                let ExprKind::PatternTest {
                    expr,
                    unerased,
                    pattern,
                } = std::mem::replace(&mut e.kind, ExprKind::Error)
                else {
                    return;
                };
                *e = match unerased {
                    Some(original) => self.unerased_test(*expr, original, *pattern, pos),
                    None => self.any_test(*expr, *pattern, pos),
                };
                if let Some(start) = start {
                    e.set_start(start);
                }
            }
            ExprKind::Switch(sw) => {
                if sw.info.pattern {
                    let decls = self.pattern_switch(sw, true);
                    let pos = e.pos;
                    let ty = e.ty.clone();
                    let inner = Expr::new(
                        std::mem::replace(&mut e.kind, ExprKind::Error),
                        ty.clone(),
                        pos,
                    );
                    *e = Expr::new(
                        ExprKind::Let {
                            stmts: decls,
                            expr: Box::new(inner),
                        },
                        ty,
                        pos,
                    );
                } else {
                    self.classic_switch(sw);
                    if !is_unconditional_default(sw) {
                        self.add_default(sw, false);
                    }
                }
            }
            ExprKind::CondAnd(..)
            | ExprKind::CondOr(..)
            | ExprKind::Binary { .. }
            | ExprKind::RefCompare { .. }
            | ExprKind::Conditional { .. }
            | ExprKind::StringConcat(_) => {
                self.ctx.push(Ctx::Basic {
                    declared: Vec::new(),
                });
                e.for_each_child_mut(&mut |c| self.expr(c));
                let vars = self.pop_basic();
                if !vars.is_empty() {
                    let old = take(e);
                    *e = self.decorate_expr(old, vars);
                }
            }
            ExprKind::Lambda(l) => {
                let saved_ctx = std::mem::take(&mut self.ctx);
                let saved_index = std::mem::replace(&mut self.index, 0);
                self.lambdas.push(Vec::new());
                self.catch_owner(&mut l.body, false);
                let extra = self.lambdas.pop().unwrap_or_default();
                l.extra.extend(extra);
                self.ctx = saved_ctx;
                self.index = saved_index;
            }
            ExprKind::Let { stmts, expr } => {
                for st in stmts.iter_mut() {
                    self.stmt(st);
                }
                self.expr(expr);
            }
            _ => e.for_each_child_mut(&mut |c| self.expr(c)),
        }
    }

    fn temp_or_reuse(&mut self, value: &Expr, ty: Type, pos: TextSize) -> (LocalId, bool) {
        if let ExprKind::Local(id) = value.kind
            && value.constant.is_none()
        {
            return (id, false);
        }
        let n = self.index;
        if !captured_value(value) {
            self.index += 1;
        }
        (
            self.synthetic(format!("patt{n}$temp"), ty, pos, VarKind::Local),
            true,
        )
    }

    fn reference_test(
        &self,
        value: Expr,
        unboxed: Option<PrimitiveType>,
        target: PrimitiveType,
        pos: TextSize,
    ) -> Expr {
        let present = not_null(value.clone(), pos);
        let Some(from) = unboxed else {
            let inst = ExprKind::InstanceOf {
                expr: Box::new(value),
                test: self.types.syms.boxed(target),
            };
            return and(present, Expr::new(inst, bool_ty(), pos));
        };
        let ty = Type::Primitive(from);
        if self
            .types
            .is_unconditionally_exact(&ty, &Type::Primitive(target))
        {
            return present;
        }
        let unbox = ExprKind::Unbox {
            expr: Box::new(value),
            prim: from,
        };
        let owner = exact_conversions_owner(self.types.model, self.types.syms.string);
        match exact_conversion_invoke(owner, Expr::new(unbox, ty, pos), from, target, pos) {
            Some(check) => and(present, check),
            None => present,
        }
    }

    fn unerased_test(
        &mut self,
        value: Expr,
        original: Type,
        pattern: Pattern,
        pos: TextSize,
    ) -> Expr {
        let name = format!("temp{}$", self.index);
        self.index += 1;
        let temp = self.synthetic(name, original.clone(), pos, VarKind::Binding);
        let binding = Pattern {
            kind: PatternKind::Binding(Some(temp)),
            ty: original.clone(),
            pos,
        };
        let test = |value: Expr, pattern: Pattern| {
            let kind = ExprKind::PatternTest {
                expr: Box::new(value),
                unerased: None,
                pattern: Box::new(pattern),
            };
            Box::new(Expr::new(kind, bool_ty(), pos))
        };
        let first = test(value, binding);
        let second = test(local(temp, original, pos), pattern);
        let mut both = Expr::new(ExprKind::CondAnd(first, second), bool_ty(), pos);
        self.expr(&mut both);
        both
    }

    fn any_test(&mut self, mut value: Expr, pattern: Pattern, pos: TextSize) -> Expr {
        let target = match (&pattern.kind, &pattern.ty) {
            (PatternKind::Any, Type::Primitive(target)) => *target,
            _ => return self.type_test(value, pattern, false, pos),
        };
        let pos = value.start();
        self.expr(&mut value);
        let ty = self.erase(&value.ty);
        let unboxed = self.types.unboxed_type(&ty);
        let exact = unboxed.is_some_and(|u| {
            self.types
                .is_unconditionally_exact(&Type::Primitive(u), &pattern.ty)
        });
        if exact && self.javac >= TYPE_TEST_WITHOUT_VARIABLE_SINCE {
            return not_null(value, pos);
        }
        let temp = self.synthetic("tmp$".to_string(), ty.clone(), pos, VarKind::Local);
        let test = self.reference_test(local(temp, ty, pos), unboxed, target, pos);
        Expr::new(
            ExprKind::Let {
                stmts: vec![decl(temp, Some(value), pos)],
                expr: Box::new(materialize(test)),
            },
            bool_ty(),
            pos,
        )
    }

    fn type_test(
        &mut self,
        value: Expr,
        pattern: Pattern,
        allow_null: bool,
        pos: TextSize,
    ) -> Expr {
        self.ctx.push(Ctx::Basic {
            declared: Vec::new(),
        });
        let (pattern, extra) = match pattern.kind {
            PatternKind::Record { .. } => self.unroll(pattern),
            _ => (pattern, None),
        };
        let mut value = value;
        self.expr(&mut value);
        let temp_ty = match &value.ty {
            Type::Null => self.types.syms.object_type(),
            t => self.erase(t),
        };
        let (current, fresh) = self.temp_or_reuse(&value, temp_ty.clone(), pos);
        let current_ty = self.erase(&self.locals[current.index()].ty.clone());
        let principal = self.erase(&pattern.ty);
        let mut result = self.binding(&pattern, current, &current_ty);
        let needs_test = if self.javac >= 28 || self.javac < 23 {
            !allow_null && !principal.is_primitive()
        } else {
            !allow_null || !self.subtype(&current_ty, &principal)
        };
        if needs_test {
            let pos = if self.javac >= TYPE_TEST_LINES_SINCE {
                pos
            } else {
                self.last_pos
            };
            let test = match (&principal, &current_ty) {
                (Type::Primitive(p), Type::Primitive(s)) => {
                    let dollar = (23..=25).contains(&self.javac).then(|| {
                        self.synthetic("tmp$".to_string(), current_ty.clone(), pos, VarKind::Local)
                    });
                    let check = dollar.unwrap_or(current);
                    let exact = self.types.is_unconditionally_exact(&current_ty, &principal);
                    let mut test = if exact {
                        self.exact_test(current, &current_ty, pos)
                    } else {
                        exact_conversion_invoke(
                            exact_conversions_owner(self.types.model, self.types.syms.string),
                            local(check, current_ty.clone(), pos),
                            *s,
                            *p,
                            pos,
                        )
                        .unwrap_or_else(|| exact_true(pos))
                    };
                    if let Some(dollar) = dollar {
                        test = Expr::new(
                            ExprKind::Let {
                                stmts: vec![decl(
                                    dollar,
                                    Some(local(current, current_ty.clone(), pos)),
                                    pos,
                                )],
                                expr: Box::new(test),
                            },
                            bool_ty(),
                            pos,
                        );
                    }
                    test
                }
                (Type::Primitive(p), _) => {
                    let unboxed = self.types.unboxed_type(&current_ty);
                    let exact = unboxed.is_some_and(|u| {
                        self.types
                            .is_unconditionally_exact(&Type::Primitive(u), &principal)
                    });
                    let dollar = ((23..=25).contains(&self.javac) || !exact).then(|| {
                        self.synthetic("tmp$".to_string(), current_ty.clone(), pos, VarKind::Local)
                    });
                    let check = dollar.unwrap_or(current);
                    let here = local(check, current_ty.clone(), pos);
                    let mut test = self.reference_test(here, unboxed, *p, pos);
                    if let Some(dollar) = dollar {
                        test = materialize(test);
                        test = Expr::new(
                            ExprKind::Let {
                                stmts: vec![decl(
                                    dollar,
                                    Some(local(current, current_ty.clone(), pos)),
                                    pos,
                                )],
                                expr: Box::new(test),
                            },
                            bool_ty(),
                            pos,
                        );
                    }
                    test
                }
                (_, Type::Primitive(_)) => {
                    let mut test = self.exact_test(current, &current_ty, pos);
                    if (23..=25).contains(&self.javac) {
                        let dollar = self.synthetic(
                            "tmp$".to_string(),
                            current_ty.clone(),
                            pos,
                            VarKind::Local,
                        );
                        test = Expr::new(
                            ExprKind::Let {
                                stmts: vec![decl(
                                    dollar,
                                    Some(local(current, current_ty.clone(), pos)),
                                    pos,
                                )],
                                expr: Box::new(test),
                            },
                            bool_ty(),
                            pos,
                        );
                    }
                    test
                }
                _ => {
                    let tested = principal.clone();
                    Expr::new(
                        ExprKind::InstanceOf {
                            expr: Box::new(local(current, current_ty.clone(), pos)),
                            test: tested,
                        },
                        bool_ty(),
                        pos,
                    )
                }
            };
            result = and(test, result);
        }
        if let Some(x) = extra {
            let x = self.guard(x);
            result = and(result, x);
        }
        if fresh
            && self.javac >= CONSTANT_TEMPORARIES_SINCE
            && let Some(constant) = &value.constant
        {
            self.locals[current.index()].is_final =
                matches!(value.kind, ExprKind::Local(_) | ExprKind::Captured { .. });
            read_constant(&mut result, current, constant);
        }
        let stmts = if fresh && captured_value(&value) {
            read_value(&mut result, current, &value);
            Vec::new()
        } else if fresh {
            let decl_pos = if self.javac >= TYPE_TEST_LINES_SINCE {
                self.last_pos
            } else {
                pos
            };
            vec![decl(current, Some(value), decl_pos)]
        } else {
            Vec::new()
        };
        let mut let_expr = Expr::new(
            ExprKind::Let {
                stmts,
                expr: Box::new(result),
            },
            bool_ty(),
            pos,
        );
        let_expr.literal = self.javac >= TYPE_TEST_LINES_SINCE;
        if fresh || self.javac >= TYPE_TEST_LINES_SINCE {
            self.last_pos = pos;
        } else {
            let_expr.pos = self.last_pos;
        }
        let vars = self.pop_basic();
        self.decorate_expr(let_expr, vars)
    }

    fn exact_test(&self, value: LocalId, ty: &Type, pos: TextSize) -> Expr {
        let test = exact_true(pos);
        if self.javac <= 25 {
            return test;
        }
        let read = StmtKind::Expr(local(value, ty.clone(), pos));
        let read = Stmt { kind: read, pos };
        let test = ExprKind::Let {
            stmts: vec![read],
            expr: Box::new(test),
        };
        Expr::new(test, bool_ty(), pos)
    }

    fn binding(&mut self, pattern: &Pattern, current: LocalId, current_ty: &Type) -> Expr {
        let pos = pattern.pos;
        let PatternKind::Binding(var) = pattern.kind else {
            return true_lit(pos);
        };
        let Some(var) = var else {
            let unnamed = self.unnamed(&pattern.ty, pos);
            self.declare_binding(unnamed);
            return true_lit(pos);
        };
        if !self.already_declared(var) {
            self.declare_binding(var);
        }
        self.last_pos = pos;
        let target = self.erase(&pattern.ty);
        let mut value = local(current, current_ty.clone(), pos);
        if let Type::Primitive(tp) = &target {
            if let Type::Primitive(sp) = current_ty {
                if *sp != *tp {
                    value = Expr::new(
                        ExprKind::Convert {
                            expr: Box::new(value),
                            from: *sp,
                            to: *tp,
                        },
                        target.clone(),
                        pos,
                    );
                }
            } else if let Some(u) = self.types.unboxed_type(current_ty) {
                value = Expr::new(
                    ExprKind::Unbox {
                        expr: Box::new(value),
                        prim: u,
                    },
                    Type::Primitive(u),
                    pos,
                );
                if u != *tp {
                    value = Expr::new(
                        ExprKind::Convert {
                            expr: Box::new(value),
                            from: u,
                            to: *tp,
                        },
                        target.clone(),
                        pos,
                    );
                }
            } else {
                let boxed = self.types.syms.boxed(*tp);
                let cast = Expr::new(ExprKind::CheckCast(Box::new(value)), boxed, pos);
                value = Expr::new(
                    ExprKind::Unbox {
                        expr: Box::new(cast),
                        prim: *tp,
                    },
                    target.clone(),
                    pos,
                );
            }
        } else if let Type::Primitive(from) = current_ty {
            value = Expr::new(
                ExprKind::Box {
                    expr: Box::new(value),
                    prim: *from,
                },
                self.types.syms.boxed(*from),
                pos,
            );
        } else if !self.subtype(current_ty, &target) {
            value = Expr::new(ExprKind::CheckCast(Box::new(value)), target.clone(), pos);
        }
        let var_ty = self.erase(&self.locals[var.index()].ty.clone());
        let assign = Expr::new(
            ExprKind::Assign {
                target: Box::new(local(var, var_ty.clone(), pos)),
                value: Box::new(value),
            },
            var_ty,
            pos,
        );
        Expr::new(
            ExprKind::Let {
                stmts: vec![Stmt {
                    kind: StmtKind::Expr(assign),
                    pos,
                }],
                expr: Box::new(true_lit(pos)),
            },
            bool_ty(),
            pos,
        )
    }

    fn unroll(&mut self, pattern: Pattern) -> (Pattern, Option<Guard>) {
        let pos = pattern.pos;
        let PatternKind::Record { components, .. } = pattern.kind else {
            return (pattern, None);
        };
        self.last_pos = pos;
        let record_ty = self.erase(&pattern.ty);
        let n = self.index;
        self.index += 1;
        let temp = self.synthetic(format!("$b${n}"), record_ty.clone(), pos, VarKind::Binding);
        let mut first: Option<Guard> = None;
        let mut second: Option<Guard> = None;
        for comp in components {
            let comp_ty = self.erase(&comp.ty);
            let (nested, allow_null) = match comp.pattern.kind {
                PatternKind::Record { .. } => {
                    let (p, g) = self.unroll(comp.pattern);
                    if let Some(g) = g {
                        second = Some(match second {
                            Some(s) => merge_guard(s, g),
                            None => g,
                        });
                    }
                    (p, false)
                }
                PatternKind::Any => (comp.pattern, true),
                PatternKind::Binding(_) => {
                    let bt = self.erase(&comp.pattern.ty);
                    let boxed = match &bt {
                        Type::Primitive(p) => self.types.syms.boxed(*p),
                        t => t.clone(),
                    };
                    let allow = self.subtype(&comp_ty, &boxed);
                    (comp.pattern, allow)
                }
            };
            let ret = self.accessor_return(&comp.accessor);
            let call = Expr::new(
                ExprKind::Invoke {
                    kind: InvokeKind::Virtual,
                    receiver: Some(Box::new(local(temp, record_ty.clone(), pos))),
                    method: comp.accessor,
                    args: Vec::new(),
                    thrown: Box::new([]),
                    param_types: Box::new([]),
                },
                ret.clone(),
                pos,
            );
            let mut value = Expr::new(ExprKind::Guarded(Box::new(call)), ret.clone(), pos);
            if !self.subtype(&ret, &comp_ty) {
                value = Expr::new(ExprKind::CheckCast(Box::new(value)), comp_ty.clone(), pos);
            }
            let check = Guard::Test {
                value: Box::new(value),
                pattern: Box::new(nested),
                allow_null,
            };
            first = Some(match first {
                Some(f) => merge_guard(f, check),
                None => check,
            });
        }
        let guard = match (first, second) {
            (Some(f), Some(s)) => Some(merge_guard(f, s)),
            (f, _) => f,
        };
        self.deconstructors = true;
        (
            Pattern {
                kind: PatternKind::Binding(Some(temp)),
                ty: record_ty,
                pos,
            },
            guard,
        )
    }

    fn accessor_return(&self, m: &MemberRef) -> Type {
        let d = m.descriptor.as_str();
        let ret = d.split(')').nth(1).unwrap_or("V");
        descriptor_type(self.types, Some(m.owner), ret)
    }

    fn guard(&mut self, g: Guard) -> Expr {
        match g {
            Guard::Test {
                value,
                pattern,
                allow_null,
            } => {
                let pos = value.pos;
                self.type_test(*value, *pattern, allow_null, pos)
            }
            Guard::And(a, b) => {
                let a = self.guard(*a);
                let b = self.guard(*b);
                and(a, b)
            }
        }
    }

    fn add_default(&mut self, sw: &mut SwitchStmt, pattern: bool) {
        let _ = pattern;
        let pos = sw.pos;
        let model = self.types.model;
        let (class, desc, args) = if self.major >= 65 {
            (
                model.find("java/lang/MatchException"),
                "(Ljava/lang/String;Ljava/lang/Throwable;)V",
                vec![
                    Expr::new(ExprKind::Null, Type::Null, pos),
                    Expr::new(ExprKind::Null, Type::Null, pos),
                ],
            )
        } else {
            (
                model.find("java/lang/IncompatibleClassChangeError"),
                "()V",
                Vec::new(),
            )
        };
        let Some(class) = class else {
            return;
        };
        let param_types: Vec<Type> = if args.is_empty() {
            Vec::new()
        } else {
            vec![
                self.types.syms.string_type(),
                self.types.syms.throwable_type(),
            ]
        };
        let new = Expr::new(
            ExprKind::New {
                class,
                ctor: MemberRef {
                    owner: class,
                    name: Symbol::intern("<init>"),
                    descriptor: Symbol::intern(desc),
                    owner_is_interface: false,
                },
                args,
                thrown: Box::new([]),
                param_types: param_types.into_boxed_slice(),
                refs: Vec::new(),
            },
            Type::class(class),
            pos,
        );
        sw.cases.insert(
            0,
            Case {
                labels: Vec::new(),
                is_default: true,
                rule: false,
                stmts: vec![Stmt {
                    kind: StmtKind::Throw(new),
                    pos,
                }],
                pos,
                end: pos,
                pats: Vec::new(),
                guard: None,
                completes: false,
                label_uses: Vec::new(),
                label_exprs: Vec::new(),
                label_refs: Vec::new(),
            },
        );
    }

    fn pattern_switch(&mut self, sw: &mut SwitchStmt, expression: bool) -> Vec<Stmt> {
        let syms = self.types.syms;
        let seltype = match &sw.selector.ty {
            Type::Null => syms.object_type(),
            _ if self.major < 67 && self.javac >= REFERENCE_SELECTORS_SINCE => syms.object_type(),
            t => self.erase(t),
        };
        let enum_selector = seltype
            .class_id()
            .and_then(|c| self.types.model.complete(c).ok())
            .is_some_and(|i| i.flags.contains(Flags::ENUM));
        let cases = std::mem::take(&mut sw.cases);
        let defs = crate::lower::ClassDefScan {
            model: self.types.model,
            scan_lambdas: true,
        };
        for e in cases.iter().flat_map(|c| &c.label_exprs) {
            defs.class_defs_in(e, &mut self.dropped);
        }
        let mut wcases: Vec<WCase> = Vec::with_capacity(cases.len());
        let n = cases.len();
        for (k, mut c) in cases.into_iter().enumerate() {
            let mut labels = Vec::new();
            for (l, lpos) in c.pats {
                let w = match l {
                    CaseLabel::Const(Const::Int(v), Type::Primitive(PrimitiveType::Boolean)) => {
                        WLabel::Boolean(v != 0)
                    }
                    CaseLabel::Const(k, _) => WLabel::Const(k),
                    CaseLabel::Enum { class, name } => WLabel::Enum { class, name },
                    CaseLabel::Null => WLabel::Null,
                    CaseLabel::Pattern(p) => match p.kind {
                        PatternKind::Record { .. } => {
                            let (bp, g) = self.unroll(p);
                            WLabel::Pat(Box::new(bp), g.map(Box::new))
                        }
                        _ => WLabel::Pat(Box::new(p), None),
                    },
                };
                labels.push((w, lpos));
            }
            if c.is_default {
                labels.push((WLabel::Default, c.pos));
            }
            if c.rule || (k + 1 == n && c.completes) {
                let bpos = match c.stmts.last() {
                    Some(Stmt {
                        kind: StmtKind::Block(b),
                        ..
                    }) => b.end,
                    Some(st) => st.pos,
                    None => c.pos,
                };
                c.stmts.push(Stmt {
                    kind: StmtKind::Break(sw.target),
                    pos: bpos,
                });
                self.last_pos = bpos;
            }
            wcases.push(WCase {
                labels,
                guard: c.guard,
                stmts: c.stmts,
                rule: c.rule,
                completes: c.completes,
                pos: c.pos,
                end: c.end,
                nested: None,
            });
        }
        let _ = expression;
        self.lower_pattern(sw, wcases, seltype, enum_selector)
    }

    fn lower_pattern(
        &mut self,
        sw: &mut SwitchStmt,
        mut wcases: Vec<WCase>,
        seltype: Type,
        enum_selector: bool,
    ) -> Vec<Stmt> {
        for i in 0..wcases.len() {
            let next_guarded = wcases.get(i + 1).is_some_and(|n| {
                n.guard.is_some()
                    || n.labels
                        .iter()
                        .any(|(l, _)| matches!(l, WLabel::Pat(_, Some(_))))
            });
            if !wcases[i].rule && wcases[i].completes && next_guarded {
                let mut stmts = Vec::new();
                for c in &wcases[i..] {
                    stmts.extend(c.stmts.iter().cloned());
                    if !c.completes {
                        break;
                    }
                }
                wcases[i].stmts = stmts;
                wcases[i].completes = false;
            }
        }
        let wcases = self.process_cases(wcases, sw.target);
        let pos = sw.pos;
        let syms = self.types.syms;
        let has_null = wcases
            .iter()
            .any(|c| c.labels.iter().any(|(l, _)| matches!(l, WLabel::Null)));
        let mut selector = take(&mut sw.selector);
        self.expr(&mut selector);
        let n = self.index;
        self.index += 1;
        let temp = self.synthetic(
            format!("selector{n}$temp"),
            seltype.clone(),
            pos,
            VarKind::Local,
        );
        let selector = match &selector.ty {
            Type::Primitive(p) if !seltype.is_primitive() => {
                let p = *p;
                let boxed = self.types.syms.boxed(p);
                Expr::new(
                    ExprKind::Box {
                        expr: Box::new(selector),
                        prim: p,
                    },
                    boxed,
                    pos,
                )
            }
            _ => selector,
        };
        let needs_null_check = !has_null && !seltype.is_primitive();
        let init = if needs_null_check {
            let ty = selector.ty.clone();
            let kind = match self.types.syms.ecj {
                true => ExprKind::SelectorCheck(Box::new(selector)),
                false => ExprKind::NullCheck(Box::new(selector)),
            };
            Expr::new(kind, ty, sw.info.paren)
        } else {
            selector
        };
        let mut decls = vec![decl(temp, Some(init), pos)];
        let n = self.index;
        self.index += 1;
        let index = self.synthetic(format!("index${n}"), int_ty(), pos, VarKind::Local);
        decls.push(decl(
            index,
            Some(Expr::constant(Const::Int(0), int_ty(), pos)),
            pos,
        ));
        let mut static_args = Vec::new();
        for c in &wcases {
            for (l, _) in &c.labels {
                if let Some(a) = self.loadable(l, &seltype, enum_selector) {
                    static_args.push(a);
                }
            }
        }
        let bsm_name = if enum_selector {
            "enumSwitch"
        } else {
            "typeSwitch"
        };
        let switch_bootstraps = self
            .types
            .model
            .find("java/lang/runtime/SwitchBootstraps")
            .unwrap_or(syms.object);
        let subject = local(temp, seltype.clone(), pos);
        let subject = match &seltype {
            Type::Primitive(p) if self.javac < REFERENCE_SELECTORS_SINCE => Expr::new(
                ExprKind::Box {
                    expr: Box::new(subject),
                    prim: *p,
                },
                self.types.syms.boxed(*p),
                pos,
            ),
            _ => subject,
        };
        let sel_type = match self.javac < REFERENCE_SELECTORS_SINCE && !enum_selector {
            true => syms.object_type(),
            false => seltype.clone(),
        };
        let sel_desc = sel_type
            .erasure(self.types.model)
            .descriptor(self.types.model);
        let indy = Expr::new(
            ExprKind::Bootstrap(Box::new(IndyCall {
                bootstrap: MemberRef {
                    owner: switch_bootstraps,
                    name: Symbol::intern(bsm_name),
                    descriptor: Symbol::intern(
                        "(Ljava/lang/invoke/MethodHandles$Lookup;Ljava/lang/String;Ljava/lang/invoke/MethodType;[Ljava/lang/Object;)Ljava/lang/invoke/CallSite;",
                    ),
                    owner_is_interface: false,
                },
                name: Symbol::intern(bsm_name),
                descriptor: Symbol::intern(&format!("({sel_desc}I)I")),
                args: vec![subject, local(index, int_ty(), pos)],
                static_args,
            })),
            int_ty(),
            pos,
        );
        let unconditional = sw.info.unconditional;
        let last = wcases.len().saturating_sub(1);
        let mut i: i32 = 0;
        let mut previous_completes = false;
        let mut has_default = false;
        let mut out_cases = Vec::with_capacity(wcases.len());
        let target = sw.target;
        for (ci, mut c) in wcases.into_iter().enumerate() {
            let has_joined_null =
                c.labels.len() > 1 && c.labels.iter().any(|(l, _)| matches!(l, WLabel::Null));
            let cleared: Vec<usize> = (0..c.labels.len())
                .filter(|k| !(has_joined_null && matches!(c.labels[*k].0, WLabel::Null)))
                .collect();
            let valid = !cleared.is_empty()
                && cleared
                    .iter()
                    .all(|k| matches!(c.labels[*k].0, WLabel::Pat(..)));
            let first_pos = cleared.first().map(|k| c.labels[*k].1).unwrap_or(c.pos);
            if (valid && !previous_completes) || c.guard.is_some() {
                self.ctx.push(Ctx::Basic {
                    declared: Vec::new(),
                });
                let pat_ks: Vec<usize> = cleared
                    .iter()
                    .copied()
                    .filter(|k| matches!(c.labels[*k].0, WLabel::Pat(..)))
                    .collect();
                let classes: Vec<Type> = pat_ks
                    .iter()
                    .map(|k| match &c.labels[*k].0 {
                        WLabel::Pat(p, _) => self.erase(&p.ty),
                        _ => Type::Error,
                    })
                    .collect();
                let multiple_different = classes.len() > 1
                    && classes
                        .iter()
                        .any(|t| t.class_id() != classes[0].class_id());
                let mut acc: Option<Expr> = None;
                for (j, k) in pat_ks.iter().enumerate() {
                    let (p, g) = match &mut c.labels[*k].0 {
                        WLabel::Pat(p, g) => ((**p).clone(), g.take()),
                        _ => continue,
                    };
                    let mut test = self.binding(&p, temp, &seltype);
                    if multiple_different {
                        let inst = Expr::new(
                            ExprKind::InstanceOf {
                                expr: Box::new(local(temp, seltype.clone(), pos)),
                                test: match &classes[j] {
                                    Type::Primitive(p) if !seltype.is_primitive() => {
                                        self.types.syms.boxed(*p)
                                    }
                                    t => t.clone(),
                                },
                            },
                            bool_ty(),
                            pos,
                        );
                        test = and(inst, test);
                    }
                    if let Some(g) = g {
                        let g = self.guard(*g);
                        test = and(test, g);
                    }
                    acc = Some(match acc {
                        Some(a) => {
                            let p = a.pos;
                            Expr::new(ExprKind::CondOr(Box::new(a), Box::new(test)), bool_ty(), p)
                        }
                        None => test,
                    });
                }
                let mut test = acc.unwrap_or_else(|| true_lit(pos));
                if let Some(mut g) = c.guard.take() {
                    self.expr(&mut g);
                    test = and(test, g);
                }
                self.case_stmts(&mut c);
                self.last_pos = first_pos;
                let next = i + pat_ks.len() as i32;
                let cont = Stmt {
                    kind: StmtKind::Block(Block {
                        stmts: vec![
                            Stmt {
                                kind: StmtKind::Expr(Expr::new(
                                    ExprKind::Assign {
                                        target: Box::new(local(index, int_ty(), first_pos)),
                                        value: Box::new(Expr::constant(
                                            Const::Int(next),
                                            int_ty(),
                                            first_pos,
                                        )),
                                    },
                                    int_ty(),
                                    first_pos,
                                )),
                                pos: first_pos,
                            },
                            Stmt {
                                kind: StmtKind::Continue(target),
                                pos: first_pos,
                            },
                        ],
                        end: Block::NO_END,
                    }),
                    pos: first_pos,
                };
                let tpos = test.pos;
                let not = Expr::new(ExprKind::Not(Box::new(test)), bool_ty(), tpos);
                let iff = Stmt {
                    kind: StmtKind::If {
                        cond: not,
                        then: Box::new(cont),
                        otherwise: None,
                    },
                    pos: first_pos,
                };
                let mut stmts = Vec::new();
                for v in self.pop_basic() {
                    self.last_pos = c.pos;
                    if !self.skipped(v) {
                        stmts.push(decl(v, None, c.pos));
                    }
                }
                stmts.push(iff);
                stmts.append(&mut c.stmts);
                c.stmts = stmts;
            } else {
                self.case_stmts(&mut c);
            }
            fixup_continue(&mut c.stmts, target, index, i + 1, self.last_pos);
            let mut labels = Vec::new();
            let mut is_default = false;
            for (l, lpos) in &c.labels {
                match l {
                    WLabel::Default => {
                        is_default = true;
                        has_default = true;
                    }
                    WLabel::Pat(..) if unconditional && !has_default && ci == last => {
                        is_default = true;
                        has_default = true;
                        break;
                    }
                    WLabel::Null => labels.push((Const::Int(-1), *lpos)),
                    _ => {
                        labels.push((Const::Int(i), *lpos));
                        i += 1;
                    }
                }
            }
            previous_completes = !c.rule && c.completes;
            out_cases.push(Case {
                labels,
                is_default,
                rule: c.rule,
                stmts: c.stmts,
                pos: c.pos,
                end: c.end,
                pats: Vec::new(),
                guard: None,
                completes: c.completes,
                label_uses: Vec::new(),
                label_exprs: Vec::new(),
                label_refs: Vec::new(),
            });
        }
        sw.selector = indy;
        sw.kind = SwitchKind::Int;
        sw.cases = out_cases;
        sw.info.restart = true;
        sw.info.enum_selector = enum_selector;
        if !sw.cases.iter().any(|c| c.is_default) {
            self.add_default(sw, true);
        }
        decls
    }

    fn case_nesting(&self, c: &WCase) -> Option<(Option<LocalId>, Type, bool)> {
        if c.labels.len() != 1 || c.nested.is_some() {
            return None;
        }
        let (WLabel::Pat(p, Some(g)), _) = &c.labels[0] else {
            return None;
        };
        let PatternKind::Binding(b) = p.kind else {
            return None;
        };
        let first = match &**g {
            Guard::And(a, _) => a.as_ref(),
            other => other,
        };
        let Guard::Test {
            pattern,
            allow_null,
            ..
        } = first
        else {
            return None;
        };
        if !matches!(pattern.kind, PatternKind::Binding(_)) {
            return None;
        }
        Some((b, self.erase(&p.ty), *allow_null))
    }

    fn nested_value(c: &WCase) -> Option<&Expr> {
        let (WLabel::Pat(_, Some(g)), _) = &c.labels[0] else {
            return None;
        };
        let first = match &**g {
            Guard::And(a, _) => a.as_ref(),
            other => other,
        };
        match first {
            Guard::Test { value, .. } => Some(value),
            _ => None,
        }
    }

    fn process_cases(&mut self, input: Vec<WCase>, outer: TargetId) -> Vec<WCase> {
        let mut result: Vec<WCase> = Vec::new();
        let mut acc: Vec<WCase> = Vec::new();
        let mut common: Option<(Option<LocalId>, Type)> = None;
        let mut previous_nullable = false;
        let mut previous_completes = false;
        for c in input {
            let info = self.case_nesting(&c);
            let completes = c.completes;
            let nullable = info.as_ref().is_some_and(|i| i.2);
            let joins = match (&common, &info) {
                (Some((cb, ct)), Some((b, t, _))) => {
                    same_symbol(ct, t)
                        && cb.is_some() == b.is_some()
                        && !previous_nullable
                        && !nullable
                        && !previous_completes
                        && !completes
                        && acc.first().and_then(Self::nested_value).is_some_and(|a| {
                            Self::nested_value(&c).is_some_and(|v| same_value(a, v, cb.zip(*b)))
                        })
                }
                _ => false,
            };
            if common.is_none() {
                match info {
                    Some((b, t, _)) => {
                        common = Some((b, t));
                        acc.push(c);
                    }
                    None => result.push(c),
                }
            } else if joins {
                acc.push(c);
            } else {
                let flushed = std::mem::take(&mut acc);
                let cb = common.take();
                let resolved = self.resolve_acc(flushed, cb, outer);
                result.extend(resolved);
                match info {
                    Some((b, t, _)) => {
                        common = Some((b, t));
                        acc.push(c);
                    }
                    None => result.push(c),
                }
            }
            previous_nullable = nullable;
            previous_completes = completes;
        }
        let cb = common.take();
        let resolved = self.resolve_acc(acc, cb, outer);
        result.extend(resolved);
        result
    }

    fn resolve_acc(
        &mut self,
        acc: Vec<WCase>,
        common: Option<(Option<LocalId>, Type)>,
        outer: TargetId,
    ) -> Vec<WCase> {
        let Some((cb, _)) = common.filter(|_| acc.len() > 1) else {
            return acc;
        };
        let n = acc.len();
        let mut nested: Vec<WCase> = Vec::new();
        let mut has_guard = false;
        let mut has_unconditional = false;
        let mut leading: Option<(Pattern, TextSize)> = None;
        let mut selector: Option<Expr> = None;
        let pos = self.last_pos;
        for (k, mut a) in acc.into_iter().enumerate() {
            let Some((b, _, _)) = self.case_nesting(&a) else {
                continue;
            };
            let renamed = b.zip(cb);
            if let Some((b, cb)) = renamed {
                replace_local_stmts(&mut a.stmts, b, cb);
                if let Some(g) = &mut a.guard {
                    replace_local(g, b, cb);
                }
            }
            let (WLabel::Pat(p, Some(g)), lpos) = a.labels.remove(0) else {
                continue;
            };
            if leading.is_none() {
                leading = Some(((*p).clone(), lpos));
            }
            let (first, rest) = match *g {
                Guard::And(x, y) => (x, Some(*y)),
                other => (Box::new(other), None),
            };
            let Guard::Test {
                mut value,
                pattern,
                allow_null,
            } = *first
            else {
                continue;
            };
            let mut rest = rest;
            if let Some((b, cb)) = renamed {
                replace_local(&mut value, b, cb);
                if let Some(r) = &mut rest {
                    replace_guard(r, b, cb);
                }
            }
            if selector.is_none() {
                selector = Some(*value);
            }
            let exact = match &pattern.ty {
                ty @ Type::Primitive(_) if self.javac >= PRIMITIVE_PATTERNS_SINCE => selector
                    .as_ref()
                    .is_some_and(|s| self.types.is_unconditionally_exact(&s.ty, ty)),
                _ => allow_null,
            };
            has_unconditional = exact && k + 1 == n;
            has_guard = rest.is_some() || a.guard.is_some();
            let label = WLabel::Pat(pattern, rest.map(Box::new));
            let labels = if has_unconditional {
                vec![(WLabel::Null, pos), (label, pos)]
            } else {
                vec![(label, pos)]
            };
            nested.push(WCase {
                labels,
                guard: a.guard,
                stmts: a.stmts,
                rule: false,
                completes: a.completes,
                pos,
                end: pos,
                nested: None,
            });
        }
        let (Some((lead, lead_pos)), Some(selector)) = (leading, selector) else {
            return Vec::new();
        };
        if has_guard || !has_unconditional {
            let labels = if has_unconditional {
                vec![(WLabel::Default, pos)]
            } else {
                vec![(WLabel::Null, pos), (WLabel::Default, pos)]
            };
            nested.push(WCase {
                labels,
                guard: None,
                stmts: vec![Stmt {
                    kind: StmtKind::Continue(outer),
                    pos,
                }],
                rule: false,
                completes: false,
                pos,
                end: pos,
                nested: None,
            });
        }
        self.next_target += 1;
        let target = TargetId(0x8000_0000 + self.next_target);
        let seltype = match &selector.ty {
            _ if self.major < 67 && self.javac >= REFERENCE_SELECTORS_SINCE => {
                self.types.syms.object_type()
            }
            t => self.erase(t),
        };
        let shell = SwitchStmt {
            target,
            selector,
            kind: SwitchKind::Int,
            cases: Vec::new(),
            temps: None,
            end: pos,
            pos,
            info: SwitchInfo {
                pattern: true,
                unconditional: has_unconditional,
                needs_exhaustive: true,
                exhaustive: true,
                ..SwitchInfo::default()
            },
            missing: Vec::new(),
        };
        vec![WCase {
            labels: vec![(WLabel::Pat(Box::new(lead), None), lead_pos)],
            guard: None,
            stmts: Vec::new(),
            rule: false,
            completes: false,
            pos,
            end: pos,
            nested: Some(Box::new(NestedSwitch {
                shell,
                cases: nested,
                seltype,
            })),
        }]
    }

    fn case_stmts(&mut self, c: &mut WCase) {
        let Some(n) = c.nested.take() else {
            for st in c.stmts.iter_mut() {
                self.stmt(st);
            }
            return;
        };
        let NestedSwitch {
            mut shell,
            cases,
            seltype,
        } = *n;
        let pos = shell.pos;
        let mut stmts = self.lower_pattern(&mut shell, cases, seltype, false);
        stmts.push(Stmt {
            kind: StmtKind::Switch(Box::new(shell)),
            pos,
        });
        c.stmts = vec![Stmt {
            kind: StmtKind::Block(Block {
                stmts,
                end: Block::NO_END,
            }),
            pos,
        }];
    }

    fn loadable(&self, l: &WLabel, seltype: &Type, enum_selector: bool) -> Option<BootstrapArg> {
        match l {
            WLabel::Pat(p, _) => {
                let principal = self.erase(&p.ty);
                let principal = match &principal {
                    Type::Primitive(pr) if self.major < 67 => self.types.syms.boxed(*pr),
                    t => t.clone(),
                };
                let t = if !principal.is_primitive() && self.subtype(seltype, &principal) {
                    seltype.clone()
                } else {
                    principal
                };
                if let Type::Primitive(pr) = &t {
                    return Some(BootstrapArg::PrimitiveClass(pr.descriptor()));
                }
                t.class_id().map(BootstrapArg::Class).or_else(|| match &t {
                    Type::Array(_) => Some(BootstrapArg::Class(self.types.model.enter_class(
                        merapi_model::ModuleId::UNNAMED,
                        &t.erasure(self.types.model).descriptor(self.types.model),
                    ))),
                    _ => None,
                })
            }
            WLabel::Enum { class, name } => {
                if enum_selector {
                    Some(BootstrapArg::String(*name))
                } else {
                    let flat = self
                        .types
                        .model
                        .class_name(*class)
                        .as_str()
                        .replace('/', ".");
                    Some(BootstrapArg::EnumDesc {
                        class: Symbol::intern(&flat),
                        name: *name,
                    })
                }
            }
            WLabel::Const(c) => Some(match c {
                Const::Int(v) => BootstrapArg::Int(*v),
                Const::Long(v) => BootstrapArg::Long(*v),
                Const::Float(v) => BootstrapArg::Float(v.to_bits()),
                Const::Double(v) => BootstrapArg::Double(v.to_bits()),
                Const::String(s) => {
                    BootstrapArg::String(Symbol::intern(&String::from_utf16_lossy(s)))
                }
            }),
            WLabel::Boolean(value) => Some(BootstrapArg::Boolean(*value)),
            WLabel::Null | WLabel::Default => None,
        }
    }
}

fn same_symbol(a: &Type, b: &Type) -> bool {
    if a.is_primitive() || b.is_primitive() {
        return a == b;
    }
    a.class_id() == b.class_id()
}

fn descriptor_type(types: &Types<'_>, owner: Option<ClassId>, d: &str) -> Type {
    let bytes = d.as_bytes();
    match bytes.first() {
        Some(b'L') => {
            let name = &d[1..d.len() - 1];
            Type::class(match owner {
                Some(owner) => types.model.enter_class_in(Some(owner), name),
                None => types.model.find_in_any_module(name).unwrap_or_else(|| {
                    types
                        .model
                        .enter_class(merapi_model::ModuleId::UNNAMED, name)
                }),
            })
        }
        Some(b'[') => Type::array(descriptor_type(types, owner, &d[1..])),
        Some(&c) => PrimitiveType::from_descriptor(c).map_or(Type::Void, Type::Primitive),
        None => Type::Void,
    }
}

fn needs_pass(unit: &ClassUnit) -> bool {
    fn expr(e: &Expr) -> bool {
        if matches!(e.kind, ExprKind::PatternTest { .. } | ExprKind::Switch(_)) {
            return true;
        }
        if let ExprKind::Lambda(l) = &e.kind {
            return l.body.stmts.iter().any(stmt);
        }
        let mut found = false;
        e.for_each_child(&mut |c| found |= expr(c));
        found
    }
    fn stmt(s: &Stmt) -> bool {
        if let StmtKind::Switch(sw) = &s.kind
            && sw.info.pattern
        {
            return true;
        }
        s.any_part(&mut |p| match p {
            crate::walk::Part::Expr(e) => expr(e),
            crate::walk::Part::Stmt(st) => stmt(st),
        })
    }
    unit.initializers.iter().any(|i| match i {
        Initializer::Field { value, .. } => expr(value),
        Initializer::Block { body, .. } => body.stmts.iter().any(stmt),
    }) || unit
        .methods
        .iter()
        .any(|m| m.body.as_ref().is_some_and(|b| b.stmts.iter().any(stmt)))
}

const REFERENCE_SELECTORS_SINCE: u32 = 23;

pub fn trans_patterns(types: &Types<'_>, unit: &mut ClassUnit, major: u16, javac: u32) {
    crate::types::clear_captures();
    if !needs_pass(unit) {
        return;
    }
    let mut last_pos = TextSize::from(0);
    let mut order: Vec<(TextSize, bool, usize)> = Vec::new();
    for (i, m) in unit.methods.iter().enumerate() {
        order.push((m.pos, true, i));
    }
    for (i, init) in unit.initializers.iter().enumerate() {
        let (Initializer::Field { pos, .. } | Initializer::Block { pos, .. }) = init;
        order.push((*pos, false, i));
    }
    order.sort();
    for (_, method, i) in order {
        let (locals, body, value) = if method {
            let m = &mut unit.methods[i];
            (&mut m.locals, m.body.as_mut(), None)
        } else {
            match &mut unit.initializers[i] {
                Initializer::Field { value, locals, .. } => (locals, None, Some(value)),
                Initializer::Block { locals, body, .. } => (locals, Some(body), None),
            }
        };
        let mut ctx = Vec::new();
        if value.is_some() {
            ctx.push(Ctx::Fence {
                prepend: Vec::new(),
            });
        }
        let mut tp = Tp {
            types,
            locals,
            ctx,
            index: 0,
            deconstructors: false,
            major,
            javac,
            last_pos,
            next_target: 0,
            lambdas: Vec::new(),
            dropped: Vec::new(),
        };
        if let Some(body) = body {
            tp.catch_owner(body, !method);
        }
        if let Some(value) = value {
            tp.expr(value);
        }
        last_pos = tp.last_pos;
        let trapped = tp.deconstructors && types.syms.ecj;
        unit.label_classes.append(&mut tp.dropped);
        if trapped && !method {
            trap_field_accessors(&mut unit.initializers[i], last_pos);
        }
    }
}

fn trap_field_accessors(init: &mut Initializer, catch_pos: TextSize) {
    let Initializer::Field {
        is_static,
        field,
        value,
        pos,
        start,
        locals,
        frame,
    } = init
    else {
        return;
    };
    let ty = value.ty.clone();
    let value = std::mem::replace(value, Expr::error(*pos));
    let kind = match *is_static {
        true => ExprKind::StaticField {
            field: *field,
            named: true,
            simple: true,
        },
        false => ExprKind::Field {
            receiver: Box::new(Expr::new(ExprKind::This, Type::class(field.owner), *pos)),
            field: *field,
            named: true,
            inline: None,
        },
    };
    let assign = Expr::new(
        ExprKind::Assign {
            target: Box::new(Expr::new(kind, ty.clone(), *pos)),
            value: Box::new(value),
        },
        ty,
        *pos,
    );
    let store = Stmt {
        kind: StmtKind::Expr(assign),
        pos: *start,
    };
    let body = Block {
        stmts: vec![store],
        end: Block::NO_END,
    };
    let trap = Stmt {
        kind: StmtKind::PatternCatch { body, scoped: true },
        pos: catch_pos,
    };
    *init = Initializer::Block {
        is_static: *is_static,
        locals: std::mem::take(locals),
        body: Block {
            stmts: vec![trap],
            end: Block::NO_END,
        },
        pos: *pos,
        frame: *frame,
    };
}

fn fixup_continue(stmts: &mut [Stmt], target: TargetId, index: LocalId, value: i32, pos: TextSize) {
    for s in stmts.iter_mut() {
        if let StmtKind::Switch(sw) = &mut s.kind {
            for c in sw.cases.iter_mut() {
                if c.stmts.len() == 1
                    && matches!(c.stmts[0].kind, StmtKind::Continue(t) if t == target)
                {
                    let assign = Expr::new(
                        ExprKind::Assign {
                            target: Box::new(local(index, int_ty(), pos)),
                            value: Box::new(Expr::constant(Const::Int(value), int_ty(), pos)),
                        },
                        int_ty(),
                        pos,
                    );
                    c.stmts.insert(
                        0,
                        Stmt {
                            kind: StmtKind::Expr(assign),
                            pos,
                        },
                    );
                }
                fixup_continue(&mut c.stmts, target, index, value, pos);
            }
            continue;
        }
        for part in s.parts_mut() {
            if let PartMut::Stmt(st) = part {
                fixup_continue(std::slice::from_mut(st), target, index, value, pos);
            }
        }
    }
}

fn same_value(a: &Expr, b: &Expr, renamed: Option<(LocalId, LocalId)>) -> bool {
    match (&a.kind, &b.kind) {
        (ExprKind::Local(x), ExprKind::Local(y)) => x == y || renamed == Some((*x, *y)),
        (ExprKind::Guarded(x), ExprKind::Guarded(y)) => same_value(x, y, renamed),
        (ExprKind::CheckCast(x), ExprKind::CheckCast(y)) => {
            a.ty == b.ty && same_value(x, y, renamed)
        }
        (
            ExprKind::Invoke {
                receiver: Some(rx),
                method: mx,
                args: ax,
                ..
            },
            ExprKind::Invoke {
                receiver: Some(ry),
                method: my,
                args: ay,
                ..
            },
        ) => mx == my && ax.is_empty() && ay.is_empty() && same_value(rx, ry, renamed),
        _ => false,
    }
}

fn replace_local(e: &mut Expr, from: LocalId, to: LocalId) {
    match &mut e.kind {
        ExprKind::Local(id) if *id == from => *id = to,
        ExprKind::Lambda(l) => replace_local_stmts(&mut l.body.stmts, from, to),
        ExprKind::Switch(sw) => {
            replace_local(&mut sw.selector, from, to);
            for c in sw.cases.iter_mut() {
                if let Some(g) = &mut c.guard {
                    replace_local(g, from, to);
                }
                replace_local_stmts(&mut c.stmts, from, to);
            }
        }
        ExprKind::Let { stmts, expr } => {
            replace_local_stmts(stmts, from, to);
            replace_local(expr, from, to);
        }
        _ => e.for_each_child_mut(&mut |c| replace_local(c, from, to)),
    }
}

fn replace_local_stmts(stmts: &mut [Stmt], from: LocalId, to: LocalId) {
    for s in stmts.iter_mut() {
        for part in s.parts_mut() {
            match part {
                PartMut::Expr(e) => replace_local(e, from, to),
                PartMut::Stmt(st) => replace_local_stmts(std::slice::from_mut(st), from, to),
            }
        }
    }
}

fn replace_guard(g: &mut Guard, from: LocalId, to: LocalId) {
    match g {
        Guard::Test { value, .. } => replace_local(value, from, to),
        Guard::And(a, b) => {
            replace_guard(a, from, to);
            replace_guard(b, from, to);
        }
    }
}
