use merapi_model::{ClassId, PrimitiveType, Type};
use merapi_span::Span;

use merapi_syntax::ast::{self, AstNode};
use merapi_syntax::{SyntaxKind, SyntaxNode};

use crate::attr::{Attr, start};
use crate::generics::TypeOps;
use crate::ir::{BinaryOp, Const};
use crate::lint_messages as lm;
use crate::types::{fits, prim_widens};

fn integral_value(c: &Const) -> Option<i64> {
    match c {
        Const::Int(v) => Some(i64::from(*v)),
        Const::Long(v) => Some(*v),
        _ => None,
    }
}

pub(crate) fn signature_deprecations(
    cx: &crate::attr::ClassCx<'_>,
    members: &[ast::Member],
) -> Vec<merapi_diag::Diagnostic> {
    let mut out = Vec::new();
    for member in members {
        let mut attr = Attr::new(cx, false);
        let mut types: Vec<ast::Type> = Vec::new();
        let (mods, tps, params, throws) = match member {
            ast::Member::FieldDecl(f) => {
                types.extend(f.ty());
                (f.modifiers(), None, None, None)
            }
            ast::Member::MethodDecl(m) => {
                types.extend(m.return_type());
                (
                    m.modifiers(),
                    m.type_parameters(),
                    m.parameters(),
                    m.throws_clause(),
                )
            }
            ast::Member::ConstructorDecl(c) => (
                c.modifiers(),
                c.type_parameters(),
                c.parameters(),
                c.throws_clause(),
            ),
            _ => continue,
        };
        attr.suppress |= crate::lint::decl_suppressions(member.syntax(), mods.as_ref());
        let mut ordered: Vec<ast::Type> = Vec::new();
        for p in tps.iter().flat_map(|t| t.params()) {
            ordered.extend(p.bounds());
        }
        for p in params.iter().flat_map(|l| l.params()) {
            ordered.extend(p.ty());
        }
        ordered.append(&mut types);
        ordered.extend(throws.iter().flat_map(|t| t.types()));
        for t in &ordered {
            attr.deprecated_in_type(t);
        }
        out.extend(attr.diags);
    }
    out
}

pub(crate) fn name_pos(decl: &SyntaxNode) -> merapi_span::TextSize {
    decl.children_with_tokens()
        .filter_map(|e| e.into_token())
        .find(|t| t.kind() == SyntaxKind::IDENT)
        .map(|t| t.text_range().start())
        .unwrap_or_else(|| start(decl))
}

impl Attr<'_, '_> {
    pub(crate) fn class_deprecation(&self, class: ClassId) -> merapi_model::Flags {
        let sources = self.cx.sources;
        if let Some(i) = sources.class_index(class)
            && let Some(node) = sources.class_node(i)
        {
            let mods = sources
                .decl(i)
                .as_ref()
                .and_then(crate::enter::decl_modifiers);
            return merapi_model::Flags(crate::enter::decl_deprecation(&node, mods.as_ref()));
        }
        self.model()
            .complete(class)
            .map(|i| i.flags)
            .unwrap_or(merapi_model::Flags(0))
    }

    pub(crate) fn deprecated_in_type(&mut self, node: &ast::Type) {
        let mut ignored = Vec::new();
        let ty = self.scope.resolve_type(node, &mut ignored);
        self.deprecated_in(node, &ty);
    }

    pub(crate) fn deprecated_in(&mut self, node: &ast::Type, ty: &Type) {
        match (node, ty) {
            (ast::Type::ArrayType(a), Type::Array(c)) => {
                if let Some(e) = a.element() {
                    self.deprecated_in(&e, c);
                }
            }
            (ast::Type::ClassType(ct), Type::Class(c)) => {
                self.lint_deprecated_type(c.class, ct.syntax());
                if let Some(args) = ct.type_arguments() {
                    for (n, a) in args.args().zip(c.args.iter()) {
                        self.deprecated_in(&n, a);
                    }
                }
            }
            (ast::Type::WildcardType(w), Type::Wildcard(wt)) => {
                if let (
                    Some(b),
                    merapi_model::Wildcard::Extends(t) | merapi_model::Wildcard::Super(t),
                ) = (w.bound(), &**wt)
                {
                    self.deprecated_in(&b, t);
                }
            }
            _ => {}
        }
    }

