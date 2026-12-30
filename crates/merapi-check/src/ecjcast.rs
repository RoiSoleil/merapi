use merapi_diag::Diagnostic;
use merapi_model::{ClassId, MethodId, ModuleId, PrimitiveType, Type, TypeVarId, Wildcard};
use merapi_span::{Span, TextRange, TextSize};
use merapi_syntax::SyntaxKind::{self, *};
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};
use merapi_types::{ArgType, Instantiation, Phase, Target};

use crate::attr::{Attr, start};
use crate::generics::TypeOps;
use crate::ir::{Expr, ExprKind};
use crate::resolve::{Cand, Selection};

#[derive(Default)]
pub(crate) struct Casting {
    casts: rustc_hash::FxHashMap<TextSize, EcjCast>,
    expected: rustc_hash::FxHashMap<TextSize, Type>,
    inferred: rustc_hash::FxHashMap<TextSize, (Type, bool)>,
    pub(crate) generic_nested: rustc_hash::FxHashSet<u32>,
}

#[derive(Clone)]
pub(crate) struct EcjCast {
    pub(crate) inner: Type,
    pub(crate) target: Type,
    pub(crate) tagged: bool,
    pub(crate) poly: bool,
    pub(crate) at: Span,
}

const T_OBJECT: u32 = 1;
const T_BOOLEAN: u32 = 5;
const T_LONG: u32 = 7;
const T_DOUBLE: u32 = 8;
const T_FLOAT: u32 = 9;
const T_INT: u32 = 10;
const T_STRING: u32 = 11;
const T_NULL: u32 = 12;
const NO_ID: u32 = u32::MAX;

const WELL_KNOWN: &[(&str, u32)] = &[
    ("java/lang/Object", 1),
    ("java/lang/String", 11),
    ("java/lang/Class", 16),
    ("java/lang/StringBuffer", 17),
    ("java/lang/System", 18),
    ("java/lang/Error", 19),
    ("java/lang/reflect/Constructor", 20),
    ("java/lang/Throwable", 21),
    ("java/lang/NoClassDefFoundError", 22),
    ("java/lang/ClassNotFoundException", 23),
    ("java/lang/RuntimeException", 24),
    ("java/lang/Exception", 25),
    ("java/lang/Byte", 26),
    ("java/lang/Short", 27),
    ("java/lang/Character", 28),
    ("java/lang/Integer", 29),
    ("java/lang/Long", 30),
    ("java/lang/Float", 31),
    ("java/lang/Double", 32),
    ("java/lang/Boolean", 33),
    ("java/lang/Void", 34),
    ("java/lang/AssertionError", 35),
    ("java/lang/Cloneable", 36),
    ("java/io/Serializable", 37),
    ("java/lang/Iterable", 38),
    ("java/util/Iterator", 39),
    ("java/lang/StringBuilder", 40),
    ("java/lang/Enum", 41),
    ("java/lang/IllegalArgumentException", 42),
    ("java/io/PrintStream", 53),
    ("java/io/IOException", 58),
    ("java/util/Collection", 59),
    ("java/lang/AutoCloseable", 62),
    ("java/util/Objects", 74),
    ("java/util/Map", 91),
    ("java/util/List", 92),
    ("java/lang/Record", 93),
];

fn prim_id(p: PrimitiveType) -> u32 {
    match p {
        PrimitiveType::Char => 2,
        PrimitiveType::Byte => 3,
        PrimitiveType::Short => 4,
        PrimitiveType::Boolean => T_BOOLEAN,
        PrimitiveType::Long => T_LONG,
        PrimitiveType::Double => T_DOUBLE,
        PrimitiveType::Float => T_FLOAT,
        PrimitiveType::Int => T_INT,
    }
}

fn numeric(id: u32) -> bool {
    matches!(id, 2 | 3 | 4 | 7 | 8 | 9 | 10)
}

fn integral(id: u32) -> bool {
    matches!(id, 2 | 3 | 4 | 7 | 10)
}

fn promote(a: u32, b: u32) -> u32 {
    if a == T_DOUBLE || b == T_DOUBLE {
        T_DOUBLE
    } else if a == T_FLOAT || b == T_FLOAT {
        T_FLOAT
    } else if a == T_LONG || b == T_LONG {
        T_LONG
    } else {
        T_INT
    }
}

fn unary_promote(a: u32) -> u32 {
    if a == T_LONG { T_LONG } else { T_INT }
}

fn signature(op: SyntaxKind, l: u32, r: u32) -> Option<(u32, u32, u32)> {
    match op {
        PLUS | PLUSEQ if l == T_STRING || r == T_STRING => {
            let own = |x: u32| matches!(x, 1..=5 | 7..=12).then_some(x);
            Some((own(l)?, own(r)?, T_STRING))
        }
        PLUS | PLUSEQ | MINUS | MINUSEQ | STAR | STAREQ | SLASH | SLASHEQ | PERCENT | PERCENTEQ
            if numeric(l) && numeric(r) =>
        {
            let p = promote(l, r);
            Some((p, p, p))
        }
        SHL | SHLEQ | SHR | SHREQ | USHR | USHREQ if integral(l) && integral(r) => {
            Some((unary_promote(l), unary_promote(r), unary_promote(l)))
        }
        LT | LTEQ | GT | GTEQ if numeric(l) && numeric(r) => {
            let p = promote(l, r);
            Some((p, p, T_BOOLEAN))
        }
        AMP | AMPEQ | PIPE | PIPEEQ | CARET | CARETEQ if l == T_BOOLEAN && r == T_BOOLEAN => {
            Some((T_BOOLEAN, T_BOOLEAN, T_BOOLEAN))
        }
        AMP | AMPEQ | PIPE | PIPEEQ | CARET | CARETEQ if integral(l) && integral(r) => {
            let p = promote(l, r);
            Some((p, p, p))
        }
        EQ2 | NEQ if numeric(l) && numeric(r) => {
            let p = promote(l, r);
            Some((p, p, T_BOOLEAN))
        }
        EQ2 | NEQ if l == T_BOOLEAN && r == T_BOOLEAN => Some((T_BOOLEAN, T_BOOLEAN, T_BOOLEAN)),
        EQ2 | NEQ if l == T_NULL && r == T_NULL => Some((T_NULL, T_NULL, T_BOOLEAN)),
        _ => None,
    }
}

pub(crate) fn outermost_paren(node: &SyntaxNode) -> SyntaxNode {
    let mut n = node.clone();
    while let Some(p) = n.parent().filter(|p| p.kind() == PAREN_EXPR) {
        n = p;
    }
    n
}

pub(crate) fn cast_node(e: &SyntaxNode) -> Option<SyntaxNode> {
    let mut n = e.clone();
    loop {
        match n.kind() {
            PAREN_EXPR => n = n.children().find(|c| ast::Expr::can_cast(c.kind()))?,
            CAST_EXPR => return Some(n),
            _ => return None,
        }
    }
}

fn array_to_interface(s: &Type, t: &Type, object: ClassId) -> bool {
    match (s, t) {
        (Type::Array(s), Type::Array(t)) => array_to_interface(s, t, object),
        (Type::Array(_), Type::Class(c)) => c.class != object,
        _ => false,
    }
}

fn stripped(e: &SyntaxNode) -> SyntaxNode {
    let mut n = e.clone();
    while n.kind() == PAREN_EXPR {
        match n.children().find(|c| ast::Expr::can_cast(c.kind())) {
            Some(c) => n = c,
            None => break,
        }
    }
    n
}

enum Context {
    Disabled,
    Own,
    Assigned,
    Returned,
    LambdaReturn,
    FieldReceiver,
    Unary,
    Enclosing(ast::NewExpr),
}

fn in_elided_lambda(node: &SyntaxNode) -> Option<bool> {
    for a in node.ancestors().skip(1) {
        match a.kind() {
            LAMBDA_EXPR => {
                let l = ast::LambdaExpr::cast(a)?;
                return Some(!l.parameters().is_empty() && !l.has_explicit_types());
            }
            METHOD_DECL | CONSTRUCTOR_DECL | CLASS_BODY | INITIALIZER => return None,
            _ => {}
        }
    }
    None
}

