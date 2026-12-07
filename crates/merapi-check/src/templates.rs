use std::sync::Arc;

use merapi_model::{ClassId, Flags, PrimitiveType, Type};
use merapi_span::{Symbol, TextSize};
use merapi_syntax::ast::{self, AstNode};

use crate::attr::Attr;
use crate::generics::TypeOps;
use crate::ir::{BootstrapArg, Const, Expr, ExprKind, IndyCall, InvokeKind, MemberRef};
use crate::messages;

const MAX_INDY_CONCAT_ARG_SLOTS: usize = 200;

const LOOKUP: &str =
    "Ljava/lang/invoke/MethodHandles$Lookup;Ljava/lang/String;Ljava/lang/invoke/MethodType;";

struct Template {
    fragments: Vec<Vec<u16>>,
    values: Vec<Expr>,
    pos: TextSize,
}

impl<'a, 'c> Attr<'a, 'c> {
    pub(crate) fn string_template(&mut self, t: &ast::StringTemplate, pos: TextSize) -> Expr {
        let model = self.model();
        let template_class = model.find("java/lang/StringTemplate");
        let processor_class = model.find("java/lang/StringTemplate$Processor");
        let processor = t.processor().map(|p| (self.value(&p), p));
        let mut result = template_class.map_or(Type::Error, Type::class);
        let mut thrown: Option<Type> = None;
        if let Some((p, node)) = &processor
            && !p.is_error()
        {
            let types = self.types();
            let captured = match types.mt {
                Some(mt) => mt.capture(&p.ty),
                None => p.ty.clone(),
            };
            let base = types.upper_bound(&captured);
            match processor_class.and_then(|c| types.as_super(&base, c)) {
                Some(sup) => match sup.as_class().map(|c| c.args.clone()) {
                    Some(args) if args.len() == 2 => {
                        result = match &args[0] {
                            Type::Wildcard(_) => types.upper_bound(&args[0]),
                            r => r.clone(),
                        };
                        thrown = Some(types.upper_bound(&args[1]));
                    }
                    _ => {
                        let at = self.span_of(node.syntax());
                        let name = self.display(&types.erasure(&p.ty));
                        self.error(messages::PROCESSOR_TYPE_CANNOT_BE_A_RAW_TYPE, at, &[name]);
                        result = Type::Error;
                    }
                },
                None => {
                    let at = self.span_of(node.syntax());
                    let name = self.display(&types.erasure(&p.ty));
                    self.error(messages::NOT_A_PROCESSOR_TYPE, at, &[name]);
                    result = Type::Error;
                }
            }
        }
        let values: Vec<Expr> = t
            .embedded()
            .into_iter()
            .map(|e| match e {
                Some(e) => self.value(&e),
                None => Expr::new(ExprKind::Null, Type::Null, pos),
            })
            .collect();
        let (Some(template_class), Some(processor_class)) = (template_class, processor_class)
        else {
            return Expr::error(pos);
        };
        if matches!(result, Type::Error)
            || values.iter().any(Expr::is_error)
            || processor.as_ref().is_some_and(|(p, _)| p.is_error())
        {
            return Expr::error(pos);
        }
        let template = Template {
            fragments: t.fragments(),
            values,
            pos,
        };
        let named = |this: &Self, name: &str| {
            processor.as_ref().is_some_and(|(p, node)| {
                matches!(node, ast::Expr::NameExpr(_))
                    && this.is_named_processor(p, template_class, name)
            })
        };
        let Some((p, _)) = processor.clone().filter(|_| !named(self, "RAW")) else {
            return self.new_string_template(template, template_class);
        };
        if named(self, "STR") {
            return self.template_concat(template);
        }
        if let Some(field) = self.linkage_field(&p, &template) {
            return self.process_template_indy(p, field, template, result);
        }
        let pos = template.pos;
        let st = self.new_string_template(template, template_class);
        self.process_template_call(p, st, processor_class, result, thrown, pos)
    }