    pub(crate) fn lint_deprecated_type(&mut self, class: ClassId, node: &SyntaxNode) {
        let tokens: Vec<_> = node
            .children_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| !t.kind().is_trivia())
            .collect();
        if let Some(qualifier) = node.children().find(|n| n.kind() == SyntaxKind::CLASS_TYPE)
            && let Ok(merapi_model::Nesting::Member { outer }) =
                self.model().complete(class).map(|info| info.nesting)
        {
            self.lint_deprecated_type(outer, &qualifier);
        }
        match tokens.iter().rposition(|t| t.kind() == SyntaxKind::IDENT) {
            Some(i) => self.deprecated_at(class, &tokens, i, node),
            None => self.check_class_ref(class, start(node), node),
        }
    }

    fn deprecated_at(
        &mut self,
        class: ClassId,
        tokens: &[merapi_syntax::SyntaxToken],
        i: usize,
        node: &SyntaxNode,
    ) {
        let dotted = i > 0 && tokens[i - 1].kind() == SyntaxKind::DOT;
        if dotted
            && i > 1
            && tokens[i - 2].kind() == SyntaxKind::IDENT
            && let Ok(merapi_model::Nesting::Member { outer }) =
                self.model().complete(class).map(|info| info.nesting)
        {
            self.deprecated_at(outer, tokens, i - 2, node);
        }
        let pos = if dotted {
            tokens[i - 1].text_range().start()
        } else {
            tokens[i].text_range().start()
        };
        self.check_class_ref(class, pos, node);
    }

    pub(crate) fn check_class_ref(
        &mut self,
        class: ClassId,
        pos: merapi_span::TextSize,
        node: &SyntaxNode,
    ) {
        self.warn_deprecated_class(class, pos, node);
        if !self.constant_only && crate::lint::is_proprietary(self.model(), class) {
            let simple = self.types().simple_name(class);
            let simple = simple.rsplit('.').next().unwrap_or_default().to_string();
            let at = self.span_at(pos, node);
            self.diags
                .push(crate::lint::proprietary_warning(&simple, at));
        }
    }

    fn warn_deprecated_class(
        &mut self,
        class: ClassId,
        pos: merapi_span::TextSize,
        node: &SyntaxNode,
    ) {
        use merapi_model::Flags;
        let flags = self.class_deprecation(class);
        if !flags.intersects(Flags(Flags::DEPRECATED.0 | Flags::DEPRECATED_REMOVAL.0))
            || self.outermost(class) == self.outermost(self.cx.class)
        {
            return;
        }
        let model = self.model();
        let location = match model.complete(class).map(|i| i.nesting) {
            Ok(merapi_model::Nesting::Member { outer }) => self.types().simple_name(outer),
            _ => {
                let name = model.class_name(class);
                match name.as_str().rsplit_once('/') {
                    Some((package, _)) => package.replace('/', "."),
                    None => "unnamed package".to_string(),
                }
            }
        };
        let simple = self.types().simple_name(class);
        let simple = simple.rsplit('.').next().unwrap_or_default().to_string();
        let at = self.span_at(pos, node);
        if flags.contains(Flags::DEPRECATED_REMOVAL) {
            self.warn(
                "removal",
                crate::messages::HAS_BEEN_DEPRECATED_FOR_REMOVAL,
                at,
                &[simple, location],
            );
        } else {
            self.warn(
                "deprecation",
                crate::messages::HAS_BEEN_DEPRECATED,
                at,
                &[simple, location],
            );
        }
    }

    pub(crate) fn lint_dep_ann(
        &mut self,
        deprecated: bool,
        mods: Option<&ast::Modifiers>,
        at: Span,
    ) {
        if deprecated && !crate::enter::has_annotation(mods, "Deprecated") {
            self.warn("dep-ann", lm::MISSING_DEPRECATED_ANNOTATION, at, &[]);
        }
    }

    pub(crate) fn lint_static_select(&mut self, kind: &str, owner: ClassId, at: Span) {
        let anonymous = self.cx.sources.class_index(owner).is_some_and(|i| {
            self.cx.sources.classes()[i].kind == crate::enter::NestKind::Anonymous
        });
        if anonymous {
            self.warn(
                "static",
                lm::STATIC_NOT_QUALIFIED_BY_TYPE2,
                at,
                &[kind.to_string()],
            );
        } else {
            let shown = self.types().simple_name(owner);
            self.warn(
                "static",
                lm::STATIC_NOT_QUALIFIED_BY_TYPE,
                at,
                &[kind.to_string(), shown],
            );
        }
    }

    pub(crate) fn lint_redundant_cast(
        &mut self,
        found: &Type,
        target: &Type,
        clazz: &ast::Type,
        node: &SyntaxNode,
    ) {
        let captured = match found {
            Type::Class(c) => c.args.iter().any(|a| matches!(a, Type::Wildcard(_))),
            _ => false,
        };
        if matches!(found, Type::Error)
            || captured
            || !self.types().is_same_type(found, target)
            || clazz
                .syntax()
                .descendants()
                .any(|n| n.kind() == SyntaxKind::ANNOTATION)
        {
            return;
        }
        let at = self.span_at(start(node), node);
        let args = [self.display(target)];
        self.warn("cast", lm::REDUNDANT_CAST, at, &args);
    }

    pub(crate) fn lint_binary(
        &mut self,
        bop: BinaryOp,
        operand: PrimitiveType,
        rhs: Option<&Const>,
        at: Span,
    ) {
        let Some(value) = rhs.and_then(integral_value) else {
            return;
        };
        let long = operand == PrimitiveType::Long;
        let int = operand == PrimitiveType::Int;
        match bop {
            BinaryOp::Div | BinaryOp::Rem if (int || long) && value == 0 => {
                self.warn("divzero", lm::DIV_ZERO, at, &[]);
            }
            BinaryOp::Shl | BinaryOp::Shr | BinaryOp::Ushr if int || long => {
                let max: i64 = if long { 0x3f } else { 0x1f };
                if value > max || value < -max {
                    let actual = (value as i32) & ((max - 1) as i32);
                    let target = if long { "long" } else { "int" };
                    self.warn(
                        "lossy-conversions",
                        lm::BIT_SHIFT_OUT_OF_RANGE,
                        at,
                        &[target.to_string(), value.to_string(), actual.to_string()],
                    );
                }
            }
            _ => {}
        }
    }

    pub(crate) fn lint_compound(
        &mut self,
        bop: BinaryOp,
        operand: PrimitiveType,
        value_ty: &Type,
        value: Option<&Const>,
        target: &Type,
        at: Span,
    ) {
        self.lint_binary(bop, operand, value, at);
        if matches!(bop, BinaryOp::Shl | BinaryOp::Shr | BinaryOp::Ushr) {
            return;
        }
        let (Type::Primitive(found), Type::Primitive(req)) = (value_ty, target) else {
            return;
        };
        let numeric = |p: PrimitiveType| p != PrimitiveType::Boolean;
        if !numeric(*found) || !numeric(*req) || prim_widens(*found, *req) {
            return;
        }
        let constant_fits = matches!(
            found,
            PrimitiveType::Int | PrimitiveType::Short | PrimitiveType::Char | PrimitiveType::Byte
        ) && matches!(
            req,
            PrimitiveType::Byte | PrimitiveType::Short | PrimitiveType::Char
        ) && value.and_then(Const::as_int).is_some_and(|v| fits(*req, v));
        if constant_fits {
            return;
        }
        let args = [self.display(value_ty), self.display(target)];
        self.warn(
            "lossy-conversions",
            lm::POSSIBLE_LOSS_OF_PRECISION,
            at,
            &args,
        );
    }
}