fn context(outer: &SyntaxNode) -> Context {
    let Some(p) = outer.parent() else {
        return Context::Own;
    };
    let is = |e: Option<ast::Expr>| e.is_some_and(|e| e.syntax() == outer);
    match p.kind() {
        CAST_EXPR | ARG_LIST => Context::Disabled,
        METHOD_CALL if is(ast::MethodCall::cast(p.clone()).and_then(|m| m.receiver())) => {
            Context::Disabled
        }
        ARRAY_ACCESS if is(ast::ArrayAccess::cast(p.clone()).and_then(|a| a.array())) => {
            let null = |n: SyntaxNode| {
                let innermost = std::iter::successors(cast_node(&n), |c| {
                    let inner = ast::CastExpr::cast(c.clone()).and_then(|c| c.expr());
                    inner.and_then(|e| cast_node(e.syntax()))
                });
                let innermost = innermost.last().and_then(ast::CastExpr::cast);
                let inner = innermost.and_then(|c| c.expr());
                inner.is_some_and(|e| stripped(e.syntax()).text() == "null")
            };
            match null(outer.clone()) {
                true => Context::Disabled,
                false => Context::Own,
            }
        }
        FIELD_ACCESS if is(ast::FieldAccess::cast(p.clone()).and_then(|f| f.receiver())) => {
            Context::FieldReceiver
        }
        BINARY_EXPR => match ast::BinaryExpr::cast(p).and_then(|b| b.op()) {
            Some(AMP2 | PIPE2) => Context::Own,
            _ => Context::Disabled,
        },
        PREFIX_EXPR => match ast::PrefixExpr::cast(p).and_then(|e| e.op()) {
            Some(MINUS | PLUS | TILDE | BANG) => Context::Unary,
            _ => Context::Own,
        },
        ASSIGN_EXPR => {
            let a = ast::AssignExpr::cast(p);
            let rhs = is(a.as_ref().and_then(|a| a.rhs()));
            match a.and_then(|a| a.op()) {
                Some(EQ) if rhs => Context::Assigned,
                Some(_) if rhs => Context::Disabled,
                _ => Context::Own,
            }
        }
        CONDITIONAL_EXPR => {
            if is(ast::ConditionalExpr::cast(p).and_then(|c| c.condition())) {
                Context::Own
            } else {
                Context::Disabled
            }
        }
        NEW_EXPR => match ast::NewExpr::cast(p) {
            Some(n) if is(n.outer()) => Context::Enclosing(n),
            _ => Context::Own,
        },
        VARIABLE_DECLARATOR => Context::Assigned,
        RETURN_STMT => match in_elided_lambda(&p) {
            Some(true) => Context::LambdaReturn,
            _ => Context::Returned,
        },
        LAMBDA_EXPR => {
            let elided = ast::LambdaExpr::cast(p)
                .is_some_and(|l| !l.parameters().is_empty() && !l.has_explicit_types());
            if elided {
                Context::LambdaReturn
            } else {
                Context::Returned
            }
        }
        SWITCH_RULE | YIELD_STMT => Context::Returned,
        EXPR_STMT if p.parent().is_some_and(|r| r.kind() == SWITCH_RULE) => Context::Returned,
        _ => Context::Own,
    }
}

pub(crate) fn qualified_name(node: &SyntaxNode) -> bool {
    match node.kind() {
        NAME_EXPR => true,
        FIELD_ACCESS => ast::FieldAccess::cast(node.clone())
            .and_then(|f| f.receiver())
            .is_some_and(|r| qualified_name(r.syntax())),
        _ => false,
    }
}

fn first_variable(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Field { receiver, .. }
            if matches!(
                receiver.kind,
                ExprKind::Field { .. }
                    | ExprKind::StaticField { .. }
                    | ExprKind::Local(_)
                    | ExprKind::Captured { .. }
            ) =>
        {
            first_variable(receiver)
        }
        _ => e,
    }
}

impl Attr<'_, '_> {
    pub(crate) fn ecj_merged_branches(&self, e: &Expr) -> Option<Type> {
        let ExprKind::Conditional {
            then, otherwise, ..
        } = &e.kind
        else {
            return None;
        };
        let types = self.types().mt?;
        let branches = [then, otherwise].map(|b| types.capture(&b.ty));
        let wild = |t: &Type| matches!(t, Type::Class(c) if !c.args.is_empty());
        let super_bounded = [then, otherwise].iter().any(|b| {
            let Type::Class(c) = &b.ty else {
                return false;
            };
            let mut args = c.args.iter();
            args.any(|a| matches!(a, Type::Wildcard(w) if matches!(**w, Wildcard::Super(_))))
        });
        if !super_bounded || !branches.iter().all(wild) {
            return None;
        }
        let merged = types.lub(&branches);
        (merged.class_id().is_some() && merged.class_id() == e.ty.class_id()).then_some(merged)
    }

    pub(crate) fn ecj_unchecked_bounds(&self, cand: &Cand) -> bool {
        fn bind<'t>(declared: &Type, actual: &'t Type, found: &mut Vec<(TypeVarId, &'t Type)>) {
            match (declared, actual) {
                (Type::TypeVar(v), actual) => found.push((*v, actual)),
                (Type::Array(d), Type::Array(a)) => bind(d, a, found),
                (Type::Wildcard(d), Type::Wildcard(a)) => match (&**d, &**a) {
                    (Wildcard::Extends(d), Wildcard::Extends(a))
                    | (Wildcard::Super(d), Wildcard::Super(a)) => bind(d, a, found),
                    _ => {}
                },
                (Type::Class(d), Type::Class(a)) if d.class == a.class => {
                    for (d, a) in d.args.iter().zip(a.args.iter()) {
                        bind(d, a, found);
                    }
                }
                _ => {}
            }
        }
        let Some(info) = cand.method.and_then(|m| self.model().method(m)) else {
            return false;
        };
        let parameterized = |v: &TypeVarId| {
            self.model().type_var_info(*v).is_some_and(|var| {
                let mut bounds = var.bounds();
                bounds.any(crate::enter::needs_signature)
            })
        };
        if !info.type_params.iter().any(parameterized) {
            return false;
        }
        let mut found = Vec::new();
        for (declared, actual) in info.params.iter().zip(cand.params.iter()) {
            bind(declared, actual, &mut found);
        }
        found.iter().any(|(v, actual)| {
            info.type_params.contains(v)
                && self.model().type_var_info(*v).is_some_and(|var| {
                    let mut bounds = var.bounds();
                    bounds.any(|bound| self.is_unchecked_conversion(actual, bound))
                })
        })
    }

    pub(crate) fn ecj_forced_to_be_raw(&self, e: &Expr, node: &SyntaxNode) -> bool {
        self.cx.sources.options.ecj.avoidable_generics_only
            && !matches!(node.kind(), merapi_syntax::SyntaxKind::CAST_EXPR)
            && self.ecj_forced_expr(e, node)
    }

    fn ecj_forced_expr(&self, e: &Expr, node: &SyntaxNode) -> bool {
        let node = &stripped(node);
        match &e.kind {
            ExprKind::CheckCast(e) | ExprKind::NullCheck(e) | ExprKind::Seq { then: e, .. } => {
                self.ecj_forced_expr(e, node)
            }
            ExprKind::Conditional {
                then, otherwise, ..
            } => ast::ConditionalExpr::cast(node.clone()).is_some_and(|c| {
                let forced = |e: &Expr, n: Option<ast::Expr>| {
                    n.is_some_and(|n| self.ecj_forced_to_be_raw(e, n.syntax()))
                };
                forced(then, c.then_expr()) || forced(otherwise, c.else_expr())
            }),
            ExprKind::Field { .. }
                if qualified_name(node) && !std::ptr::eq(first_variable(e), e) =>
            {
                self.ecj_forced_expr(first_variable(e), node)
            }
            ExprKind::Invoke { method, .. } => {
                let sources = self.cx.sources;
                let declares = |c: ClassId| {
                    let info = self.model().complete(c);
                    info.is_ok_and(|i| i.methods.iter().any(|m| m.name == method.name))
                };
                let site = Type::class(method.owner);
                let closure = self.types().mt.map(|mt| mt.closure(&site));
                let declaring = closure
                    .iter()
                    .flat_map(|c| c.iter())
                    .filter_map(|t| t.class_id())
                    .find(|c| declares(*c))
                    .unwrap_or(method.owner);
                sources
                    .class_index(declaring)
                    .is_none_or(|i| sources.files[sources.classes()[i].file].file != self.cx.file)
            }
            ExprKind::StaticField { field, .. } | ExprKind::Field { field, .. } => {
                let declares = |c: ClassId| {
                    let info = self.model().complete(c);
                    info.is_ok_and(|i| i.fields.iter().any(|f| f.name == field.name))
                };
                self.types().is_raw(&e.ty)
                    && (field.owner != self.cx.class
                        || !declares(self.cx.class)
                        || crate::enter::needs_signature(&self.cx.this_type))
            }
            ExprKind::Local(local) => self
                .locals
                .get(local.0 as usize)
                .is_some_and(|l| self.types().is_raw(&l.ty) && self.ecj_forced_parameter(l.pos)),
            _ => false,
        }
    }

    fn ecj_forced_parameter(&self, pos: TextSize) -> bool {
        let root = self.cx.sources.class_node(self.cx.index);
        let root = root.and_then(|n| n.ancestors().last());
        let token = root.and_then(|r| r.token_at_offset(pos).right_biased());
        token
            .and_then(|t| t.parent_ancestors().find_map(ast::Parameter::cast))
            .is_some_and(|p| self.ecj_raw_in_supertype(p.syntax()))
    }

    pub(crate) fn ecj_raw_in_supertype(&self, declared: &SyntaxNode) -> bool {
        let Some(types) = self.types().mt else {
            return false;
        };
        let parameter = ast::Parameter::cast(declared.clone());
        let method = declared.ancestors().find_map(ast::MethodDecl::cast);
        let Some((name, method)) = method.and_then(|m| Some((m.name()?, m))) else {
            return false;
        };
        let name = ast::token_name(&name).to_string();
        let parameters: Vec<_> = method
            .parameters()
            .iter()
            .flat_map(|p| p.params())
            .collect();
        let index = parameters
            .iter()
            .position(|p| Some(p) == parameter.as_ref());
        if index.is_none() && parameter.is_some() {
            return false;
        }
        fn leaf(t: &Type) -> &Type {
            match t {
                Type::Array(e) => leaf(e),
                _ => t,
            }
        }
        let closure = types.closure(&types.declared_type(self.cx.class));
        let supers = closure.iter().filter_map(|t| t.class_id());
        supers.filter(|c| *c != self.cx.class).any(|c| {
            self.model().complete(c).is_ok_and(|info| {
                info.methods.iter().any(|m| {
                    m.name.as_str() == name
                        && m.params.len() == parameters.len()
                        && self
                            .types()
                            .is_raw(leaf(index.map_or(&m.ret, |i| &m.params[i])))
                })
            })
        })
    }

