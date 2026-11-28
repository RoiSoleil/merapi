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

impl Attr<'_, '_> {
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