    fn is_named_processor(&self, p: &Expr, template_class: ClassId, name: &str) -> bool {
        let ExprKind::StaticField { field, .. } = &p.kind else {
            return false;
        };
        field.owner == template_class
            && field.name.as_str() == name
            && self.field_flags(field).is_some_and(|(_, flags)| {
                flags.contains(Flags::PUBLIC)
                    && flags.contains(Flags::STATIC)
                    && flags.contains(Flags::FINAL)
            })
    }

    fn linkage_field(&self, p: &Expr, template: &Template) -> Option<MemberRef> {
        if use_values_list(&template.values) {
            return None;
        }
        let linkage = self
            .model()
            .find("java/lang/StringTemplate$Processor$Linkage")?;
        let class = p.ty.class_id()?;
        let types = self.types();
        if !types.is_subclass(class, linkage) || !types.is_final(class) {
            return None;
        }
        let ExprKind::StaticField { field, .. } = &p.kind else {
            return None;
        };
        let (_, flags) = self.field_flags(field)?;
        (flags.contains(Flags::STATIC) && flags.contains(Flags::FINAL)).then_some(*field)
    }

    fn template_concat(&mut self, template: Template) -> Expr {
        let string = self.syms().string_type();
        let pos = template.pos;
        let mut values = template.values.into_iter();
        let mut parts = Vec::new();
        for fragment in template.fragments {
            parts.push(Expr::constant(
                Const::String(Arc::from(fragment)),
                string.clone(),
                pos,
            ));
            if let Some(v) = values.next() {
                match v.kind {
                    ExprKind::StringConcat(inner) if v.constant.is_none() => parts.extend(inner),
                    _ => parts.push(v),
                }
            }
        }
        if parts.len() == 1 {
            return Expr::new(
                ExprKind::Let {
                    stmts: Vec::new(),
                    expr: Box::new(parts.remove(0)),
                },
                string,
                pos,
            );
        }
        Expr::new(ExprKind::StringConcat(parts), string, pos)
    }

    fn value_type(&self, v: &Expr) -> Type {
        if matches!(v.ty, Type::Null) {
            self.syms().object_type()
        } else {
            self.types().erasure(&v.ty)
        }
    }

    fn template_runtime(&self, name: &str, descriptor: String) -> MemberRef {
        let model = self.model();
        MemberRef {
            owner: model
                .find("java/lang/runtime/TemplateRuntime")
                .unwrap_or(self.syms().object),
            name: Symbol::intern(name),
            descriptor: Symbol::intern(&descriptor),
            owner_is_interface: false,
        }
    }

    fn fragment_args(fragments: &[Vec<u16>]) -> Vec<BootstrapArg> {
        fragments
            .iter()
            .map(|f| BootstrapArg::String(Symbol::intern(&String::from_utf16_lossy(f))))
            .collect()
    }