    fn ecj_id(&self, t: &Type) -> u32 {
        match t {
            Type::Primitive(p) => prim_id(*p),
            Type::Void => 6,
            Type::Null => T_NULL,
            Type::Class(c) if c.args.is_empty() => {
                let name = self.model().class_name(c.class);
                WELL_KNOWN
                    .iter()
                    .find(|(n, _)| *n == name.as_str())
                    .map_or(NO_ID, |(_, id)| *id)
            }
            _ => NO_ID,
        }
    }

    fn ecj_boxing(&self, t: &Type) -> Type {
        match t {
            Type::Primitive(p) => self.syms().boxed(*p),
            _ => match self.unboxed(t) {
                Some(p) => Type::Primitive(p),
                None => t.clone(),
            },
        }
    }

    fn ecj_compatible(&self, s: &Type, t: &Type) -> bool {
        match (s, t) {
            (Type::Primitive(a), Type::Primitive(b)) => a == b || crate::types::prim_widens(*a, *b),
            (Type::Primitive(_), _) | (_, Type::Primitive(_)) => false,
            _ => self.types().is_subtype(s, t) || self.is_unchecked_conversion(s, t),
        }
    }

    fn ecj_parameterized(t: &Type) -> bool {
        match t {
            Type::Class(c) => {
                !c.args.is_empty() || c.outer.as_ref().is_some_and(Self::ecj_parameterized)
            }
            _ => false,
        }
    }

    fn ecj_bounded_by_object(&self, t: &Type) -> bool {
        match t {
            Type::TypeVar(v) => self.model().type_var_info(*v).is_some_and(|info| {
                let class = info.class_bound.as_ref();
                class.is_none_or(|b| self.ecj_bounded_by_object(b))
            }),
            _ => t.class_id() == Some(self.syms().object),
        }
    }

    fn ecj_ref_tagged(&self, s: &Type, t: &Type, leaf: &Type) -> bool {
        let types = self.types();
        match (s, t) {
            (Type::Null, _) => true,
            (Type::Class(c), Type::Class(o)) if o.class == self.syms().object => {
                types.is_interface(c.class) || !Self::ecj_parameterized(s)
            }
            (_, Type::Intersection(i)) => {
                let mut components = i.explicit_components().iter();
                components.any(|c| self.ecj_ref_tagged(s, c, leaf))
            }
            (Type::Array(_), _) if types.is_same_type(s, t) => true,
            (Type::Array(se), Type::Array(te)) => {
                if se.is_primitive() || te.is_primitive() {
                    false
                } else {
                    self.ecj_ref_tagged(se, te, leaf)
                }
            }
            (Type::Array(_), Type::Class(c)) => c.class == self.syms().object,
            (Type::Array(_), Type::TypeVar(_)) => self.ecj_bounded_by_object(t),
            (Type::Array(_), _) => false,
            (Type::Intersection(i), _) => {
                i.components.iter().any(|c| self.ecj_ref_tagged(c, t, leaf))
            }
            (_, Type::Class(c)) => {
                let Some(m) = types.as_super(s, c.class) else {
                    return false;
                };
                types.is_same_type(&m, t)
                    && types.is_same_type(&m, leaf)
                    && (!Self::ecj_parameterized(s) || types.is_same_type(s, t))
            }
            (Type::Class(c), Type::TypeVar(_)) => {
                types.is_interface(c.class) && self.ecj_bounded_by_object(t)
            }
            _ => types.is_same_type(s, t) && types.is_same_type(t, leaf),
        }
    }

    fn ecj_tagged(&self, s: &Type, t: &Type) -> bool {
        match (s, t) {
            (Type::Error, _) | (_, Type::Error) => false,
            (Type::Primitive(a), Type::Primitive(b)) => a == b || crate::types::prim_widens(*a, *b),
            (_, Type::Primitive(b)) => self
                .unboxed(s)
                .is_some_and(|a| a == *b || crate::types::prim_widens(a, *b)),
            (Type::Primitive(a), _) => self.types().is_subtype(&self.syms().boxed(*a), t),
            _ => {
                let mut leaf = t;
                while let Type::Array(e) = leaf {
                    leaf = e;
                }
                self.ecj_ref_tagged(s, t, leaf)
            }
        }
    }

    pub(crate) fn ecj_cast_name(&self, t: &Type) -> String {
        match t {
            Type::Null => "null".to_string(),
            Type::Intersection(i) => {
                let mut comps: Vec<&Type> = i.explicit_components().iter().collect();
                let is_class =
                    |t: &Type| t.class_id().is_some_and(|c| !self.types().is_interface(c));
                if !comps.first().is_some_and(|t| is_class(t)) {
                    comps.sort_by_cached_key(|t| {
                        let class = t.class_id().map(|c| self.model().class_name(c));
                        let name = class.map(|n| n.as_str().replace(['/', '$'], "."));
                        (!is_class(t), name, self.display(t))
                    });
                }
                comps
                    .iter()
                    .map(|c| self.ecj_cast_name(c))
                    .collect::<Vec<_>>()
                    .join(" & ")
            }
            _ => {
                let s = self.ecj_captured_type(t);
                if s.is_empty() { self.display(t) } else { s }
            }
        }
    }

    fn ecj_unnecessary(&mut self, note: &EcjCast, guarded: bool) {
        if note.poly {
            return;
        }
        let args = [
            self.ecj_cast_name(&note.inner),
            self.ecj_cast_name(&note.target),
        ];
        let mark = self.diags.len();
        self.warn(
            "cast",
            crate::ecj_messages::UNNECESSARY_CAST,
            note.at,
            &args,
        );
        if guarded
            && self.diags.len() > mark
            && let Some(d) = self.diags.last_mut()
        {
            d.cast_mismatch_guards = true;
        }
    }

    pub(crate) fn ecj_char_array_operand(&mut self, l: &Type, r: &Type, node: &SyntaxNode) {
        let chars =
            |t: &Type| matches!(t, Type::Array(e) if **e == Type::Primitive(PrimitiveType::Char));
        let (left, right) = (chars(l), chars(r));
        if !left && !right || self.speculative {
            return;
        }
        let Some(binary) = ast::BinaryExpr::cast(node.clone()) else {
            return;
        };
        let operand = if left { binary.lhs() } else { binary.rhs() };
        if let Some(operand) = operand {
            let range = crate::unused::trimmed_range(operand.syntax());
            self.diags.push(
                Diagnostic::warning(crate::ecj_messages::CHAR_ARRAY_IN_CONCATENATION)
                    .at(Span::new(self.cx.file, range)),
            );
        }
    }

    pub(crate) fn ecj_unnecessary_instanceof(&mut self, s: &Type, t: &Type, range: TextRange) {
        if !self.speculative
            && s.is_reference()
            && t.is_reference()
            && *s != Type::Null
            && !crate::enter::mentions_unresolved_class(self.model(), s)
            && !crate::enter::mentions_unresolved_class(self.model(), t)
            && !matches!(s, Type::Intersection(_))
            && !array_to_interface(s, t, self.syms().object)
            && match self.types().is_reifiable(t) {
                true => self.types().is_subtype(s, t),
                false => !crate::types::has_wildcard(s) && self.ecj_tagged(s, t),
            }
        {
            let shown = match (s, t) {
                (Type::Array(_), Type::Array(element)) if s != t => element,
                _ => t,
            };
            let captured = self.ecj_direct_capture(s);
            let args = [self.ecj_cast_name(&captured), self.ecj_cast_name(shown)];
            let at = Span::new(self.cx.file, range);
            self.warn(
                "cast",
                crate::ecj_messages::UNNECESSARY_INSTANCEOF,
                at,
                &args,
            );
        }
    }

    pub(crate) fn casting(&mut self) -> &mut Casting {
        self.ecj_casting.get_or_insert_default()
    }

    pub(crate) fn ecj_take_expected(&mut self, pos: TextSize) -> Option<Type> {
        self.ecj_casting.as_mut()?.expected.remove(&pos)
    }

    fn ecj_inferred_at(&self, call: &SyntaxNode) -> Option<&(Type, bool)> {
        self.ecj_casting.as_ref()?.inferred.get(&start(call))
    }

    pub(crate) fn ecj_cast_of(&self, e: &SyntaxNode) -> Option<EcjCast> {
        let casting = self.ecj_casting.as_ref()?;
        if casting.casts.is_empty() {
            return None;
        }
        let n = cast_node(e)?;
        casting.casts.get(&start(&n)).cloned()
    }

    pub(crate) fn ecj_expect(&mut self, e: &ast::Expr, target: &Type) {
        if let Some(n) = cast_node(e.syntax()) {
            self.casting().expected.insert(start(&n), target.clone());
        }
    }

    fn ecj_cast_indirect(
        &self,
        inner: &SyntaxNode,
        target: &Type,
        expected: Option<&Type>,
    ) -> bool {
        let inner = stripped(inner);
        if inner.kind() == METHOD_CALL
            && let Some((ret, _)) = self.ecj_inferred_at(&inner)
        {
            match expected {
                None => return true,
                Some(e) if !self.ecj_compatible(ret, e) => return true,
                _ => {}
            }
        }
        matches!(expected, Some(e) if target.is_primitive() && !self.ecj_compatible(target, e))
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn ecj_cast(
        &mut self,
        node: &SyntaxNode,
        inner_node: &ast::Expr,
        inner: &Type,
        target: &Type,
        unchecked: bool,
        disabled: bool,
    ) {
        if !self.cx.sources.options.ecj.active {
            return;
        }
        let pos = start(node);
        let expected = self.ecj_take_expected(pos);
        if !self.cx.sources.options.ecj.unnecessary_type_check {
            return;
        }
        let captured = self.types().mt.map(|mt| mt.capture(inner));
        let inner = captured.as_ref().unwrap_or(inner);
        let outer = outermost_paren(node);
        let locked = outer
            .parent()
            .is_some_and(|p| p.kind() == SYNCHRONIZED_STMT);
        let shown = match outer.first_child().filter(|_| locked && outer != *node) {
            Some(inner) => inner,
            None => outer.clone(),
        };
        let at = Span::new(self.cx.file, crate::unused::trimmed_range(&shown));
        let functional = crate::lambda::is_functional_expr(inner_node);
        let note = EcjCast {
            inner: inner.clone(),
            target: target.clone(),
            tagged: self.ecj_tagged(inner, target),
            poly: functional,
            at,
        };
        if let Some(nested) = self.ecj_cast_of(inner_node.syntax()) {
            self.ecj_cast_cast(&nested, target);
        }
        let var_local = outer.parent().is_some_and(|d| {
            d.kind() == VARIABLE_DECLARATOR
                && d.parent()
                    .filter(|l| l.kind() == LOCAL_VAR_DECL)
                    .and_then(|l| l.children().find_map(ast::Type::cast))
                    .is_some_and(|t| t.syntax().text().to_string().trim() == "var")
        });
        let tested = outer
            .parent()
            .is_some_and(|p| p.kind() == INSTANCEOF_EXPR && Self::ecj_parameterized(inner));
        let own_disabled = tested
            || disabled
            || functional
            || (var_local && !self.types().is_same_type(inner, target));
        let ctx = context(&outer);
        let own = |a: &Self| {
            note.tagged
                && !own_disabled
                && !unchecked
                && !a.ecj_cast_indirect(inner_node.syntax(), target, expected.as_ref())
        };
        match ctx {
            Context::Disabled => {}
            Context::Own => {
                if own(self) {
                    self.ecj_unnecessary(&note, true);
                }
            }
            Context::Assigned | Context::Returned => {
                if own(self) {
                    self.ecj_unnecessary(&note, true);
                } else if !note.tagged
                    && (matches!(ctx, Context::Assigned) || !own_disabled)
                    && let Some(e) = &expected
                    && !target.is_primitive()
                    && !matches!(inner, Type::Error)
                    && !matches!(e, Type::Error)
                    && self.ecj_compatible(inner, e)
                {
                    self.ecj_unnecessary(&note, true);
                }
            }
            Context::LambdaReturn => {
                if note.tagged
                    && let Some(e) = &expected
                    && self.types().is_same_type(inner, e)
                {
                    self.ecj_unnecessary(&note, true);
                }
            }
            Context::FieldReceiver => {
                if self.types().is_same_type(inner, target) {
                    self.ecj_unnecessary(&note, false);
                }
            }
            Context::Unary => {
                if (note.tagged || !target.is_primitive())
                    && self.ecj_id(inner) == self.ecj_id(target)
                {
                    self.ecj_unnecessary(&note, false);
                }
            }
            Context::Enclosing(n) => self.ecj_enclosing_cast(&note, &n),
        }
        self.casting().casts.insert(pos, note);
    }

    pub(crate) fn ecj_illegal_cast(&mut self, node: &SyntaxNode, inner: &Type, target: &Type) {
        if !self.cx.sources.options.ecj.active {
            return;
        }
        let pos = start(node);
        let Some(expected) = self.ecj_take_expected(pos) else {
            return;
        };
        let outer = outermost_paren(node);
        if !matches!(context(&outer), Context::Assigned)
            || target.is_primitive()
            || !self.ecj_compatible(inner, &expected)
        {
            return;
        }
        let note = EcjCast {
            inner: inner.clone(),
            target: target.clone(),
            tagged: false,
            poly: false,
            at: Span::new(self.cx.file, crate::unused::trimmed_range(&outer)),
        };
        self.ecj_unnecessary(&note, true);
    }

    fn ecj_cast_cast(&mut self, nested: &EcjCast, outer_target: &Type) {
        if !nested.tagged {
            return;
        }
        let mut inner = nested.inner.clone();
        if let Some(p) = self.unboxed(&inner) {
            inner = Type::Primitive(p);
        }
        let loses = match self.ecj_id(&nested.target) {
            T_FLOAT | 31 => matches!(self.ecj_id(&inner), T_INT | T_LONG),
            T_DOUBLE | 32 => self.ecj_id(&inner) == T_LONG,
            _ => false,
        };
        if loses {
            return;
        }
        let s = &nested.inner;
        let ok = match (s, outer_target) {
            (Type::Primitive(a), Type::Primitive(b)) => {
                (*a == PrimitiveType::Boolean) == (*b == PrimitiveType::Boolean)
            }
            (Type::Primitive(a), t) => self.types().is_subtype(&self.syms().boxed(*a), t),
            (s, Type::Primitive(b)) => match self.unboxed(s) {
                Some(a) => a == *b || crate::types::prim_widens(a, *b),
                None => self.types().is_castable(s, &self.syms().boxed(*b)),
            },
            (s, t) => self.types().is_castable(s, t),
        };
        if ok {
            self.ecj_unnecessary(nested, false);
        }
    }

    fn ecj_enclosing_cast(&mut self, note: &EcjCast, n: &ast::NewExpr) {
        if self.types().is_same_type(&note.inner, &note.target) {
            self.ecj_unnecessary(note, false);
            return;
        }
        let (Some(inner), Some(target)) = (note.inner.class_id(), note.target.class_id()) else {
            return;
        };
        let Some(name) = n
            .ty()
            .and_then(|t| t.syntax().last_token())
            .map(|t| t.text().to_string())
        else {
            return;
        };
        let member = self.cx.scope.member_type(target, &name);
        if member.is_some() && self.cx.scope.member_type(inner, &name) == member {
            self.ecj_unnecessary(note, false);
        }
    }

    pub(crate) fn ecj_operand_casts(
        &mut self,
        op: SyntaxKind,
        l: &ast::Expr,
        lt: &Type,
        r: &ast::Expr,
        rt: &Type,
    ) {
        let left = self.ecj_cast_of(l.syntax());
        let right = self.ecj_cast_of(r.syntax());
        if left.is_none() && right.is_none() {
            return;
        }
        if matches!(lt, Type::Error) || matches!(rt, Type::Error) {
            return;
        }
        if matches!(op, EQ2 | NEQ) {
            let base = |t: &Type| t.is_primitive() || matches!(t, Type::Null);
            let (mut l2, mut r2) = (lt.clone(), rt.clone());
            if lt.is_primitive() {
                if !base(rt) {
                    r2 = self.ecj_boxing(rt);
                }
            } else if rt.is_primitive() {
                l2 = self.ecj_boxing(lt);
            }
            if base(&l2) && base(&r2) {
                let (li, ri) = (self.ecj_id(&l2), self.ecj_id(&r2));
                if let Some(sig) = signature(op, li, ri) {
                    self.ecj_argument_operands(op, sig, left, li, right, ri);
                }
                return;
            }
            let lu = left.as_ref().filter(|n| n.tagged);
            let ru = right.as_ref().filter(|n| n.tagged);
            if lu.is_none() && ru.is_none() {
                return;
            }
            let al = lu.map_or(&l2, |n| &n.inner).clone();
            let ar = ru.map_or(&r2, |n| &n.inner).clone();
            let needed = |a: &Type, b: &Type| Self::ecj_parameterized(a) && base(b);
            if needed(&al, &ar) || needed(&ar, &al) {
                return;
            }
            let castable = |s: &Type, t: &Type| {
                !s.is_primitive() && !t.is_primitive() && self.types().is_castable(s, t)
            };
            if castable(&al, &ar) || castable(&ar, &al) {
                if let Some(n) = lu {
                    self.ecj_unnecessary(n, false);
                }
                if let Some(n) = ru {
                    self.ecj_unnecessary(n, false);
                }
            }
            return;
        }
        let mut li = self.ecj_id(lt);
        let mut ri = self.ecj_id(rt);
        if !lt.is_primitive() && ri != T_STRING && ri != T_NULL {
            li = self.ecj_id(&self.ecj_boxing(lt));
        }
        if !rt.is_primitive() && li != T_STRING && li != T_NULL {
            ri = self.ecj_id(&self.ecj_boxing(rt));
        }
        if li > 15 || ri > 15 {
            if li == T_STRING {
                ri = T_OBJECT;
            } else if ri == T_STRING {
                li = T_OBJECT;
            } else {
                return;
            }
        }
        if let Some(sig) = signature(op, li, ri) {
            self.ecj_argument_operands(op, sig, left, li, right, ri);
        }
    }

    pub(crate) fn ecj_compound_cast(
        &mut self,
        op: SyntaxKind,
        lt: &Type,
        r: &ast::Expr,
        rt: &Type,
    ) {
        let Some(right) = self.ecj_cast_of(r.syntax()) else {
            return;
        };
        let mut lhs = lt.clone();
        let mut expr = rt.clone();
        let (lt_id, rt_id) = (self.ecj_id(lt), self.ecj_id(rt));
        if !lt.is_primitive() && rt_id != T_STRING && rt_id != T_NULL {
            lhs = self.ecj_boxing(lt);
        }
        let lhs_id = self.ecj_id(&lhs);
        if !rt.is_primitive() && lhs_id != T_STRING && lhs_id != T_NULL {
            expr = self.ecj_boxing(rt);
        }
        let mut expr_id = self.ecj_id(&expr);
        if lhs_id > 15 || expr_id > 15 {
            if lhs_id != T_STRING {
                return;
            }
            expr_id = T_OBJECT;
        }
        if let Some(sig) = signature(op, lhs_id, expr_id) {
            self.ecj_argument_operands(op, sig, None, lt_id, Some(right), rt_id);
        }
    }

    fn ecj_argument_operands(
        &mut self,
        op: SyntaxKind,
        sig: (u32, u32, u32),
        left: Option<EcjCast>,
        lid: u32,
        right: Option<EcjCast>,
        rid: u32,
    ) {
        let boxing = !matches!(op, EQ2 | NEQ);
        let mut sides = [(left, lid, false), (right, rid, false)];
        let mut alt = [lid, rid];
        for (k, (note, id, is_cast)) in sides.iter_mut().enumerate() {
            let Some(n) = note.as_ref() else {
                continue;
            };
            if !n.tagged && n.target.is_primitive() {
                continue;
            }
            if matches!(n.inner, Type::Error) {
                return;
            }
            let a = self.ecj_id(&n.inner);
            alt[k] = a;
            let identity = a == *id
                || if boxing {
                    self.ecj_id(&self.ecj_boxing(&n.inner)) == *id
                } else {
                    self.types().is_same_type(&n.inner, &n.target)
                };
            if identity {
                let n = n.clone();
                self.ecj_unnecessary(&n, false);
            } else if a == T_NULL {
                alt[k] = *id;
            } else {
                *is_cast = true;
            }
        }
        if !sides[0].2 && !sides[1].2 {
            return;
        }
        if alt[0] > 15 || alt[1] > 15 {
            if alt[0] == T_STRING {
                alt[1] = T_OBJECT;
            } else if alt[1] == T_STRING {
                alt[0] = T_OBJECT;
            } else {
                return;
            }
        }
        if signature(op, alt[0], alt[1]) == Some(sig) {
            for (note, _, is_cast) in sides {
                if is_cast && let Some(n) = note {
                    self.ecj_unnecessary(&n, false);
                }
            }
        }
    }

    fn ecj_overrides(&self, a: MethodId, b: MethodId) -> bool {
        let model = self.model();
        let (Some(ma), Some(mb)) = (model.method(a), model.method(b)) else {
            return false;
        };
        let (oa, ob) = (a.class, b.class);
        ma.name == mb.name
            && ma.params.len() == mb.params.len()
            && ma
                .params
                .iter()
                .zip(mb.params.iter())
                .all(|(x, y)| self.types().erasure(x) == self.types().erasure(y))
            && (self.types().is_subclass(oa, ob) || self.types().is_subclass(ob, oa))
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn ecj_call_casts(
        &mut self,
        receiver: Option<&ast::Expr>,
        site: Option<&Type>,
        at: TextSize,
        name: &str,
        targs: Option<&[Type]>,
        list: Option<ast::ArgList>,
        cands: &[Cand],
        cand: &Cand,
        args: &[Expr],
        types: &[ArgType<'_>],
    ) {
        let casting = self.ecj_casting.as_ref();
        if casting.is_none_or(|c| c.casts.is_empty()) {
            return;
        }
        if let Some(recv) = receiver
            && let Some(note) = self.ecj_cast_of(recv.syntax())
        {
            self.ecj_receiver_cast(&note, name, targs, cand, args);
        }
        let Some(list) = list else {
            return;
        };
        let nodes: Vec<ast::Expr> = list.args().collect();
        if nodes.len() != args.len() {
            return;
        }
        let mut alt: Option<Vec<Expr>> = None;
        let mut notes: Vec<Option<EcjCast>> = vec![None; nodes.len()];
        for (i, n) in nodes.iter().enumerate() {
            let Some(note) = self.ecj_cast_of(n.syntax()) else {
                continue;
            };
            if !note.tagged && note.target.is_primitive() {
                continue;
            }
            let inner = cast_node(n.syntax())
                .and_then(ast::CastExpr::cast)
                .and_then(|c| c.expr())
                .map(|e| stripped(e.syntax()));
            if inner.as_ref().is_some_and(|e| {
                matches!(
                    e.kind(),
                    LAMBDA_EXPR | METHOD_REF | CONDITIONAL_EXPR | SWITCH_EXPR
                ) || (e.kind() == METHOD_CALL
                    && self.ecj_inferred_at(e).is_some_and(|(_, poly)| *poly))
                    || (e.kind() == NEW_EXPR
                        && e.descendants().any(|d| {
                            d.kind() == TYPE_ARGUMENTS
                                && d.children().next().is_none()
                                && d.ancestors().nth(1).is_some_and(|a| a == *e)
                        }))
            }) {
                return;
            }
            if matches!(note.inner, Type::Error) {
                return;
            }
            if self.types().is_same_type(&note.inner, &args[i].ty) {
                self.ecj_unnecessary(&note, false);
            } else if matches!(note.inner, Type::Null)
                || note.target.is_primitive()
                    && cand
                        .params
                        .get(i)
                        .or(cand.params.last())
                        .is_some_and(|p| !p.is_primitive())
            {
                continue;
            } else {
                let alt = alt.get_or_insert_with(|| args.to_vec());
                alt[i].ty = note.inner.clone();
                notes[i] = Some(note);
            }
        }
        let Some(alt) = alt else {
            return;
        };
        if cand.infer || cand.method.is_none() {
            return;
        }
        let created = match site {
            Some(site @ Type::Class(c)) if name == "<init>" => {
                Some(self.ctor_candidates_for(site, c.class, None, false).0)
            }
            _ => None,
        };
        let cands = created.as_deref().map_or(cands, |c| c);
        let Selection::Found(index, selected) = self.select(cands, &alt) else {
            return;
        };
        let base = &cands[index];
        if base.method != cand.method {
            return;
        }
        let rival = |c: &Cand| {
            c.infer
                && c.method != cand.method
                && (c.params.len() == args.len() || c.varargs && cand.varargs)
                && self.ecj_applicable(site, c, &alt, &notes, types, selected)
        };
        if cands.iter().any(rival) || created.is_some() && cand.unchecked_infer {
            return;
        }
        if self.ecj_generic_method(base.method)
            && (self
                .ecj_casting
                .as_ref()
                .is_some_and(|c| c.generic_nested.contains(&u32::from(at)))
                || nodes.iter().any(crate::lambda::is_functional_expr)
                || !self.ecj_same_type_arguments(site, base, cand, &alt, &notes, types))
        {
            return;
        }
        if cand.varargs && cand.params.len() == args.len() {
            let last = args.len() - 1;
            let Some(Type::Array(elem)) = cand.params.last() else {
                return;
            };
            let dims = |t: &Type| {
                let mut d = 0;
                let mut t = t;
                while let Type::Array(e) = t {
                    d += 1;
                    t = e;
                }
                d
            };
            let lt = &alt[last].ty;
            if dims(cand.params.last().unwrap()) != dims(lt) {
                return;
            }
            if self.ecj_compatible(lt, elem) && self.ecj_compatible(lt, cand.params.last().unwrap())
            {
                return;
            }
        }
        for note in notes.into_iter().flatten() {
            if let Some(recv) = site
                && self.ecj_prevents_unlikely(&note.target, &note.inner, recv, name, cand)
            {
                continue;
            }
            self.ecj_unnecessary(&note, false);
        }
    }

    pub(crate) fn ecj_array_clone_cast(&mut self, receiver: &ast::Expr) {
        if let Some(note) = self.ecj_cast_of(receiver.syntax())
            && matches!(note.inner, Type::Array(_))
        {
            self.ecj_unnecessary(&note, false);
        }
    }

    pub(crate) fn ecj_generic_method(&self, method: Option<MethodId>) -> bool {
        let method = method.and_then(|m| self.model().method(m));
        method.is_some_and(|m| !m.type_params.is_empty())
    }

    fn ecj_applicable(
        &self,
        site: Option<&Type>,
        cand: &Cand,
        args: &[Expr],
        casts: &[Option<EcjCast>],
        types: &[ArgType<'_>],
        last: u8,
    ) -> bool {
        types.len() != args.len()
            || self
                .ecj_instantiation(site, cand, args, casts, types, last)
                .is_some()
    }

    fn ecj_instantiation<'d>(
        &self,
        site: Option<&Type>,
        base: &Cand,
        args: &[Expr],
        casts: &[Option<EcjCast>],
        types: &[ArgType<'d>],
        last: u8,
    ) -> Option<Instantiation<'d>> {
        let (site, mt, m) = (site?, self.types().mt?, base.method?);
        if types.len() != args.len() {
            return None;
        }
        let site = mt.capture(site);
        let uncast = casts.iter().zip(args).zip(types);
        let types: Vec<ArgType<'d>> = uncast
            .map(|((cast, arg), ty)| match cast {
                Some(_) => ArgType::Standalone(arg.ty.clone()),
                None => ty.clone(),
            })
            .collect();
        Phase::ALL.into_iter().take(last.into()).find_map(|phase| {
            let tried = !phase.varargs() || base.varargs;
            tried
                .then(|| mt.check_method(&site, m, &types, None, phase, Target::None))?
                .ok()
        })
    }

    fn ecj_same_type_arguments(
        &self,
        site: Option<&Type>,
        base: &Cand,
        cand: &Cand,
        args: &[Expr],
        casts: &[Option<EcjCast>],
        types: &[ArgType<'_>],
    ) -> bool {
        let info = base.method.and_then(|m| self.model().method(m));
        let captured = casts.iter().zip(args).enumerate().any(|(i, (cast, arg))| {
            let Some(info) = info.filter(|_| cast.is_some() && matches!(arg.ty, Type::Captured(_)))
            else {
                return false;
            };
            let variable = info
                .params
                .get(i)
                .filter(|t| matches!(t, Type::TypeVar(v) if info.type_params.contains(v)));
            variable.is_some_and(|v| info.params.iter().filter(|p| *p == v).count() == 1)
        });
        if captured {
            return false;
        }
        match self.ecj_instantiation(site, base, args, casts, types, 3) {
            Some(Instantiation::Done(i)) => {
                i.unchecked == cand.unchecked_infer
                    && i.method_type.params[..] == cand.params[..]
                    && (i.unchecked || i.method_type.ret == cand.ret)
            }
            _ => false,
        }
    }

    fn ecj_receiver_cast(
        &mut self,
        note: &EcjCast,
        name: &str,
        targs: Option<&[Type]>,
        cand: &Cand,
        args: &[Expr],
    ) {
        let inner = &note.inner;
        let owner = cand.owner;
        let class = match inner {
            Type::Array(_) => self.syms().object,
            _ => match self.types().erasure(inner).class_id() {
                Some(class) => class,
                None => return,
            },
        };
        let target = self.types().mt.map(|mt| mt.capture(&note.target));
        let declaring = target.and_then(|t| self.types().as_super(&t, owner));
        let Some(declaring) = declaring.filter(|d| self.ecj_compatible(inner, d)) else {
            return;
        };
        let generic = |c: ClassId| {
            self.model()
                .complete(c)
                .is_ok_and(|i| !i.type_params.is_empty())
        };
        if matches!(inner, Type::Class(c) if c.args.is_empty() && generic(c.class))
            && Self::ecj_parameterized(&declaring)
        {
            return;
        }
        let (cands, _) = self.method_candidates(inner, class, name, targs);
        let Selection::Found(i, _) = self.select(&cands, args) else {
            return;
        };
        let same = match (cands[i].method, cand.method) {
            (Some(a), Some(b)) => a == b || self.ecj_overrides(a, b),
            _ => false,
        };
        if same {
            self.ecj_unnecessary(note, true);
        }
    }

    pub(crate) fn ecj_record_inferred(&mut self, node: &SyntaxNode, cand: &Cand, explicit: bool) {
        if explicit || !self.cx.sources.options.ecj.unnecessary_type_check {
            return;
        }
        let Some(m) = cand.method.and_then(|m| self.model().method(m)) else {
            return;
        };
        if m.type_params.is_empty() {
            return;
        }
        let mut vars = Vec::new();
        self.types().collect_type_vars(&m.ret, &mut vars);
        let poly = vars.iter().any(|v| m.type_params.contains(v));
        let ret = m.ret.clone();
        self.casting().inferred.insert(start(node), (ret, poly));
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Dangerous {
    Contains,
    Remove,
    RemoveAll,
    ContainsAll,
    RetainAll,
    Get,
    ContainsKey,
    ContainsValue,
    IndexOf,
    LastIndexOf,
    Equals,
}

impl Dangerous {
    fn detect(name: &str) -> Option<Dangerous> {
        Some(match name {
            "contains" => Dangerous::Contains,
            "remove" => Dangerous::Remove,
            "removeAll" => Dangerous::RemoveAll,
            "containsAll" => Dangerous::ContainsAll,
            "retainAll" => Dangerous::RetainAll,
            "get" => Dangerous::Get,
            "containsKey" => Dangerous::ContainsKey,
            "containsValue" => Dangerous::ContainsValue,
            "indexOf" => Dangerous::IndexOf,
            "lastIndexOf" => Dangerous::LastIndexOf,
            "equals" => Dangerous::Equals,
            _ => return None,
        })
    }
}

impl Attr<'_, '_> {
    fn ecj_well_known(&self, name: &str) -> ClassId {
        self.model()
            .find_in_any_module(name)
            .unwrap_or_else(|| self.model().enter_class(ModuleId::UNNAMED, name))
    }

    fn ecj_type_arg(&self, recv: &Type, class: &str, index: usize) -> Option<Type> {
        let class = self.ecj_well_known(class);
        match self.types().as_super(recv, class)? {
            Type::Class(c) => c.args.get(index).cloned(),
            _ => None,
        }
    }

    fn ecj_unlikely_check(
        &self,
        arg: &Type,
        recv: &Type,
        name: &str,
        param: &Type,
    ) -> Option<(Dangerous, Type, Type)> {
        let object = self.syms().object;
        let collection = self.ecj_well_known("java/util/Collection");
        let param_class = self.types().erasure(param).class_id()?;
        if param_class != object && param_class != collection {
            return None;
        }
        let suspect = Dangerous::detect(name)?;
        let is = |class: &str| {
            let c = self.ecj_well_known(class);
            self.types().as_super(recv, c).is_some()
        };
        if is("java/util/Map") && param_class == object {
            let index = match suspect {
                Dangerous::ContainsKey | Dangerous::Get | Dangerous::Remove => Some(0),
                Dangerous::ContainsValue => Some(1),
                _ => None,
            };
            if let Some(i) = index
                && let Some(t) = self.ecj_type_arg(recv, "java/util/Map", i)
            {
                return Some((suspect, arg.clone(), t));
            }
        }
        if is("java/util/Collection") {
            if param_class == object {
                if matches!(suspect, Dangerous::Remove | Dangerous::Contains)
                    && let Some(t) = self.ecj_type_arg(recv, "java/util/Collection", 0)
                {
                    return Some((suspect, arg.clone(), t));
                }
            } else if matches!(
                suspect,
                Dangerous::RemoveAll | Dangerous::ContainsAll | Dangerous::RetainAll
            ) && let Some(e) = self.ecj_type_arg(recv, "java/util/Collection", 0)
                && let Some(a) = self.ecj_type_arg(arg, "java/util/Collection", 0)
            {
                return Some((suspect, a, e));
            }
            if is("java/util/List")
                && param_class == object
                && matches!(suspect, Dangerous::IndexOf | Dangerous::LastIndexOf)
                && let Some(t) = self.ecj_type_arg(recv, "java/util/List", 0)
            {
                return Some((suspect, arg.clone(), t));
            }
        }
        if param_class == object && suspect == Dangerous::Equals {
            return Some((suspect, arg.clone(), recv.clone()));
        }
        None
    }

    fn ecj_unlikely_erasure(&self, t: &Type) -> Type {
        match t {
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(b) => self.ecj_unlikely_erasure(b),
                _ => Type::class(self.syms().object),
            },
            _ => self.types().erasure(t),
        }
    }

    fn ecj_is_dangerous(&self, suspect: Dangerous, check: &Type, expected: &Type) -> bool {
        let boxed = |t: &Type| match t {
            Type::Primitive(p) => self.syms().boxed(*p),
            _ => t.clone(),
        };
        let mut a = boxed(check);
        let mut b = boxed(expected);
        if suspect != Dangerous::Equals && self.cx.sources.options.ecj.unlikely_strict {
            return !self.ecj_compatible(&a, &b);
        }
        let var = |t: &Type| matches!(t, Type::TypeVar(_));
        if !var(&a) || !var(&b) {
            a = self.ecj_unlikely_erasure(&a);
            b = self.ecj_unlikely_erasure(&b);
        }
        let dangerous = !self.ecj_compatible(&a, &b) && !self.ecj_compatible(&b, &a);
        if dangerous
            && suspect == Dangerous::Equals
            && !matches!(expected, Type::Array(_) | Type::Primitive(_))
        {
            let mut visited = Vec::new();
            if self.ecj_common_equals(expected, check, &mut visited) {
                return false;
            }
        }
        dangerous
    }

    fn ecj_receiver_display(&self, receiver: &Type, named: &str) -> String {
        let class = self.ecj_well_known(named);
        let viewed = self.types().as_super(receiver, class);
        self.ecj_captured_type(&viewed.unwrap_or_else(|| Type::class(class)))
    }

    pub(crate) fn ecj_unlikely_argument(
        &mut self,
        cand: &Cand,
        site: &Type,
        args: &[Expr],
        nodes: Option<&ast::ArgList>,
    ) {
        let checks = &self.cx.sources.options.ecj;
        if self.speculative || !checks.unlikely_equals && !checks.unlikely_collection {
            return;
        }
        if Dangerous::detect(cand.name.as_str()).is_none() {
            return;
        }
        let object = self.syms().object_type();
        let first = args.first().map(|a| a.ty.clone());
        let (Some(first), name) = (first, cand.name.as_str()) else {
            return;
        };
        let found = if !cand.is_static() && cand.params.len() == 1 && args.len() == 1 {
            let declared = cand.method.and_then(|m| self.model().method(m));
            let param = declared.map_or(&cand.params[0], |m| &m.params[0]).clone();
            let found = self.ecj_unlikely_check(&first, site, name, &param);
            found.map(|(s, c, e)| (s, c, e, first, site.clone(), 0))
        } else {
            let objects = self.model().class_name(cand.owner).as_str() == "java/util/Objects";
            let same = cand.params.len() == 2 && cand.params.iter().all(|p| *p == object);
            (objects && same && name == "equals" && args.len() == 2).then(|| {
                let second = args[1].ty.clone();
                (
                    Dangerous::Equals,
                    second.clone(),
                    first.clone(),
                    second,
                    first,
                    1,
                )
            })
        };
        let Some((suspect, check, expected, argument, receiver, index)) = found else {
            return;
        };
        let null = |t: &Type| matches!(t, Type::Null | Type::Error | Type::Void);
        if null(&check) || null(&expected) || !self.ecj_is_dangerous(suspect, &check, &expected) {
            return;
        }
        let Some(node) = nodes.and_then(|n| n.args().nth(index)) else {
            return;
        };
        let receiver = match suspect {
            Dangerous::Equals => self.ecj_captured_type(&receiver),
            Dangerous::ContainsKey | Dangerous::Get | Dangerous::ContainsValue => {
                self.ecj_receiver_display(&receiver, "java/util/Map")
            }
            Dangerous::IndexOf | Dangerous::LastIndexOf => {
                self.ecj_receiver_display(&receiver, "java/util/List")
            }
            _ => {
                let map = self.ecj_well_known("java/util/Map");
                let of_map = self.types().as_super(&receiver, map).is_some();
                let named = match of_map {
                    true => "java/util/Map",
                    false => "java/util/Collection",
                };
                self.ecj_receiver_display(&receiver, named)
            }
        };
        let method = format!("{name}({})", self.ecj_orig_params(cand));
        let key = match suspect {
            Dangerous::Equals => crate::ecj_messages::UNLIKELY_EQUALS_ARGUMENT,
            _ => crate::ecj_messages::UNLIKELY_COLLECTION_ARGUMENT,
        };
        let range = crate::unused::trimmed_range(node.syntax());
        let mut d = Diagnostic::warning(key).at(Span::new(self.cx.file, range));
        let captured = self.types().mt.map(|mt| mt.capture(&argument));
        let argument = self.ecj_captured_type(captured.as_ref().unwrap_or(&argument));
        d.args = vec![argument, method, receiver];
        self.diags.push(d);
    }

    pub(crate) fn ecj_unused_type_arguments(
        &mut self,
        cand: &Cand,
        site: Option<&Type>,
        node: &SyntaxNode,
    ) {
        let mut children = node.children();
        let Some(list) = children.find_map(ast::TypeArguments::cast) else {
            return;
        };
        let method = cand.method.and_then(|m| self.model().method(m));
        if self.speculative || method.is_none_or(|m| !m.type_params.is_empty()) {
            return;
        }
        let nodes: Vec<ast::Type> = list.args().collect();
        let (Some(first), Some(last)) = (nodes.first(), nodes.last()) else {
            return;
        };
        let start = crate::unused::trimmed_range(first.syntax()).start();
        let end = crate::unused::trimmed_range(last.syntax()).end();
        let mut ignored = Vec::new();
        let types = nodes
            .iter()
            .map(|n| self.scope.resolve_type(n, &mut ignored));
        let types: Vec<Type> = types.collect();
        let types: Vec<String> = types.iter().map(|t| self.ecj_short_type(t)).collect();
        let owner = match site {
            Some(site) => self.ecj_owner_display(site, cand.owner),
            None => self.ecj_short_type(&Type::class(cand.owner)),
        };
        let (key, name) = match cand.name.as_str() {
            "<init>" => (
                crate::ecj_messages::UNUSED_CONSTRUCTOR_TYPE_ARGUMENTS,
                owner.clone(),
            ),
            name => (
                crate::ecj_messages::UNUSED_METHOD_TYPE_ARGUMENTS,
                name.to_string(),
            ),
        };
        let range = merapi_span::TextRange::new(start, end);
        let mut d = Diagnostic::warning(key).at(Span::new(self.cx.file, range));
        d.args = vec![name, self.ecj_shown_params(cand), owner, types.join(", ")];
        self.diags.push(d);
    }

    fn ecj_common_equals(&self, t1: &Type, t2: &Type, visited: &mut Vec<ClassId>) -> bool {
        let object = self.syms().object;
        let (Some(c1), Some(c2)) = (t1.class_id(), t2.class_id()) else {
            return false;
        };
        if c1 == object || c2 == object || visited.contains(&c1) {
            return false;
        }
        visited.push(c1);
        let Ok(info) = self.model().complete(c1) else {
            return false;
        };
        if self.ecj_compatible(t2, t1)
            && info.methods.iter().any(|m| {
                m.name.as_str() == "equals"
                    && m.descriptor.as_str().starts_with("(Ljava/lang/Object;)")
            })
        {
            return true;
        }
        let supers: Vec<Type> = info
            .superclass
            .iter()
            .chain(info.interfaces.iter())
            .filter_map(|s| self.types().as_super(t1, s.class_id()?))
            .collect();
        supers
            .iter()
            .any(|s| self.ecj_common_equals(s, t2, visited))
    }

    fn ecj_prevents_unlikely(
        &self,
        casted: &Type,
        uncasted: &Type,
        recv: &Type,
        name: &str,
        cand: &Cand,
    ) -> bool {
        let o = &self.cx.sources.options.ecj;
        if !o.unlikely_collection && !o.unlikely_equals {
            return false;
        }
        if cand.is_static() || cand.params.len() != 1 {
            return false;
        }
        let param = &cand.params[0];
        match self.ecj_unlikely_check(uncasted, recv, name, param) {
            Some((s, c, e)) if self.ecj_is_dangerous(s, &c, &e) => {
                match self.ecj_unlikely_check(casted, recv, name, param) {
                    Some((s, c, e)) => !self.ecj_is_dangerous(s, &c, &e),
                    None => true,
                }
            }
            _ => false,
        }
    }
}

enum EcjArgBounds {
    Unbounded,
    Bounds(Option<Type>, Option<Type>),
}

impl Attr<'_, '_> {
    pub(crate) fn ecj_comparable(&self, left: &Type, right: &Type) -> bool {
        let captured = [left, right].map(|t| self.ecj_direct_capture(t));
        self.ecj_cast_ok(left, right, &captured[1]) || self.ecj_cast_ok(right, left, &captured[0])
    }

    pub(crate) fn ecj_cast_ok(&self, cast: &Type, expr: &Type, captured: &Type) -> bool {
        self.ecj_class_cast_ok(cast, expr)
            || captured != expr && self.ecj_class_cast_ok(cast, captured)
    }

    fn ecj_class_cast_ok(&self, cast: &Type, expr: &Type) -> bool {
        let types = self.types();
        let (Type::Class(c), Type::Class(e)) = (cast, expr) else {
            return false;
        };
        if let Some(m) = types.as_super(expr, c.class) {
            return self.ecj_unsafe_cast_ok(cast, expr, &m, false);
        }
        if let Some(m) = types.as_super(cast, e.class) {
            return self.ecj_unsafe_cast_ok(cast, expr, &m, true);
        }
        let open = |a: ClassId, b: ClassId| types.is_interface(a) && !types.is_final(b);
        types.is_raw(cast)
            && (open(c.class, e.class) || open(e.class, c.class))
            && !self.ecj_disjoint(cast, expr, 0)
    }

    pub(crate) fn ecj_unsafe_from_variable(&self, expr: &Type, cast: &Type) -> bool {
        if let (Type::Array(e), Type::Array(c)) = (expr, cast) {
            return self.ecj_unsafe_from_variable(e, c);
        }
        self.syms().ecj
            && matches!(expr, Type::TypeVar(_))
            && matches!(cast, Type::Class(c) if self.types().as_super(expr, c.class).is_none())
            && !self.types().is_reifiable(cast)
    }

    pub(crate) fn ecj_unsafe_unrelated(&self, expr: &Type, cast: &Type) -> bool {
        if let (Type::Array(e), Type::Array(c)) = (expr, cast) {
            return self.ecj_unsafe_unrelated(e, c);
        }
        let types = self.types();
        self.syms().ecj
            && matches!((expr, cast), (Type::Class(e), Type::Class(c))
                if types.as_super(expr, c.class).is_none()
                    && types.as_super(cast, e.class).is_none())
            && !types.is_reifiable(cast)
    }

    pub(crate) fn ecj_unsafe_functional_cast(&self, target: &Type) -> bool {
        let components = self.ecj_intersection_parts(target);
        components.iter().any(|cast| {
            let conversions = components.iter().map(|expr| self.castable_from(expr, cast));
            let mut possible = conversions.filter(|c| *c != crate::generics::Conversion::No);
            possible.next() == Some(crate::generics::Conversion::Unchecked)
        })
    }

    pub(crate) fn ecj_enclosing_distinct(&self, cast: &Type, expr: &Type) -> bool {
        let types = self.types();
        let (Type::Class(c), Type::Class(e), Some(mt)) = (cast, expr, types.mt) else {
            return false;
        };
        if c.outer.is_none() && e.outer.is_none() {
            return false;
        }
        let upcast = types.as_super(expr, c.class);
        let (a, b) = match upcast {
            Some(m) => (cast.clone(), m),
            None => match types.as_super(cast, e.class) {
                Some(m) => (m, expr.clone()),
                None => return false,
            },
        };
        let (Type::Class(x), Type::Class(y)) = (&a, &b) else {
            return false;
        };
        a != b
            && x.outer
                .as_ref()
                .zip(y.outer.as_ref())
                .is_some_and(|(p, q)| {
                    let distinct = mt.distinct_enclosing(p, q);
                    distinct.or_else(|| self.ecj_provably_distinct(p, q)) == Some(true)
                })
    }

    fn ecj_unsafe_cast_ok(&self, cast: &Type, expr: &Type, m: &Type, narrowing: bool) -> bool {
        if m == cast {
            return true;
        }
        let types = self.types();
        if !types.is_reifiable(cast) || !types.is_reifiable(expr) {
            let distinct = if narrowing {
                self.ecj_provably_distinct(m, expr)
            } else {
                self.ecj_provably_distinct(cast, m)
            };
            return distinct == Some(false);
        }
        true
    }

    pub(crate) fn ecj_distinct_types(&self, a: &Type, b: &Type) -> bool {
        let without_vars = |t: &Type| match t {
            Type::Class(c) if !c.args.is_empty() => {
                let args = c
                    .args
                    .iter()
                    .map(|a| self.ecj_without_vars(a, &mut Vec::new()));
                Type::parameterized(c.class, args.collect(), c.outer.clone())
            }
            t => t.clone(),
        };
        let same = |a: &Type, b: &Type| match (a, b) {
            (Type::Class(x), Type::Class(y)) => x.class == y.class && x.args == y.args,
            _ => false,
        };
        !same(a, b)
            && self
                .ecj_provably_distinct(&without_vars(a), &without_vars(b))
                .unwrap_or(false)
    }

    fn ecj_without_vars(&self, t: &Type, seen: &mut Vec<merapi_model::TypeVarId>) -> Type {
        let wildcard = |w: Wildcard| Type::Wildcard(std::sync::Arc::new(w));
        match t {
            Type::TypeVar(v) => {
                let first = self.types().type_var_bounds(*v).first().cloned();
                let first = first.filter(|b| b.class_id() != Some(self.syms().object));
                let Some(first) = first.filter(|_| !seen.contains(v)) else {
                    return wildcard(Wildcard::Unbounded);
                };
                seen.push(*v);
                let bound = self.ecj_without_vars(&first, seen);
                seen.pop();
                wildcard(Wildcard::Extends(bound))
            }
            Type::Class(c) if !c.args.is_empty() => {
                let args = c.args.iter().map(|a| self.ecj_without_vars(a, seen));
                Type::parameterized(c.class, args.collect(), c.outer.clone())
            }
            _ => t.clone(),
        }
    }

    pub(crate) fn ecj_provably_distinct(&self, a: &Type, b: &Type) -> Option<bool> {
        let (Type::Class(x), Type::Class(y)) = (a, b) else {
            return None;
        };
        if x.class != y.class {
            return Some(true);
        }
        if let (Some(p), Some(q)) = (&x.outer, &y.outer) {
            let types = self.types().mt;
            let distinct = types.and_then(|types| types.distinct_enclosing(p, q));
            if distinct.or_else(|| self.ecj_provably_distinct(p, q)) == Some(true) {
                return Some(true);
            }
        }
        if x.args.is_empty() || y.args.is_empty() {
            return Some(false);
        }
        if x.args.len() != y.args.len() {
            return Some(true);
        }
        let mut known = true;
        for (p, q) in x.args.iter().zip(y.args.iter()) {
            match self.ecj_distinct_arg(p, q) {
                Some(true) => return Some(true),
                Some(false) => {}
                None => known = false,
            }
        }
        known.then_some(false)
    }

    fn ecj_arg_bounds(&self, t: &Type) -> Option<EcjArgBounds> {
        let of = |w: &Wildcard| match w {
            Wildcard::Unbounded => EcjArgBounds::Unbounded,
            Wildcard::Extends(b) => EcjArgBounds::Bounds(Some(b.clone()), None),
            Wildcard::Super(b) => EcjArgBounds::Bounds(None, Some(b.clone())),
        };
        match t {
            Type::Wildcard(w) => Some(of(w)),
            Type::Captured(c) => Some(of(&c.wildcard)),
            Type::TypeVar(_) => match self.ecj_without_vars(t, &mut Vec::new()) {
                Type::Wildcard(w) => Some(of(&w)),
                _ => None,
            },
            Type::Class(_) | Type::Array(_) => Some(EcjArgBounds::Bounds(None, None)),
            _ => None,
        }
    }

    fn ecj_distinct_arg(&self, a: &Type, b: &Type) -> Option<bool> {
        if a == b {
            return Some(false);
        }
        let EcjArgBounds::Bounds(upper1, lower1) = self.ecj_arg_bounds(a)? else {
            return Some(false);
        };
        let EcjArgBounds::Bounds(upper2, lower2) = self.ecj_arg_bounds(b)? else {
            return Some(false);
        };
        let compatible = |s: &Type, t: &Type| self.ecj_wildcard_compatible(s, t);
        let var = |t: &Type| matches!(t, Type::TypeVar(_) | Type::Captured(_));
        Some(match (upper1, lower1, upper2, lower2) {
            (_, Some(_), _, Some(_)) => false,
            (_, Some(l1), Some(u2), None) => !(var(&l1) || var(&u2)) && !compatible(&l1, &u2),
            (_, Some(l1), None, None) => !(var(&l1) || var(b)) && !compatible(&l1, b),
            (Some(u1), None, _, Some(l2)) => !compatible(&l2, &u1),
            (Some(u1), None, Some(u2), None) => {
                self.ecj_distinct_subtype(&u1, &u2)? && self.ecj_distinct_subtype(&u2, &u1)?
            }
            (Some(u1), None, None, None) => self.ecj_distinct_subtype(b, &u1)?,
            (None, None, _, Some(l2)) => !(var(&l2) || var(a)) && !compatible(&l2, a),
            (None, None, Some(u2), None) => self.ecj_distinct_subtype(a, &u2)?,
            (None, None, None, None) => true,
        })
    }

    pub(crate) fn ecj_wildcard_compatible(&self, s: &Type, t: &Type) -> bool {
        match (s, t) {
            (Type::Wildcard(w), _) => {
                let inner = matches!(&**w, Wildcard::Extends(b)
                    if self.ecj_wildcard_compatible(b, t));
                let owners = self.ecj_wildcard_owners.borrow();
                let Some(owners) = owners.as_ref() else {
                    let interface = matches!(t, Type::Class(c)
                        if self.types().is_interface(c.class));
                    return inner || interface || !matches!(&**w, Wildcard::Extends(_));
                };
                let target = match t {
                    Type::Class(c) => c.class,
                    _ => return inner,
                };
                let through = |o: &Type| {
                    let owner = self.types().erasure(o).class_id();
                    owner.is_some_and(|c| self.types().is_subclass(c, target))
                };
                inner || target == self.syms().object || owners.iter().any(through)
            }
            (_, Type::Wildcard(w)) => match &**w {
                Wildcard::Unbounded => true,
                Wildcard::Extends(b) | Wildcard::Super(b) => self.ecj_wildcard_compatible(s, b),
            },
            _ => self.types().is_subtype_unchecked(s, t) != crate::generics::Conversion::No,
        }
    }

    pub(crate) fn ecj_nested_arguments_fit(&self, t: &Type, bound: &Type) -> bool {
        let (Some(mt), Type::Class(b)) = (self.types().mt, bound) else {
            return true;
        };
        let nested = |w: &Type| matches!(w, Type::Wildcard(_));
        let doubled = |q: &Type| {
            matches!(q, Type::Wildcard(w)
                if matches!(&**w, Wildcard::Extends(n) | Wildcard::Super(n) if nested(n)))
        };
        if !b.args.iter().any(doubled) {
            return true;
        }
        let Some(Type::Class(found)) = mt.as_super(t, b.class) else {
            return true;
        };
        found.args.iter().zip(b.args.iter()).all(|(p, q)| match q {
            _ if nested(p) => true,
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(n) if nested(n) => self.ecj_wildcard_compatible(p, n),
                Wildcard::Super(n) if nested(n) => self.ecj_wildcard_compatible(n, p),
                _ => true,
            },
            _ => true,
        })
    }

    fn ecj_distinct_subtype(&self, this: &Type, other: &Type) -> Option<bool> {
        let types = self.types();
        let interface = |t: &Type| matches!(t, Type::Class(c) if types.is_interface(c.class));
        let closed = |t: &Type| match t {
            Type::Array(_) => true,
            Type::Class(c) => types.is_final(c.class),
            Type::TypeVar(_) | Type::Captured(_) => {
                let of_variable = match t {
                    Type::TypeVar(v) => types
                        .type_var_bounds(*v)
                        .first()
                        .is_some_and(|b| matches!(b, Type::TypeVar(_))),
                    Type::Captured(c) => {
                        matches!(&c.wildcard, Wildcard::Extends(Type::TypeVar(_)))
                    }
                    _ => false,
                };
                let superclass = types.erasure(t).class_id();
                !of_variable && superclass.is_some_and(|c| types.is_final(c))
            }
            _ => false,
        };
        let compatible = |s: &Type, t: &Type| self.ecj_wildcard_compatible(s, t);
        if interface(other) {
            return Some(!interface(this) && closed(this) && !compatible(this, other));
        }
        if interface(this) {
            return Some(closed(other) && !compatible(this, other));
        }
        if matches!(this, Type::TypeVar(_) | Type::Captured(_))
            || matches!(other, Type::TypeVar(_) | Type::Captured(_))
        {
            return Some(false);
        }
        Some(!compatible(this, other))
    }
}