    fn new_string_template(&mut self, template: Template, template_class: ClassId) -> Expr {
        let model = self.model();
        let ty = Type::class(template_class);
        let pos = template.pos;
        if use_values_list(&template.values) {
            let string = self.syms().string_type();
            let object = self.syms().object_type();
            let fragments = template
                .fragments
                .into_iter()
                .map(|f| Expr::constant(Const::String(Arc::from(f)), string.clone(), pos))
                .collect();
            let values = template
                .values
                .into_iter()
                .map(|v| self.coerce(v, &object))
                .collect();
            let array = |elements: Vec<Expr>, elem: &Type| {
                Expr::new(
                    ExprKind::ArrayLiteral { elements },
                    Type::Array(Arc::new(elem.clone())),
                    pos,
                )
            };
            let args = vec![array(fragments, &string), array(values, &object)];
            return Expr::new(
                ExprKind::Bootstrap(Box::new(IndyCall {
                    bootstrap: self.template_runtime(
                        "newLargeStringTemplate",
                        format!("({LOOKUP})Ljava/lang/invoke/CallSite;"),
                    ),
                    name: Symbol::intern("process"),
                    descriptor: Symbol::intern(
                        "([Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/StringTemplate;",
                    ),
                    args,
                    static_args: Vec::new(),
                })),
                ty,
                pos,
            );
        }
        let mut descriptor = String::from("(");
        for v in &template.values {
            descriptor.push_str(&self.value_type(v).descriptor(model));
        }
        descriptor.push_str(")Ljava/lang/StringTemplate;");
        Expr::new(
            ExprKind::Bootstrap(Box::new(IndyCall {
                bootstrap: self.template_runtime(
                    "newStringTemplate",
                    format!("({LOOKUP}[Ljava/lang/String;)Ljava/lang/invoke/CallSite;"),
                ),
                name: Symbol::intern("process"),
                descriptor: Symbol::intern(&descriptor),
                static_args: Self::fragment_args(&template.fragments),
                args: template.values,
            })),
            ty,
            pos,
        )
    }

    fn process_template_indy(
        &mut self,
        processor: Expr,
        field: MemberRef,
        template: Template,
        result: Type,
    ) -> Expr {
        let model = self.model();
        let mut descriptor = String::from("(");
        descriptor.push_str(&self.types().erasure(&processor.ty).descriptor(model));
        for v in &template.values {
            descriptor.push_str(&self.value_type(v).descriptor(model));
        }
        descriptor.push(')');
        descriptor.push_str(&self.types().erasure(&result).descriptor(model));
        let mut static_args = vec![BootstrapArg::GetStatic(field)];
        static_args.extend(Self::fragment_args(&template.fragments));
        let mut args = vec![processor];
        args.extend(template.values);
        Expr::new(
            ExprKind::Bootstrap(Box::new(IndyCall {
                bootstrap: self.template_runtime(
                    "processStringTemplate",
                    format!(
                        "({LOOKUP}Ljava/lang/invoke/MethodHandle;[Ljava/lang/String;)Ljava/lang/invoke/CallSite;"
                    ),
                ),
                name: Symbol::intern("process"),
                descriptor: Symbol::intern(&descriptor),
                args,
                static_args,
            })),
            result,
            template.pos,
        )
    }

    fn process_template_call(
        &mut self,
        processor: Expr,
        template: Expr,
        processor_class: ClassId,
        result: Type,
        thrown: Option<Type>,
        pos: TextSize,
    ) -> Expr {
        let object = self.syms().object_type();
        let site = self
            .types()
            .erasure(&processor.ty)
            .class_id()
            .unwrap_or(processor_class);
        let owner_is_interface = self.types().is_interface(site);
        let method = MemberRef {
            owner: site,
            name: Symbol::intern("process"),
            descriptor: Symbol::intern("(Ljava/lang/StringTemplate;)Ljava/lang/Object;"),
            owner_is_interface,
        };
        let kind = if owner_is_interface {
            InvokeKind::Interface
        } else {
            InvokeKind::Virtual
        };
        let param_types: Box<[Type]> = Box::new([template.ty.clone()]);
        let call = Expr::new(
            ExprKind::Invoke {
                kind,
                receiver: Some(Box::new(processor)),
                method,
                args: vec![template],
                thrown: thrown.into_iter().collect(),
                param_types,
            },
            object.clone(),
            pos,
        );
        if self.types().erasure(&result) == object {
            return Expr::new(call.kind, result, pos);
        }
        Expr::new(ExprKind::CheckCast(Box::new(call)), result, pos)
    }
}

fn use_values_list(values: &[Expr]) -> bool {
    let slots: usize = values
        .iter()
        .map(|v| match v.ty {
            Type::Primitive(PrimitiveType::Long | PrimitiveType::Double) => 2,
            _ => 1,
        })
        .sum();
    slots > MAX_INDY_CONCAT_ARG_SLOTS
}
