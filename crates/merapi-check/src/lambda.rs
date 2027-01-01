use std::cell::{OnceCell, RefCell};
use std::rc::Rc;

use merapi_model::{ClassId, InferVar, MethodId, Type, TypeVarId, Wildcard};
use merapi_span::{Symbol, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::ast::{self, AstNode};
use merapi_types::{
    ArgCheck, ArgType, BadBranch, DeferredArg, DeferredMode, FunctionalError, FunctionalInstError,
    MethodCheckDetail, MethodType, PendingNodes, Stuck, WildCall, WildPrime,
};

use crate::attr::{Attr, LocalInfo, start};
use crate::generics::TypeOps;
use crate::ir::*;
use crate::messages;

pub(crate) struct LambdaCx<'c> {
    pub ret: Type,
    pub speculative: bool,
    pub returns: Vec<SpecReturn<'c>>,
}

pub(crate) struct SpecReturn<'c> {
    pub arg: Option<ArgType<'c>>,
    pub ty: Type,
    pub pos: u32,
    pub at: TextSize,
    pub standalone: bool,
    pub constant: Option<i32>,
}

pub(crate) struct LambdaBody<'c> {
    pub params: Vec<LocalId>,
    pub param_annos: Vec<(u8, crate::annotate::PathAnno)>,
    pub body: Block,
    pub expression: bool,
    pub can_complete: bool,
    pub returns: Vec<SpecReturn<'c>>,
    pub expr_stmt: bool,
    pub void_target: Option<&'static str>,
    pub resolved: Vec<(u32, merapi_types::Instantiated)>,
}

pub(crate) struct TargetInfo {
    pub target: Type,
    pub desc: MethodType,
}

pub(crate) fn placeholder_key(e: &ast::Expr) -> u32 {
    match strip_parens(e) {
        ast::Expr::MethodCall(mc) => u32::from(crate::attr::pref(mc.syntax())),
        _ => u32::from(crate::attr::start(e.syntax())),
    }
}

pub(crate) fn strip_parens(e: &ast::Expr) -> ast::Expr {
    let mut e = e.clone();
    while let ast::Expr::ParenExpr(p) = &e {
        match p.expr() {
            Some(x) => e = x,
            None => break,
        }
    }
    e
}

pub(crate) fn is_functional_expr(e: &ast::Expr) -> bool {
    matches!(
        strip_parens(e),
        ast::Expr::LambdaExpr(_) | ast::Expr::MethodRef(_)
    )
}

pub(crate) fn is_expression_statement(e: &ast::Expr) -> bool {
    match e {
        ast::Expr::MethodCall(_) | ast::Expr::NewExpr(_) | ast::Expr::AssignExpr(_) => true,
        ast::Expr::PrefixExpr(p) => matches!(p.op(), Some(PLUS2 | MINUS2)),
        ast::Expr::PostfixExpr(_) => true,
        _ => false,
    }
}

pub(crate) fn indent(fragment: &str, base: usize) -> String {
    fragment.replace('\n', &format!("\n{}", " ".repeat(base)))
}

pub(crate) fn render_detail(attr: &Attr<'_, '_>, d: &MethodCheckDetail, base: usize) -> String {
    match d {
        MethodCheckDetail::Functional {
            message, nested, ..
        } => {
            if message.is_empty()
                && let Some(n) = nested
            {
                return render_detail(attr, n, base);
            }
            let unresolved = attr.unresolved_mref_text(message);
            let head = indent(unresolved.as_deref().unwrap_or(message), base);
            match nested {
                Some(n) => format!(
                    "{head}\n{}{}",
                    " ".repeat(base + 2),
                    render_detail(attr, n, base + 2)
                ),
                None => head,
            }
        }
        other => attr.detail_message_at(other, base),
    }
}

pub(crate) fn pretty(node: &ast::Expr) -> String {
    let raw = match node {
        ast::Expr::LambdaExpr(l) => {
            let params: Vec<String> = l
                .parameters()
                .iter()
                .map(|p| {
                    if l.has_explicit_types() {
                        p.syntax()
                            .text()
                            .to_string()
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ")
                    } else {
                        p.name().map(|t| t.text().to_string()).unwrap_or_default()
                    }
                })
                .collect();
            let sep = if l.has_explicit_types() { ", " } else { "," };
            let body = l
                .body_block()
                .map(|b| {
                    let text = b.syntax().text().to_string();
                    let text = text.trim();
                    let text = text.strip_prefix('{').unwrap_or(text);
                    let inner = text.strip_suffix('}').unwrap_or(text).trim().to_string();
                    if inner.is_empty() {
                        "{ }".to_string()
                    } else {
                        format!("{{ {inner} }}")
                    }
                })
                .or_else(|| l.body_expr().map(|e| e.syntax().text().to_string()))
                .unwrap_or_default();
            format!("({})->{}", params.join(sep), body)
        }
        other => other.syntax().text().to_string(),
    };
    simple_string(raw.split_whitespace().collect::<Vec<_>>().join(" "))
}

pub(crate) fn simple_string(res: String) -> String {
    let chars: Vec<char> = res.chars().collect();
    if chars.len() < 20 {
        res
    } else {
        let head: String = chars[..10].iter().collect();
        let tail: String = chars[chars.len() - 5..].iter().collect();
        format!("{head}[...]{tail}")
    }
}

const LAMBDA_PARAMETER_TYPES_SINCE: u32 = 27;

impl<'a, 'c> Attr<'a, 'c> {
    pub(crate) fn deferred_display(&self, node: &ast::Expr) -> String {
        let switch = matches!(node, ast::Expr::SwitchExpr(_));
        if !self.types().syms.raw {
            return match switch && !self.syms().ecj {
                true => "<none>".to_string(),
                false => pretty(node),
            };
        }
        if switch {
            return "compiler.misc.type.none".to_string();
        }
        let parents = node.syntax().ancestors().skip(1);
        let pos = match parents.take_while(|n| n.kind() == PAREN_EXPR).last() {
            Some(outer) => start(&outer),
            None => self.pref_of(node.syntax()),
        };
        merapi_diag::raw_position(u32::from(pos))
    }

    pub(crate) fn fork(&self) -> Attr<'a, 'c> {
        let mut a = Attr::new(self.cx, self.is_static);
        a.locals = self.locals.clone();
        a.info = self.info.clone();
        a.scopes = self.scopes.clone();
        a.ret = self.ret.clone();
        a.owner = self.owner.clone();
        a.untyped_vars = self.untyped_vars.clone();
        a.targets = self.targets.clone();
        a.in_ctor = self.in_ctor;
        a.lambda_in_ctor = self.lambda_in_ctor;
        a.in_prologue = self.in_prologue;
        a.suppress = self.suppress;
        a.scope = self.scope.clone();
        a.constant_only = self.constant_only;
        a.serializable_lambda = self.serializable_lambda;
        a.speculative = self.speculative;
        a.bound = self.bound.clone();
        a.exact_references = self.exact_references.clone();
        a.first_passes = self.first_passes.clone();
        a.classified = self.classified.clone();
        a.settling = self.settling;
        a
    }

    fn display_target(&self, pt: &Type) -> String {
        match self.types().mt {
            Some(mt) => self.display(&mt.origin_type(pt)),
            None => self.display(pt),
        }
    }

    fn ecj_generic_lambda_message(&self, target: &Type) -> Option<String> {
        let mt = self.types().mt?;
        let class = self.functional_class(target)?;
        let m = mt.find_descriptor_symbol(class).ok()?;
        let info = self.model().method(m)?;
        let owner = match target {
            Type::Class(c) if c.class == m.class => self.display(target),
            _ => self.display(&Type::class(m.class)),
        };
        Some(format!(
            "Illegal lambda expression: Method {} of type {} is generic ",
            info.name, owner
        ))
    }

    pub(crate) fn origins(&self, cx: &ArgCheck<'_, '_>, ts: &[Type]) -> Vec<Type> {
        ts.iter().map(|t| cx.origin(t)).collect()
    }

    fn parameter_mismatch(&self, required: &[Type], found: &[Type]) -> String {
        let message = "incompatible parameter types in lambda expression";
        if !self.syms().ecj && self.cx.sources.options.javac < LAMBDA_PARAMETER_TYPES_SINCE {
            return message.to_string();
        }
        format!(
            "{message}\n  required: {}\n  found:    {}",
            self.types().display_list(required),
            self.types().display_list(found)
        )
    }

    fn missing_return(
        &self,
        cx: &ArgCheck<'_, '_>,
        pos: u32,
        ret: &Type,
        undetermined: bool,
    ) -> MethodCheckDetail {
        let shown = cx.origin(ret);
        let message = if self.types().syms.raw {
            let mark = match ret {
                Type::Infer(_) if undetermined => "?",
                _ => "",
            };
            format!(
                "(compiler.misc.missing.ret.val: {}{mark})",
                self.display(&shown)
            )
        } else {
            "missing return value".to_string()
        };
        MethodCheckDetail::about_type(pos, message, shown, undetermined)
    }

    pub(crate) fn declared_target(
        &self,
        pos: u32,
        info: TargetInfo,
        formal: &Type,
        explicit: Option<&[Type]>,
    ) -> Result<TargetInfo, MethodCheckDetail> {
        if let Some(mt) = self.types().mt
            && !self.syms().ecj
            && &info.target != formal
        {
            let declared = mt.origin_type(&info.target);
            if declared != info.target
                && matches!(
                    mt.find_descriptor_type(&declared),
                    Err(FunctionalError::NoSuitableInstance(_))
                )
            {
                let written = mt.origin_type(formal);
                let ill_formed = explicit
                    .and_then(|ex| mt.instantiate_functional_interface(&written, ex).ok())
                    .is_some_and(|t| mt.first_incompatible_type_arg(&t).is_some());
                let site = if ill_formed { written } else { declared };
                let message = format!(
                    "cannot infer functional interface descriptor for {}",
                    self.display_target(&site)
                );
                return Err(MethodCheckDetail::about_type(pos, message, site, false));
            }
        }
        Ok(info)
    }

    pub(crate) fn target_failure(
        &self,
        pos: u32,
        formal: &Type,
        message: String,
    ) -> MethodCheckDetail {
        let symbols = match formal {
            Type::Class(c) => self
                .types()
                .mt
                .is_some_and(|mt| mt.find_descriptor_symbol(c.class).is_err()),
            other => !matches!(other, Type::Intersection(_)),
        };
        if symbols {
            MethodCheckDetail::not_functional(pos, message)
        } else {
            let formal = match self.types().mt {
                Some(mt) => mt.origin_type(formal),
                None => formal.clone(),
            };
            MethodCheckDetail::about_type(pos, message, formal, false)
        }
    }

    pub(crate) fn not_functional(&self, pt: &Type, e: &FunctionalError) -> String {
        let shown = match pt {
            Type::Class(c) => self.display(&Type::class(c.class)),
            Type::Array(_) if !self.syms().ecj => "Array".to_string(),
            other => self.display_target(other),
        };
        let symbol = |c: ClassId| self.display(&Type::class(c));
        match e {
            FunctionalError::NoAbstracts(c) => format!(
                "{shown} is not a functional interface\n  no abstract method found in interface {}",
                symbol(*c)
            ),
            FunctionalError::IncompatibleAbstracts(c) => format!(
                "{shown} is not a functional interface\n  multiple non-overriding abstract methods found in interface {}",
                symbol(*c)
            ),
            FunctionalError::IncompatibleDescriptors(c, methods) if !self.syms().ecj => {
                self.incompatible_descriptors(*c, methods)
            }
            FunctionalError::IncompatibleDescriptors(c, _) => format!(
                "{shown} is not a functional interface\n  incompatible function descriptors found in interface {}",
                symbol(*c)
            ),
            FunctionalError::NotAnInterface(_) => format!("{shown} is not a functional interface"),
            FunctionalError::NoSuitableInstance(site) => format!(
                "cannot infer functional interface descriptor for {}",
                self.display_target(site)
            ),
        }
    }

    fn incompatible_descriptors(&self, class: ClassId, methods: &[MethodId]) -> String {
        let shown = self.display(&Type::class(class));
        let raw = self.types().syms.raw;
        let mut descriptors = Vec::new();
        let mut order = Vec::new();
        let mut stack = vec![class];
        while let Some(next) = stack.pop() {
            if order.contains(&next) {
                continue;
            }
            order.push(next);
            if let Ok(info) = self.model().complete(next) {
                stack.extend(info.interfaces.iter().filter_map(Type::class_id));
            }
        }
        let mut methods = methods.to_vec();
        methods.sort_by_key(|m| order.iter().position(|c| *c == m.class));
        for info in methods.iter().filter_map(|&m| self.model().method(m)) {
            let types = self.types();
            let params = types.method_params(None, &info.params, info.is_varargs());
            let (name, ret) = (info.name, self.display(&info.ret));
            let throws = types.display_list(&info.throws);
            descriptors.push(match (raw, throws.is_empty()) {
                (true, true) => format!("(compiler.misc.descriptor: {name}, {params}, {ret}, )"),
                (true, false) => {
                    format!("(compiler.misc.descriptor.throws: {name}, {params}, {ret}, {throws})")
                }
                (false, true) => format!("\n    descriptor: {ret} {name}({params})"),
                (false, false) => {
                    format!("\n    descriptor: {ret} {name}({params}) throws {throws}")
                }
            });
        }
        match raw {
            true => format!(
                "(compiler.misc.incompatible.descs.in.functional.intf: kindname.interface, {shown},{{{}}})",
                descriptors.join(",")
            ),
            false => format!(
                "incompatible function descriptors found in interface {shown}{}",
                descriptors.concat()
            ),
        }
    }

    pub(crate) fn target_info(
        &self,
        pt: &Type,
        explicit: Option<&[Type]>,
        lambda: bool,
    ) -> Result<TargetInfo, String> {
        let Some(mt) = self.types().mt else {
            return Err(format!(
                "{} is not a functional interface",
                self.display(pt)
            ));
        };
        let target = match pt {
            Type::Intersection(i)
                if self.syms().ecj
                    && i.explicit_components()
                        .iter()
                        .any(|c| c.class_id().is_none_or(|c| !self.types().is_interface(c))) =>
            {
                return Err(
                    self.not_functional(pt, &FunctionalError::NoSuitableInstance(pt.clone()))
                );
            }
            Type::Intersection(i) => {
                let object = self.syms().object;
                if let Some(class) = i.explicit_components().iter().find(|c| {
                    c.class_id().is_some_and(|c| {
                        c != object
                            && (!self.types().is_interface(c)
                                || self.model().complete(c).is_ok_and(|i| {
                                    i.flags.contains(merapi_model::Flags::ANNOTATION)
                                }))
                    })
                }) {
                    return Err(format!(
                        "bad intersection type target for lambda or method reference\n  component type {} is not an interface or java.lang.Object",
                        self.display_target(class)
                    ));
                }
                let mut comps = Vec::new();
                for c in i.explicit_components() {
                    let mut b = c.clone();
                    if let Some(ex) = explicit
                        && let Ok(t) = mt.instantiate_functional_interface(&b, ex)
                    {
                        b = t;
                    }
                    comps.push(mt.remove_wildcards(&b));
                }
                mt.make_intersection(comps)
            }
            _ => {
                let mut t = pt.clone();
                let mut kept = false;
                if let Some(ex) = explicit {
                    match mt.instantiate_functional_interface(pt, ex) {
                        Ok(i) => t = i,
                        Err(inst) => {
                            if !self.syms().ecj {
                                return match inst {
                                    FunctionalInstError::WrongNumberArgs
                                        if self.cx.sources.options.javac
                                            < LAMBDA_PARAMETER_TYPES_SINCE =>
                                    {
                                        Err(self.parameter_mismatch(&[], ex))
                                    }
                                    FunctionalInstError::WrongNumberArgs => {
                                        Err(self.wrong_arity(pt))
                                    }
                                    FunctionalInstError::NoSuitableInstance
                                    | FunctionalInstError::IllFormed => Err(format!(
                                        "cannot infer functional interface descriptor for {}",
                                        self.display_target(pt)
                                    )),
                                };
                            }
                            kept = true;
                        }
                    }
                }
                if kept {
                    return self.ecj_kept_target(pt, mt, lambda);
                }
                mt.remove_wildcards(&t)
            }
        };
        let desc = mt
            .find_descriptor_type(&target)
            .map_err(|e| self.not_functional(pt, &e))?;
        if !self.speculative && !self.syms().ecj && !mt.is_functional_as_raw(pt) {
            return Err(format!(
                "cannot infer functional interface descriptor for {}",
                self.display_target(pt)
            ));
        }
        if self.ecj_invalid_descriptor(&target, mt, lambda) {
            return Err(self.not_functional(pt, &FunctionalError::NoSuitableInstance(pt.clone())));
        }
        if lambda && let Some(e) = self.generic_descriptor_error(&target, mt, &desc) {
            return Err(e);
        }
        Ok(TargetInfo { target, desc })
    }

    fn generic_descriptor_error(
        &self,
        target: &Type,
        mt: &merapi_types::Types<'_>,
        desc: &MethodType,
    ) -> Option<String> {
        if !desc.is_generic() {
            return None;
        }
        let class = self.functional_class(target).unwrap_or(self.syms().object);
        if self.syms().ecj {
            let name = mt
                .find_descriptor_symbol(class)
                .ok()
                .and_then(|m| self.model().method(m))
                .map(|i| i.name.to_string())
                .unwrap_or_default();
            return Some(format!(
                "invalid functional descriptor for lambda expression\n  method {}{name}({}) in interface {} is generic",
                self.display_tvars(desc),
                self.types().display_list(&desc.params),
                self.types().class_symbol(class)
            ));
        }
        let tvars = if self.cx.sources.options.javac < 25 {
            self.display_tvars(desc)
        } else {
            String::new()
        };
        Some(format!(
            "invalid functional descriptor for lambda expression\n  method {tvars}({}){} in interface {} is generic",
            self.types().display_list(&desc.params),
            self.types().display(&desc.ret),
            self.types().class_symbol(class)
        ))
    }

    fn display_tvars(&self, desc: &MethodType) -> String {
        if desc.tvars.is_empty() {
            return String::new();
        }
        format!("<{}>", self.types().display_list(&desc.tvar_types()))
    }

    fn ecj_invalid_descriptor(
        &self,
        target: &Type,
        mt: &merapi_types::Types<'_>,
        lambda: bool,
    ) -> bool {
        lambda
            && self.syms().ecj
            && !self.speculative
            && self
                .functional_class(target)
                .and_then(|c| mt.find_descriptor_symbol(c).ok())
                .is_some_and(|sam| self.ecj_descriptor_qualified_param_invalid(sam))
    }

    fn ecj_kept_target(
        &self,
        pt: &Type,
        mt: &merapi_types::Types<'_>,
        lambda: bool,
    ) -> Result<TargetInfo, String> {
        let target = mt.remove_wildcards(pt);
        let mut desc = mt
            .find_descriptor_type(&target)
            .map_err(|e| self.not_functional(pt, &e))?;
        let wild = match pt {
            Type::Class(c) => c.args.iter().any(|a| matches!(a, Type::Wildcard(_))),
            _ => false,
        };
        if wild
            && let Some(m) = self
                .functional_class(&target)
                .and_then(|c| mt.find_descriptor_symbol(c).ok())
        {
            desc = (*mt.method_type(pt, m)).clone();
        }
        if self.ecj_invalid_descriptor(&target, mt, lambda) {
            return Err(self.not_functional(pt, &FunctionalError::NoSuitableInstance(pt.clone())));
        }
        if lambda && let Some(e) = self.generic_descriptor_error(&target, mt, &desc) {
            return Err(e);
        }
        Ok(TargetInfo {
            target: pt.clone(),
            desc,
        })
    }

    pub(crate) fn wrong_arity(&self, pt: &Type) -> String {
        if !self.syms().ecj && self.cx.sources.options.javac < LAMBDA_PARAMETER_TYPES_SINCE {
            return "incompatible parameter types in lambda expression".to_string();
        }
        let shown = self
            .functional_class(pt)
            .map(|c| self.types().class_symbol(c))
            .unwrap_or_else(|| self.display(pt));
        format!("wrong number of parameters in lambda expression for functional interface {shown}")
    }

    pub(crate) fn functional_class(&self, t: &Type) -> Option<ClassId> {
        let mt = self.types().mt?;
        match t {
            Type::Intersection(i) => i
                .explicit_components()
                .iter()
                .filter_map(|c| c.class_id())
                .find(|&c| mt.is_functional_interface(c)),
            other => other.class_id(),
        }
    }

    pub(crate) fn desc_is_binary(&self, target: &Type) -> bool {
        let Some(class) = self.functional_class(target) else {
            return false;
        };
        let Some(mt) = self.types().mt else {
            return false;
        };
        let Ok(m) = mt.find_descriptor_symbol(class) else {
            return false;
        };
        crate::enter::is_binary_origin_class(self.model(), m.class)
    }

    pub(crate) fn method_descriptor(&self, params: &[Type], ret: &Type) -> Symbol {
        let model = self.model();
        let mut d = String::from("(");
        for p in params {
            d.push_str(&p.erasure(model).descriptor(model));
        }
        d.push(')');
        d.push_str(&ret.erasure(model).descriptor(model));
        Symbol::intern(&d)
    }

    pub(crate) fn functional_info(&self, target: &Type, desc: &MethodType) -> Functional {
        let model = self.model();
        let mt = self.types().mt;
        let comps: Vec<Type> = match target {
            Type::Intersection(i) => i.explicit_components().to_vec(),
            other => vec![other.clone()],
        };
        let functional = mt.and_then(|mt| {
            comps
                .iter()
                .filter_map(|c| c.class_id())
                .find_map(|c| Some((c, mt.find_descriptor_symbol(c).ok()?)))
        });
        let sam = functional.map(|(_, sam)| sam);
        let sam_info = sam.and_then(|m| model.method(m));
        let intersection = matches!(target, Type::Intersection(_));
        let iface = if intersection {
            functional
                .map(|(component, m)| if self.syms().ecj { component } else { m.class })
                .unwrap_or(self.syms().object)
        } else {
            target
                .erasure(model)
                .class_id()
                .unwrap_or(self.syms().object)
        };
        let serializable_class = self.syms().serializable;
        let serializable = comps
            .iter()
            .any(|c| self.types().as_super(c, serializable_class).is_some());
        let mut markers = Vec::new();
        if intersection {
            for c in &comps {
                if let Some(id) = c.erasure(model).class_id()
                    && id != serializable_class
                    && id != iface
                    && id != self.syms().object
                {
                    markers.push(id);
                }
            }
        }
        let sam_desc = sam_info
            .map(|i| i.descriptor)
            .unwrap_or_else(|| Symbol::intern("()V"));
        let all_bridges = mt
            .map(|mt| mt.functional_bridges(target, desc))
            .unwrap_or_default();
        let bridges: Vec<Symbol> = all_bridges
            .iter()
            .filter_map(|&m| model.method(m).map(|i| i.descriptor))
            .filter(|d| *d != sam_desc)
            .collect();
        let alt = intersection || serializable || all_bridges.len() > 1;
        Functional {
            target: target.clone(),
            iface,
            sam_name: sam_info
                .map(|i| i.name)
                .unwrap_or_else(|| Symbol::intern("run")),
            sam_desc,
            inst_desc: self.method_descriptor(&desc.params, &desc.ret),
            desc_params: desc.params.to_vec(),
            desc_ret: desc.ret.clone(),
            desc_thrown: desc.throws.to_vec(),
            serializable,
            markers,
            bridges,
            has_bridges: !all_bridges.is_empty(),
            alt,
        }
    }

    pub(crate) fn ecj_ill_formed_target(
        &mut self,
        pt: &Type,
        explicit: Option<&[Type]>,
        at: merapi_span::Span,
    ) -> bool {
        let ill = self.syms().ecj
            && !self.speculative
            && self
                .types()
                .mt
                .is_some_and(|mt| mt.ecj_ill_formed_target(pt, explicit));
        if ill {
            self.functional_error(
                at,
                "",
                "The target type of this expression is not a well formed parameterized type due to bound(s) mismatch",
            );
        }
        ill
    }

    fn void_expression(&mut self, e: &ast::Expr, v: &Expr, from: usize) -> bool {
        fn results(e: &ast::Expr, out: &mut Vec<ast::Expr>) {
            match strip_parens(e) {
                ast::Expr::ConditionalExpr(c) => {
                    for e in [c.then_expr(), c.else_expr()].into_iter().flatten() {
                        results(&e, out);
                    }
                }
                _ => out.push(e.clone()),
            }
        }
        let mut all = Vec::new();
        results(e, &mut all);
        if all.len() == 1 {
            return matches!(v.ty, Type::Void);
        }
        let ranges = all.iter().map(|e| crate::unused::trimmed_range(e.syntax()));
        let ranges: Vec<_> = ranges.collect();
        let void = |d: &merapi_diag::Diagnostic| {
            let at = d.primary.as_ref().map(|l| l.span.range.start());
            d.key == messages::VOID_NOT_ALLOWED
                && at.is_some_and(|at| ranges.iter().any(|r| r.contains(at)))
        };
        let found = self.diags.iter().skip(from).filter(|d| void(d)).count();
        if found < all.len() {
            return false;
        }
        let kept = self.diags.split_off(from);
        self.diags.extend(kept.into_iter().filter(|d| !void(d)));
        true
    }

    pub(crate) fn functional_error(&mut self, at: merapi_span::Span, fragment: &str, ecj: &str) {
        let msg = indent(fragment, 2);
        self.error(messages::FUNCTIONAL_PROB, at, &[msg, ecj.to_string()]);
    }

    pub(crate) fn lambda_target_span(
        &self,
        l: &ast::LambdaExpr,
        at: merapi_span::Span,
    ) -> merapi_span::Span {
        if !self.syms().ecj {
            return at;
        }
        let mut node = l.syntax().clone();
        while let Some(parent) = node.parent()
            && ast::ParenExpr::cast(parent.clone()).is_some()
        {
            node = parent;
        }
        let begin = start(&node);
        if l.body_block().is_some() {
            match l
                .syntax()
                .children_with_tokens()
                .filter_map(|e| e.into_token())
                .find(|t| t.kind() == ARROW)
            {
                Some(arrow) => crate::enter::span(self.cx.file, begin, arrow.text_range().end()),
                None => at,
            }
        } else {
            crate::enter::span(self.cx.file, begin, node.text_range().end())
        }
    }

    fn ecj_type_ref_start(ty: &ast::Type) -> TextSize {
        match ty {
            ast::Type::ClassType(ct) => match ct.qualifier() {
                Some(q) => Self::ecj_type_ref_start(&ast::Type::ClassType(q)),
                None => ct
                    .name()
                    .map(|n| n.text_range().start())
                    .unwrap_or_else(|| ty.syntax().text_range().start()),
            },
            ast::Type::ArrayType(at) => at
                .element()
                .map(|e| Self::ecj_type_ref_start(&e))
                .unwrap_or_else(|| ty.syntax().text_range().start()),
            _ => ty.syntax().text_range().start(),
        }
    }

    fn ecj_param_type_span(&self, p: &ast::Parameter, ty: &ast::Type) -> merapi_span::Span {
        let mut end = match ty {
            ast::Type::ArrayType(_) => ty.syntax().text_range().end(),
            ast::Type::ClassType(ct) => ct
                .name()
                .map(|n| n.text_range().end())
                .unwrap_or_else(|| ty.syntax().text_range().end()),
            _ => ty.syntax().text_range().end(),
        };
        if p.dims() > 0 {
            if let Some(d) = p.syntax().children().find_map(ast::Dims::cast) {
                end = d.syntax().text_range().end();
            }
        } else if p.is_varargs()
            && let Some(t) = p
                .syntax()
                .children_with_tokens()
                .filter_map(|e| e.into_token())
                .find(|t| t.kind() == ELLIPSIS)
        {
            end = t.text_range().end();
        }
        crate::enter::span(self.cx.file, Self::ecj_type_ref_start(ty), end)
    }

    fn ecj_only_wildcard_mismatch(&self, expected: &Type, arg: &Type) -> bool {
        let (Type::Class(e), Type::Class(a)) = (expected, arg) else {
            return false;
        };
        if e.class != a.class || e.args.len() != a.args.len() || e.args.is_empty() {
            return false;
        }
        let mut only = false;
        for (ea, aa) in e.args.iter().zip(a.args.iter()) {
            if self.types().is_same_type(ea, aa) {
                continue;
            }
            let extends_object = matches!(
                ea,
                Type::Wildcard(w)
                    if matches!(&**w, merapi_model::Wildcard::Extends(b)
                        if matches!(b, Type::Class(c) if c.class == self.syms().object))
            );
            let unbound = matches!(
                aa,
                Type::Wildcard(w) if matches!(&**w, merapi_model::Wildcard::Unbounded)
            );
            if extends_object && unbound {
                only = true;
            } else {
                return false;
            }
        }
        only
    }

    fn ecj_binding_valid(&self, ty: &Type) -> bool {
        match ty {
            Type::Error => false,
            Type::Class(c) => !crate::enter::is_unresolved_class(self.model(), c.class),
            Type::Array(e) => self.ecj_binding_valid(e),
            _ => true,
        }
    }

    fn ecj_expected_proper(&self, ty: &Type) -> bool {
        self.ecj_expected_proper_in(ty, &mut Vec::new())
    }

    fn ecj_expected_proper_in(&self, ty: &Type, seen: &mut Vec<TypeVarId>) -> bool {
        match ty {
            Type::Infer(_) => false,
            Type::Class(c) => {
                c.args.iter().all(|a| self.ecj_expected_proper_in(a, seen))
                    && c.outer
                        .as_ref()
                        .is_none_or(|o| self.ecj_expected_proper_in(o, seen))
            }
            Type::Array(e) => self.ecj_expected_proper_in(e, seen),
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => true,
                Wildcard::Extends(b) | Wildcard::Super(b) => self.ecj_expected_proper_in(b, seen),
            },
            Type::TypeVar(v) => {
                if seen.contains(v) {
                    return true;
                }
                seen.push(*v);
                let proper =
                    <merapi_model::Model as merapi_model::TypeContext>::type_var(self.model(), *v)
                        .is_none_or(|info| {
                            info.bounds().all(|b| self.ecj_expected_proper_in(b, seen))
                        });
                seen.pop();
                proper
            }
            Type::Captured(c) => {
                self.ecj_expected_proper_in(&c.lower, seen)
                    && match &c.wildcard {
                        Wildcard::Unbounded => true,
                        Wildcard::Extends(b) | Wildcard::Super(b) => {
                            self.ecj_expected_proper_in(b, seen)
                        }
                    }
            }
            Type::Intersection(i) => i
                .components
                .iter()
                .all(|c| self.ecj_expected_proper_in(c, seen)),
            _ => true,
        }
    }

    fn ecj_lambda_param_mismatches(
        &mut self,
        l: &ast::LambdaExpr,
        explicit: &[Type],
        expected: &[Type],
        sam: Option<MethodId>,
    ) {
        let params = l.parameters();
        for (i, (arg, exp)) in explicit.iter().zip(expected.iter()).enumerate() {
            if crate::enter::void_rooted(arg) {
                continue;
            }
            let Some(p) = params.get(i) else { continue };
            let Some(ty) = p.ty() else { continue };
            let preserved = matches!(arg, Type::Error).then(|| self.scope.ecj_preserved_type(&ty));
            let cmp = preserved.as_ref().unwrap_or(arg);
            let valid = match &preserved {
                Some(t) => self.ecj_binding_valid(t),
                None => self.ecj_binding_valid(arg),
            };
            if !valid {
                continue;
            }
            let mismatch = if matches!(exp, Type::Error) {
                true
            } else {
                self.ecj_expected_proper(exp)
                    && !self.types().is_same_type(cmp, exp)
                    && !self.ecj_only_wildcard_mismatch(exp, cmp)
            };
            if !mismatch {
                continue;
            }
            let Some(name) = p.name() else { continue };
            let at = self.ecj_param_type_span(p, &ty);
            let name = ast::token_name(&name).into_owned();
            if matches!(exp, Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_)) {
                self.error(messages::INCOMPATIBLE_LAMBDA_PARAMETER_TYPE, at, &[name]);
            } else {
                let shown = sam
                    .and_then(|m| self.ecj_lambda_param_display(m, expected, i))
                    .unwrap_or_else(|| self.display(exp));
                self.error(
                    messages::LAMBDA_PARAMETER_TYPE_MISMATCHED,
                    at,
                    &[name, shown],
                );
            }
        }
    }

    fn ecj_lambda_void_params(
        &mut self,
        l: &ast::LambdaExpr,
        explicit: &[Type],
        at: merapi_span::Span,
    ) {
        let params = l.parameters();
        let mut node = l.syntax().clone();
        while let Some(parent) = node.parent()
            && ast::ParenExpr::cast(parent.clone()).is_some()
        {
            node = parent;
        }
        let at = if node.text_range() == l.syntax().text_range() {
            at
        } else {
            crate::enter::span(self.cx.file, start(&node), node.text_range().end())
        };
        for (i, arg) in explicit.iter().enumerate() {
            if !matches!(arg, Type::Void) {
                continue;
            }
            let Some(p) = params.get(i) else { continue };
            let Some(name) = p.name() else { continue };
            let name = ast::token_name(&name);
            let msg = format!(
                "Cannot bind message for problem (id: 364) \"void is an invalid type for the parameter {{1}} of a method\" with arguments: {{{name}}}"
            );
            self.functional_error(at, "", &msg);
        }
        for (i, arg) in explicit.iter().enumerate() {
            if !matches!(arg, Type::Array(_)) || !crate::enter::void_rooted(arg) {
                continue;
            }
            let Some(p) = params.get(i) else { continue };
            let Some(ty) = p.ty() else { continue };
            let at = self.ecj_param_type_span(p, &ty);
            self.error(messages::VOID_ARRAY_TYPE, at, &[]);
        }
    }

    pub(crate) fn check_synthetic_class(&mut self, ty: &Type, pos: TextSize, functional: bool) {
        if self.syms().ecj {
            return;
        }
        let bounds: Vec<Type> = match ty {
            Type::Intersection(i) => i.components.to_vec(),
            Type::Class(_) => vec![ty.clone()],
            _ => return,
        };
        let desc = if functional {
            self.functional_class(ty).and_then(|c| {
                self.types()
                    .mt
                    .and_then(|mt| mt.find_descriptor_symbol(c).ok())
            })
        } else {
            None
        };
        let found = self.cx.check_synthetic_implementations(&bounds, pos, desc);
        self.diags.extend(found);
    }

    pub(crate) fn explicit_lambda_params(&mut self, l: &ast::LambdaExpr) -> Option<Vec<Type>> {
        let params = l.parameters();
        if params.is_empty() {
            return Some(Vec::new());
        }
        if !l.has_explicit_types() {
            return None;
        }
        let all_var = params
            .iter()
            .all(|p| matches!(p.ty(), Some(ast::Type::ClassType(c)) if self.is_lambda_var(&c)));
        if all_var {
            return None;
        }
        if self.syms().ecj
            && params
                .iter()
                .any(|p| p.ty().is_some() && p.name().is_none())
        {
            return None;
        }
        let mut out = Vec::new();
        for p in &params {
            let mut ty = match p.ty() {
                Some(t) => self.resolve_type_node(&t),
                None => Type::Error,
            };
            for _ in 0..p.dims() {
                ty = Type::array(ty);
            }
            if p.is_varargs() {
                ty = Type::array(ty);
            }
            out.push(ty);
        }
        Some(out)
    }

    pub(crate) fn lambda_body(
        &mut self,
        l: &ast::LambdaExpr,
        param_types: &[Type],
        ret: &Type,
        speculative: bool,
    ) -> LambdaBody<'c> {
        let node = l.syntax();
        let lambda_pos = start(node);
        self.scopes.push(Vec::new());
        let saved_lambda_start = self.lambda_start.replace(self.locals.len());
        self.lambda_params = true;
        let mut params = Vec::new();
        let mut preceding_lens: Vec<usize> = Vec::new();
        for (i, p) in l.parameters().iter().enumerate() {
            let Some(tok) = p.name() else {
                continue;
            };
            let name = Symbol::intern(&ast::token_name(&tok));
            let pos = tok.text_range().start();
            let at = crate::enter::node_span(self.cx.file, pos, p.syntax());
            if !(self.defers_lints() && l.has_explicit_types()) {
                self.deprecated_no_effect(p.modifiers().as_ref(), at);
            }
            let is_final = p.modifiers().is_some_and(|m| m.has(FINAL_KW));
            let ty = param_types.get(i).cloned().unwrap_or(Type::Error);
            let mut param_annos = Vec::new();
            let mut param_preceding_len = 0usize;
            let mut decl_annos = Vec::new();
            if !speculative {
                let var = p.ty().is_none_or(|t| {
                    self.lambda_var_source() >= 10
                        && matches!(&t, ast::Type::ClassType(c) if c.qualifier().is_none()
                            && c.name().is_some_and(|n| n.text() == "var"))
                });
                let shown = ast::token_name(&tok).to_string();
                let explicit = if var { None } else { p.ty() };
                let untyped = var && p.ty().is_some() && !self.syms().ecj;
                if untyped {
                    self.untyped_vars.push((name, at));
                }
                decl_annos = self.body_annotations(
                    p.modifiers().as_ref(),
                    explicit.as_ref(),
                    if var && p.ty().is_some() {
                        crate::annotate::DeclKind::VarParameter
                    } else {
                        crate::annotate::DeclKind::Parameter
                    },
                    &shown,
                );
                if untyped {
                    self.untyped_vars.pop();
                }
                if let Some(t) = &explicit {
                    let varargs = usize::from(p.is_varargs());
                    let depth = crate::annotate::type_array_depth(Some(t));
                    let mut stripped = ty.clone();
                    for _ in 0..varargs {
                        if let Type::Array(e) = stripped {
                            stripped = (*e).clone();
                        }
                    }
                    let (collected, preceding_len) = self.collect_type_annos_parts(
                        p.syntax(),
                        t,
                        &stripped,
                        vec![(0u8, 0u8); p.dims()],
                    );
                    param_annos = collected;
                    crate::annotate::insert_varargs_level(
                        &mut param_annos,
                        p.dims() + depth,
                        varargs,
                    );
                    let mark = self.diags.len();
                    let dims_annos = self.dims_annotations(p.syntax(), 0);
                    param_annos.splice(preceding_len..preceding_len, dims_annos);
                    if p.is_varargs() {
                        let path = vec![(0u8, 0u8); p.dims() + depth];
                        self.direct_annotations(p.syntax(), &path, &mut param_annos);
                    }
                    self.defer_type_annotation_diags(mark);
                    let javac = self.cx.sources.options.javac;
                    let duplicated = match self.init_field {
                        Some(Some(_)) => (24..=27).contains(&javac),
                        Some(None) => (21..=27).contains(&javac),
                        None => false,
                    };
                    if duplicated && preceding_len < param_annos.len() {
                        let mut paths: Vec<&Vec<(u8, u8)>> = param_annos[preceding_len..]
                            .iter()
                            .map(|anno| &anno.1)
                            .collect();
                        paths.sort();
                        paths.dedup();
                        let primary = param_annos.clone();
                        for _ in 1..paths.len() {
                            param_annos.extend(primary.iter().cloned());
                        }
                        param_annos.extend(primary[..preceding_len].iter().cloned());
                    }
                    param_preceding_len = preceding_len;
                }
                if self.identity_on() && crate::identity::requires_identity(self.model(), &ty) {
                    let saved = self.suppress;
                    self.suppress |= crate::lint::variable_suppressions(p.modifiers().as_ref());
                    match &explicit {
                        Some(t) => self.identity_decl_node(&ty, t.syntax(), saved, p.syntax()),
                        None => match p.ty() {
                            Some(t) => {
                                self.identity_decl_at(&ty, start(t.syntax()), saved, p.syntax())
                            }
                            None if self.cx.sources.options.javac <= 26 => {
                                self.identity_decl_at(&ty, start(p.syntax()), saved, p.syntax())
                            }
                            None => {}
                        },
                    }
                    self.suppress = saved;
                }
            }
            let ecj_void = self.syms().ecj
                && matches!(p.ty(), Some(t) if !matches!(&t, ast::Type::ClassType(c) if self.is_lambda_var(c)))
                && crate::enter::void_rooted(&ty);
            let id = self.declare_local(
                name,
                ty,
                pos,
                (!speculative && !ecj_void).then_some(at),
                LocalInfo {
                    is_final,
                    constant: None,
                    has_init: true,
                    kind: VarKind::Param,
                },
            );
            if ecj_void && let Some(scope) = self.scopes.last_mut() {
                scope.retain(|&x| x != id);
            }
            let written = p
                .ty()
                .is_some_and(|t| !matches!(&t, ast::Type::ClassType(c) if self.is_lambda_var(c)));
            if !written {
                self.inferred_locals.push(id);
            }
            self.locals[id.index()].annos = param_annos;
            self.locals[id.index()].decl_annos = decl_annos;
            params.push(id);
            preceding_lens.push(param_preceding_len);
        }
        let mut param_annos: Vec<(u8, crate::annotate::PathAnno)> = Vec::new();
        if self.cx.sources.options.javac < 27 {
            for (i, (id, preceding_len)) in params.iter().zip(preceding_lens.iter()).enumerate() {
                let annos = &self.locals[id.index()].annos;
                for anno in &annos[..*preceding_len] {
                    param_annos.push((i as u8, anno.clone()));
                }
            }
            for (i, (id, preceding_len)) in params.iter().zip(preceding_lens.iter()).enumerate() {
                let annos = &self.locals[id.index()].annos;
                for anno in &annos[*preceding_len..] {
                    param_annos.push((i as u8, anno.clone()));
                }
            }
        } else {
            for (i, id) in params.iter().enumerate() {
                let annos = &self.locals[id.index()].annos;
                for anno in annos {
                    param_annos.push((i as u8, anno.clone()));
                }
            }
        }
        self.lambda_params = false;
        let saved_targets = std::mem::take(&mut self.targets);
        let saved_poly_args = std::mem::take(&mut self.poly_args);
        let saved_classes = std::mem::take(&mut self.boolean_or_numeric_cache);
        let saved_yields = std::mem::take(&mut self.yields);
        let saved_ret = self.ret.replace(ret.clone());
        let saved_lambda = self.lambda.replace(LambdaCx {
            ret: ret.clone(),
            speculative,
            returns: Vec::new(),
        });
        let saved_lambda_ctor = self.lambda_in_ctor;
        self.lambda_in_ctor |= self.in_ctor;
        let saved_ctor = std::mem::replace(&mut self.in_ctor, false);
        let saved_speculative = std::mem::replace(&mut self.speculative, speculative);
        let mut expression = false;
        let mut expr_stmt = false;
        let mut void_target = None;
        let mut can_complete = false;
        let missing_param_type =
            self.syms().ecj && param_types.iter().any(|t| matches!(t, Type::Error));
        let body = if let Some(b) = l.body_block() {
            let block = self.block(&b);
            can_complete =
                crate::flow::can_complete_normally_for(self.cx.file, &block, self.syms().ecj);
            if !speculative
                && can_complete
                && !missing_param_type
                && !matches!(ret, Type::Void | Type::Error)
            {
                let at = self.lambda_target_span(l, self.span_at(lambda_pos, node));
                if self.syms().ecj {
                    let mut values = Vec::new();
                    let mut void = false;
                    lambda_returns(l, &mut values, &mut void);
                    if !void {
                        if values.is_empty() && self.ecj_lambda_argument {
                            let missing =
                                "bad return type in lambda expression\n  missing return value";
                            self.functional_error(
                                at,
                                &self.in_context(node, missing),
                                &format!(
                                    "This lambda expression must return a result of type {}",
                                    self.display(ret)
                                ),
                            );
                        } else {
                            self.error(messages::MISSING_RETURN, at, &[self.display(ret)]);
                        }
                    }
                } else {
                    let missing = if self.types().syms.raw {
                        format!(
                            "bad return type in lambda expression\n  (compiler.misc.missing.ret.val: {})",
                            self.display(ret)
                        )
                    } else {
                        "bad return type in lambda expression\n  missing return value".to_string()
                    };
                    self.functional_error(
                        at,
                        &self.in_context(node, &missing),
                        &format!(
                            "This lambda expression must return a result of type {}",
                            self.display(ret)
                        ),
                    );
                }
            }
            block
        } else if let Some(e) = l.body_expr() {
            expression = true;
            expr_stmt = is_expression_statement(&e);
            void_target = self.void_target(&e, ret);
            let pos = start(e.syntax());
            let end = e.syntax().text_range().end();
            let stmt = if speculative {
                let (v, arg) = self.spec_arg(&e);
                let r = SpecReturn {
                    standalone: matches!(arg, ArgType::Standalone(_)),
                    arg: Some(arg),
                    ty: v.ty.clone(),
                    pos: self.return_pos(&e),
                    at: v.pos,
                    constant: int_constant(&v),
                };
                if let Some(cx) = self.lambda.as_mut() {
                    cx.returns.push(r);
                }
                if matches!(ret, Type::Void) {
                    StmtKind::Expr(v)
                } else {
                    StmtKind::Return(Some(v))
                }
            } else if matches!(ret, Type::Void) {
                let from = self.diags.len();
                let javac = !self.syms().ecj;
                let v = match void_target {
                    Some(_) if javac => {
                        let context = Some(node);
                        self.void_result(&e, context);
                        Expr::error(pos)
                    }
                    _ => self.expr(&e),
                };
                let missing = self
                    .diags
                    .iter()
                    .skip(from)
                    .any(|d| !self.syms().ecj && d.key == messages::CANT_ACCESS_MISSING_OUTER);
                if !expr_stmt && !missing && !(javac && void_target.is_some()) {
                    let mut at = self.span_of(e.syntax());
                    let yields = !self.syms().ecj || !self.void_expression(&e, &v, from);
                    if self.syms().ecj {
                        at = merapi_span::Span::new(
                            at.file,
                            crate::unused::trimmed_range(e.syntax()),
                        );
                    }
                    if !self.syms().ecj {
                        at = self.span_at(TextSize::from(self.return_pos(&e)), e.syntax());
                    }
                    let void = void_body_message(None);
                    self.functional_error(
                        at,
                        &self.in_context(node, &void),
                        match yields {
                            true => "Void methods cannot return a value",
                            false => "Invalid expression as statement",
                        },
                    );
                }
                StmtKind::Expr(v)
            } else {
                StmtKind::Return(Some(self.lambda_return_value(&e, ret)))
            };
            Block {
                stmts: vec![Stmt { kind: stmt, pos }],
                end,
            }
        } else {
            Block::default()
        };
        self.in_ctor = saved_ctor;
        self.lambda_in_ctor = saved_lambda_ctor;
        self.speculative = saved_speculative;
        let cx = std::mem::replace(&mut self.lambda, saved_lambda);
        self.ret = saved_ret;
        self.targets = saved_targets;
        self.poly_args = saved_poly_args;
        self.boolean_or_numeric_cache = saved_classes;
        self.yields = saved_yields;
        self.lambda_start = saved_lambda_start;
        self.scopes.pop();
        LambdaBody {
            params,
            param_annos,
            body,
            expression,
            can_complete,
            returns: cx.map(|c| c.returns).unwrap_or_default(),
            expr_stmt,
            void_target,
            resolved: Vec::new(),
        }
    }

    pub(crate) fn void_result(
        &mut self,
        e: &ast::Expr,
        lambda: Option<&merapi_syntax::SyntaxNode>,
    ) {
        let Some(target) = self.void_target(e, &Type::Void) else {
            let _ = self.expr(e);
            return;
        };
        let inner = strip_parens(e);
        if let ast::Expr::ConditionalExpr(c) = &inner
            && let Some(condition) = c.condition()
        {
            let _ = self.boolean_expr(&condition);
        }
        let at = self.span_at(TextSize::from(self.return_pos(e)), e.syntax());
        let shown = match lambda {
            Some(node) => self.in_context(node, &void_body_message(Some(target))),
            None => target.to_string(),
        };
        self.functional_error(at, &shown, "");
        let from = self.diags.len();
        match &inner {
            ast::Expr::SwitchExpr(_) => {
                let _ = self.expr(e);
            }
            ast::Expr::LambdaExpr(l) => {
                let _ = self.recover_lambda(l);
            }
            _ => {}
        }
        let mut index = 0;
        self.diags.retain(|d| {
            index += 1;
            index <= from || d.key != messages::VOID_NOT_ALLOWED
        });
    }

    fn void_target(&mut self, e: &ast::Expr, ret: &Type) -> Option<&'static str> {
        if self.syms().ecj || !self.speculative && !matches!(ret, Type::Void) {
            return None;
        }
        match strip_parens(e) {
            inner @ ast::Expr::ConditionalExpr(_) if !self.boolean_or_numeric(&inner) => {
                Some("target-type for conditional expression cannot be void")
            }
            ast::Expr::SwitchExpr(_) => Some("target-type for switch expression cannot be void"),
            ast::Expr::LambdaExpr(_) | ast::Expr::MethodRef(_) => {
                Some("void is not a functional interface")
            }
            _ => None,
        }
    }

    pub(crate) fn spec_arg(&mut self, e: &ast::Expr) -> (Expr, ArgType<'c>) {
        let inner = strip_parens(e);
        if is_functional_expr(&inner) {
            let (v, arg, _) = self.arg_of(e);
            return (v, arg);
        }
        if let ast::Expr::SwitchExpr(sw) = &inner
            && self.types().mt.is_some()
        {
            return match self.switch_arg(sw) {
                Some((v, Some(arg))) => (v, arg),
                Some((v, None)) => (v, ArgType::Standalone(Type::Error)),
                None => {
                    let pos = crate::attr::start(sw.syntax());
                    (Expr::error(pos), ArgType::Standalone(Type::Error))
                }
            };
        }
        if let ast::Expr::ConditionalExpr(c) = &inner
            && self.types().mt.is_some()
        {
            let mark = self.diags.len();
            let found_mark = crate::find::mark();
            let v = self.expr(e);
            let nested_mark = self.cx.nested.borrow().len();
            let arg = self.conditional_arg(c);
            self.cx.nested.borrow_mut().truncate(nested_mark);
            if let Some(arg) = arg {
                self.diags.truncate(mark);
                crate::find::truncate(found_mark);
                return (v, arg);
            }
            let t = ArgType::Standalone(self.arg_capture(&v));
            return (v, t);
        }
        if crate::infer::is_poly_call(&inner) && self.types().mt.is_some() {
            let mark = self.diags.len();
            let found_mark = crate::find::mark();
            self.poly_mode = true;
            self.last_partial = None;
            let v = self.expr(e);
            self.poly_mode = false;
            if let Some(p) = self.last_partial.take().filter(|_| !v.is_error()) {
                self.diags.truncate(mark);
                crate::find::truncate(found_mark);
                return (v, ArgType::Call(p));
            }
            let t = ArgType::Standalone(self.arg_capture(&v));
            return (v, t);
        }
        let v = self.expr(e);
        let t = if matches!(inner, ast::Expr::ArrayAccess(_)) && !self.syms().ecj {
            ArgType::Standalone(v.ty.clone())
        } else {
            ArgType::Standalone(self.arg_capture(&v))
        };
        (v, t)
    }

    pub(crate) fn lambda_return_value(&mut self, e: &ast::Expr, ret: &Type) -> Expr {
        if self.syms().ecj {
            self.ecj_expect(e, ret);
        }
        let v = self.expr_targeted(e, ret);
        if matches!(v.ty, Type::Error) || matches!(ret, Type::Error) {
            return v;
        }
        let mut via_capture = None;
        let key = if matches!(v.ty, Type::Void) {
            Some(messages::INCOMPATIBLE_TYPES)
        } else {
            match self.conversion_error(&v, ret) {
                Some(key) => {
                    let captured = self.arg_capture(&v);
                    if captured == v.ty {
                        Some(key)
                    } else {
                        let mut probe = Expr::new(ExprKind::Error, captured.clone(), v.pos);
                        probe.constant = v.constant.clone();
                        let still = self.conversion_error(&probe, ret).map(|_| key);
                        if still.is_none() {
                            via_capture = Some(captured);
                        }
                        still
                    }
                }
                None => None,
            }
        };
        if let Some(key) = key {
            let found = self.display(&self.shown_type(&v));
            let req = self.display(ret);
            let detail = if key.code == messages::POSSIBLE_LOSS.code {
                format!("possible lossy conversion from {found} to {req}")
            } else {
                format!("{found} cannot be converted to {req}")
            };
            let at = self.span_of(e.syntax());
            if self.ecj_uninferred_diamond(&strip_parens(e), at) {
                return Expr::error(v.pos);
            }
            let fragment = match self.syms().ecj {
                true => format!("bad return type in lambda expression\n  {detail}"),
                false => self.in_context(e.syntax(), &detail),
            };
            self.functional_error(
                at,
                &fragment,
                &format!("Type mismatch: cannot convert from {found} to {req}"),
            );
            return Expr::new(v.kind, Type::Error, v.pos);
        }
        let mut v = v;
        if let Some(captured) = via_capture {
            v.ty = captured;
        }
        if self.is_unchecked_conversion(&v.ty, ret) && !self.checked_as_argument(e.syntax()) {
            let inner = strip_parens(e);
            self.warn_unchecked_result(inner.syntax(), &v.ty, ret);
        }
        self.coerce(v, ret)
    }

    pub(crate) fn javac_unwrapped(&self, e: &ast::Expr) -> ast::Expr {
        match self.syms().ecj {
            true => e.clone(),
            false => strip_parens(e),
        }
    }

    fn return_pos(&self, e: &ast::Expr) -> u32 {
        u32::from(match self.syms().ecj {
            true => start(e.syntax()),
            false => self.pref_of(strip_parens(e).syntax()),
        })
    }

    pub(crate) fn lambda_return_stmt(
        &mut self,
        r: &ast::ReturnStmt,
        node: &merapi_syntax::SyntaxNode,
    ) -> StmtKind {
        let (speculative, ret) = match &self.lambda {
            Some(cx) => (cx.speculative, cx.ret.clone()),
            None => return StmtKind::Return(None),
        };
        let at = self.span_at(start(node), node);
        if speculative {
            return match r.expr() {
                Some(e) => {
                    let (v, arg) = self.spec_arg(&e);
                    let pos = self.return_pos(&e);
                    let ret_spec = SpecReturn {
                        standalone: matches!(arg, ArgType::Standalone(_)),
                        arg: Some(arg),
                        ty: v.ty.clone(),
                        pos,
                        at: v.pos,
                        constant: int_constant(&v),
                    };
                    if let Some(cx) = self.lambda.as_mut() {
                        cx.returns.push(ret_spec);
                    }
                    StmtKind::Return(Some(v))
                }
                None => {
                    let ret_spec = SpecReturn {
                        arg: None,
                        ty: Type::Void,
                        pos: u32::from(start(node)),
                        at: start(node),
                        standalone: true,
                        constant: None,
                    };
                    if let Some(cx) = self.lambda.as_mut() {
                        cx.returns.push(ret_spec);
                    }
                    StmtKind::Return(None)
                }
            };
        }
        match (r.expr(), &ret) {
            (Some(e), Type::Void) if !self.syms().ecj => {
                let shown = self.in_context(e.syntax(), "unexpected return value");
                self.functional_error(self.span_of(e.syntax()), &shown, "");
                self.void_result(&e, Some(e.syntax()));
                StmtKind::Return(None)
            }
            (Some(e), Type::Void) => {
                let v = self.expr(&e);
                if v.is_error() || matches!(v.ty, Type::Error) {
                    return StmtKind::Return(None);
                }
                self.functional_error(
                    at,
                    "unexpected return value",
                    "Void methods cannot return a value",
                );
                StmtKind::Return(None)
            }
            (Some(e), ty) => {
                let ty = ty.clone();
                StmtKind::Return(Some(self.lambda_return_value(&e, &ty)))
            }
            (None, Type::Void | Type::Error) => StmtKind::Return(None),
            (None, ty) => {
                let broken = self.cx.sources.options.ecj.active
                    && r.syntax().children().any(|c| c.kind() == ERROR);
                if !broken {
                    let shown = self.display(ty);
                    if self.syms().ecj {
                        self.error(messages::MISSING_RETURN, at, &[shown]);
                    } else {
                        let owner = r.syntax().ancestors().find(|a| a.kind() == LAMBDA_EXPR);
                        let missing = if self.types().syms.raw {
                            format!(
                                "bad return type in lambda expression\n  (compiler.misc.missing.ret.val: {})",
                                self.display(ty)
                            )
                        } else {
                            "bad return type in lambda expression\n  missing return value"
                                .to_string()
                        };
                        let missing = match owner {
                            Some(l) => self.in_context(&l, &missing),
                            None => missing,
                        };
                        self.functional_error(
                            at,
                            &missing,
                            &format!("This lambda expression must return a result of type {shown}"),
                        );
                    }
                }
                StmtKind::Return(None)
            }
        }
    }

    pub(crate) fn ecj_missing_target(&mut self, node: &merapi_syntax::SyntaxNode) -> bool {
        let formal = std::mem::take(&mut self.ecj_missing_formal);
        let parent = node.ancestors().skip(1).find(|a| a.kind() != PAREN_EXPR);
        self.syms().ecj
            && !self.speculative
            && (formal
                || self.lambda.is_none()
                    && parent
                        .is_some_and(|p| matches!(p.kind(), VARIABLE_DECLARATOR | RETURN_STMT)))
    }

    pub(crate) fn missing_functional(&self, pt: &Type) -> Option<ClassId> {
        let Type::Class(c) = pt else {
            return None;
        };
        let model = self.model();
        if crate::enter::hierarchy_complete(model, c.class)
            || self.cx.sources.options.ecj.active
            || self.speculative
            || self.constant_only
            || crate::find::active()
            || !model.complete(c.class).is_ok_and(|i| i.is_interface())
        {
            return None;
        }
        let missing = self.cx.sources.hierarchy_missing(model, c.class);
        missing.first().copied()
    }

    pub fn lambda_expr(&mut self, l: &ast::LambdaExpr, pt: Option<Type>) -> Expr {
        let argument = std::mem::replace(&mut self.lambda_is_argument, false);
        let missing = pt
            .as_ref()
            .filter(|_| !argument)
            .and_then(|pt| self.missing_functional(pt));
        let mark = self.diags.len();
        let e = self.lambda_expr_in(l, pt, argument);
        if let Some(class) = missing {
            let at = self.span_of(l.syntax());
            self.push_missing(class, at, mark);
        }
        self.lambda_is_argument = argument;
        e
    }

    pub(crate) fn checked_as_argument(&self, source: &merapi_syntax::SyntaxNode) -> bool {
        if self.syms().ecj {
            return false;
        }
        let (contexts, outermost) = Self::checked_source(source);
        !contexts.is_empty() && outermost.parent().is_some_and(|p| p.kind() == ARG_LIST)
    }

    pub(crate) fn checked_in_argument(&self, source: &merapi_syntax::SyntaxNode) -> bool {
        let argument = |p: merapi_syntax::SyntaxNode| p.kind() == ARG_LIST;
        !self.syms().ecj
            && Self::checked_source(source)
                .1
                .parent()
                .is_some_and(argument)
    }

    fn check_contexts(source: &merapi_syntax::SyntaxNode) -> Vec<&'static str> {
        Self::checked_source(source).0
    }

    fn checked_source(
        source: &merapi_syntax::SyntaxNode,
    ) -> (Vec<&'static str>, merapi_syntax::SyntaxNode) {
        let mut contexts = Vec::new();
        let mut node = source.clone();
        while let Some(parent) = node.parent() {
            let (context, outer) = match parent.kind() {
                PAREN_EXPR | EXPR_STMT => {
                    node = parent;
                    continue;
                }
                CONDITIONAL_EXPR => {
                    let cond = ast::ConditionalExpr::cast(parent.clone());
                    let cond = cond.and_then(|c| c.condition());
                    if cond.is_some_and(|c| *c.syntax() == node) {
                        break;
                    }
                    ("bad type in conditional expression", Some(parent))
                }
                LAMBDA_EXPR => ("bad return type in lambda expression", Some(parent)),
                RETURN_STMT => {
                    let owner = parent.ancestors().find(|a| {
                        matches!(
                            a.kind(),
                            LAMBDA_EXPR | METHOD_DECL | CONSTRUCTOR_DECL | CLASS_BODY
                        )
                    });
                    let lambda = owner.filter(|o| o.kind() == LAMBDA_EXPR);
                    ("bad return type in lambda expression", lambda)
                }
                YIELD_STMT | SWITCH_RULE => {
                    let owner = parent
                        .ancestors()
                        .find(|a| matches!(a.kind(), SWITCH_EXPR | SWITCH_STMT));
                    let switch = owner.filter(|o| o.kind() == SWITCH_EXPR);
                    ("bad type in switch expression", switch)
                }
                _ => break,
            };
            let Some(outer) = outer else {
                break;
            };
            contexts.push(context);
            node = outer;
        }
        (contexts, node)
    }

    pub(crate) fn nested_context(&self, source: &merapi_syntax::SyntaxNode) -> bool {
        !self.syms().ecj && Self::check_contexts(source).len() > 1
    }

    pub(crate) fn in_context(&self, source: &merapi_syntax::SyntaxNode, fragment: &str) -> String {
        let mut out = fragment.to_string();
        if !self.syms().ecj {
            for context in Self::check_contexts(source) {
                out = format!("{context}\n  {}", out.replace('\n', "\n  "));
            }
        }
        out
    }

    pub(crate) fn explicit_mismatch_detail(
        source: &merapi_syntax::SyntaxNode,
        found: Type,
        req: Type,
    ) -> MethodCheckDetail {
        let mut detail = match numeric(&found) && numeric(&req) {
            true => MethodCheckDetail::PossibleLossOfPrecision { found, req },
            false => MethodCheckDetail::InconvertibleTypes { found, req },
        };
        let mut node = source.clone();
        while let Some(parent) = node.parent() {
            let wrapper = match parent.kind() {
                PAREN_EXPR | SWITCH_EXPR => None,
                CONDITIONAL_EXPR => Some("bad type in conditional expression"),
                LAMBDA_EXPR => Some("bad return type in lambda expression"),
                RETURN_STMT => {
                    let owner = parent.ancestors().skip(1).find(|a| {
                        matches!(
                            a.kind(),
                            LAMBDA_EXPR | METHOD_DECL | CONSTRUCTOR_DECL | CLASS_BODY
                        )
                    });
                    match owner {
                        Some(o) if o.kind() == LAMBDA_EXPR => {
                            detail = MethodCheckDetail::functional_with(
                                u32::from(start(source)),
                                "bad return type in lambda expression",
                                detail,
                            );
                            node = o;
                            continue;
                        }
                        _ => break,
                    }
                }
                YIELD_STMT | SWITCH_RULE => {
                    let Some(switch) = parent.ancestors().find(|a| a.kind() == SWITCH_EXPR) else {
                        break;
                    };
                    detail = MethodCheckDetail::functional_with(
                        u32::from(start(source)),
                        "bad type in switch expression",
                        detail,
                    );
                    node = switch;
                    continue;
                }
                _ => break,
            };
            if let Some(wrapper) = wrapper {
                detail =
                    MethodCheckDetail::functional_with(u32::from(start(source)), wrapper, detail);
            }
            node = parent;
        }
        detail
    }

    fn lambda_expr_in(&mut self, l: &ast::LambdaExpr, pt: Option<Type>, argument: bool) -> Expr {
        let node = l.syntax();
        let pos = start(node);
        let at = self.span_at(pos, node);
        let at_target = self.lambda_target_span(l, at);
        let mixed = self.ecj_mixed_var_param(l);
        if self.syms().ecj && self.cx.sources.options.source < 10 && !self.speculative {
            let count = mixed.map_or(usize::MAX, |(resolved, _)| resolved);
            for p in l.parameters().iter().take(count) {
                if let Some(t) = p.ty()
                    && matches!(&t, ast::Type::ClassType(c) if self.is_lambda_var(c))
                {
                    self.resolve_type_node(&t);
                }
            }
        }
        if let Some((resolved, name)) = mixed {
            if !self.speculative {
                for p in l.parameters().iter().take(resolved) {
                    let Some(t) = p.ty() else { continue };
                    if matches!(&t, ast::Type::ClassType(c) if self.is_lambda_var(c)) {
                        if name.is_none() {
                            let at = self.span_of(t.syntax());
                            self.error(messages::VAR_NOT_ALLOWED_HERE, at, &[]);
                        }
                        continue;
                    }
                    let ty = self.resolve_type_node(&t);
                    let array = matches!(ty, Type::Array(_)) || p.dims() > 0 || p.is_varargs();
                    if array && crate::enter::void_rooted(&ty) {
                        let at = self.ecj_param_type_span(p, &t);
                        self.error(messages::VOID_ARRAY_TYPE, at, &[]);
                    }
                }
                if let Some(name) = name {
                    self.error(
                        merapi_syntax::messages::INVALID_LAMBDA_PARAMETER_DECLARATION,
                        name,
                        &[],
                    );
                } else {
                    let mut fork = self.fork();
                    let n = l.parameters().len();
                    let _ = fork.lambda_body(l, &vec![Type::Error; n], &Type::Error, false);
                    self.diags.extend(std::mem::take(&mut fork.diags));
                }
            }
            return Expr::error(pos);
        }
        let pt = match pt {
            Some(Type::Error) => {
                if self.ecj_missing_target(l.syntax()) {
                    self.functional_error(
                        at_target,
                        "",
                        "The target type of this expression must be a functional interface",
                    );
                }
                return self.recover_lambda(l);
            }
            Some(t) if self.speculative => return Expr::new(ExprKind::Error, t, pos),
            Some(t) => t,
            None => {
                self.error(messages::UNEXPECTED_LAMBDA, at_target, &[]);
                return self.recover_lambda(l);
            }
        };
        let explicit = self.explicit_lambda_params(l);
        if let Some(tys) = &explicit {
            for (p, ty) in l.parameters().iter().zip(tys) {
                let Some(node) = p.ty() else {
                    continue;
                };
                let mut base = ty;
                for _ in 0..p.dims() + usize::from(p.is_varargs()) {
                    if let Type::Array(e) = base {
                        base = e;
                    }
                }
                let mark = self.diags.len();
                if !self.syms().ecj && matches!(node, ast::Type::VoidType(_)) {
                    let at = self.span_at(start(node.syntax()), node.syntax());
                    self.error(messages::VOID_NOT_ALLOWED, at, &[]);
                }
                self.validate_type(&node, base, true);
                self.settle_lints(mark, None);
                if self.defers_lints()
                    && let Some(tok) = p.name()
                {
                    let at =
                        crate::enter::node_span(self.cx.file, tok.text_range().start(), p.syntax());
                    self.deprecated_no_effect(p.modifiers().as_ref(), at);
                }
            }
        }
        if self.syms().ecj {
            for p in l.parameters() {
                let mods = p.modifiers();
                let flags = crate::enter::modifier_flags(mods.as_ref());
                if !self.speculative {
                    self.diags.extend(crate::enter::strictfp_warnings(
                        true,
                        self.cx.sources.options.source,
                        mods.as_ref(),
                        flags,
                        self.span_of(p.syntax()),
                    ));
                }
                let flags = flags.0;
                if flags & 0xfff & !merapi_model::Flags::FINAL.0 != 0
                    && let Some(name) = p.name()
                {
                    let at = merapi_span::Span::new(self.cx.file, name.text_range());
                    let shown = ast::token_name(&name).to_string();
                    self.error(messages::ECJ_PARAMETER_MODIFIER, at, &[shown]);
                }
            }
        }
        if self.ecj_ill_formed_target(&pt, explicit.as_deref(), at_target) {
            return self.recover_lambda(l);
        }
        if self.ecj_missing_functional(&pt, l.syntax()) {
            self.functional_error(
                at_target,
                "",
                "The target type of this expression must be a functional interface",
            );
            return self.recover_lambda(l);
        }
        let info = match self.target_info(&pt, explicit.as_deref(), true) {
            Ok(i) => i,
            Err(frag) => {
                let ecj = if self.syms().ecj && frag.contains("is generic") {
                    self.ecj_generic_lambda_message(&pt).unwrap_or_else(|| {
                        "The target type of this expression must be a functional interface"
                            .to_string()
                    })
                } else {
                    "The target type of this expression must be a functional interface".to_string()
                };
                self.functional_error(at_target, &self.in_context(l.syntax(), &frag), &ecj);
                return self.recover_lambda(l);
            }
        };
        if self.syms().ecj
            && explicit.is_some()
            && matches!(pt, Type::Class(_) | Type::Intersection(_))
            && info.target != pt
            && !self.types().is_subtype(&info.target, &pt)
        {
            let found = self.display(&info.target);
            let req = self.display(&pt);
            let at = crate::enter::node_span(self.cx.file, start(node), node);
            self.error(messages::INCOMPATIBLE_TYPES, at, &[found, req]);
            return self.recover_lambda(l);
        }
        self.check_synthetic_class(&info.target, pos, true);
        if self.cx.sources.options.ecj.active && !self.speculative && info.desc.tvars.is_empty() {
            self.ecj_kosher_descriptor(&info.target, &info.desc, at_target);
        }
        let nparams = l.parameters().len();
        let unnamed_typed = self.syms().ecj
            && l.parameters()
                .iter()
                .any(|p| p.ty().is_some() && p.name().is_none());
        let ecj_mode = self.cx.sources.options.ecj.active && !self.speculative;
        let sam = if ecj_mode {
            self.functional_class(&info.target).and_then(|c| {
                self.types()
                    .mt
                    .and_then(|mt| mt.find_descriptor_symbol(c).ok())
            })
        } else {
            None
        };
        if nparams != info.desc.params.len() && !unnamed_typed {
            let javac = !self.syms().ecj && !self.speculative;
            if javac && explicit.is_some() {
                self.recover_lambda_body(l, None, &info.desc.ret);
            }
            let frag = self.wrong_arity(&info.target);
            let mut ecj = String::from(
                "Lambda expression's signature does not match the signature of the functional interface method",
            );
            if let Some(mid) = sam {
                ecj.push(' ');
                ecj.push_str(&self.ecj_sam_short_signature(mid, &info.desc.params));
            }
            let frag = self.in_context(l.syntax(), &frag);
            self.functional_error(at_target, &frag, &ecj);
            if ecj_mode && let Some(ex) = &explicit {
                self.ecj_lambda_void_params(l, ex, at);
                self.ecj_lambda_param_mismatches(l, ex, &info.desc.params, sam);
            }
            if explicit.is_some()
                && !self.speculative
                && let Some(mid) = sam
                && let Some(missing) =
                    self.ecj_lambda_missing(mid, &[], &[], &info.desc.ret, &info.desc.throws)
            {
                self.error(messages::MISSING_TYPE_IN_LAMBDA, at_target, &[missing]);
            }
            if javac {
                if explicit.is_none() {
                    self.recover_lambda_body(l, Some(&info.desc.params), &Type::Error);
                }
                return Expr::error(pos);
            }
            return self.recover_lambda(l);
        }
        if ecj_mode && let Some(ex) = &explicit {
            self.ecj_lambda_void_params(l, ex, at);
        }
        if let Some(mid) = sam {
            let asts: Vec<Option<ast::Type>> = l.parameters().iter().map(|p| p.ty()).collect();
            let missing = match &explicit {
                Some(ex) => {
                    self.ecj_lambda_missing(mid, ex, &asts, &info.desc.ret, &info.desc.throws)
                }
                None => self
                    .ecj_mref_missing_info(
                        mid,
                        &info.desc.params,
                        &info.desc.ret,
                        &info.desc.throws,
                        false,
                        false,
                        false,
                        &info.desc.params,
                        None,
                    )
                    .map(|(_, missing, _)| missing),
            };
            if let Some(missing) = missing {
                self.error(messages::MISSING_TYPE_IN_LAMBDA, at_target, &[missing]);
            }
        }
        let param_types = match &explicit {
            Some(ex) if ecj_mode => {
                self.ecj_lambda_param_mismatches(l, ex, &info.desc.params, sam);
                ex.clone()
            }
            Some(ex) => {
                let desc_binary = self.desc_is_binary(&info.target);
                let same = ex.iter().zip(info.desc.params.iter()).all(|(a, b)| {
                    if self.syms().ecj {
                        matches!(a, Type::Error)
                            || (!matches!(b, Type::Error) && self.types().is_same_type(a, b))
                    } else {
                        let a = crate::enter::unresolved_to_error(self.model(), a);
                        let b = if desc_binary {
                            b.clone()
                        } else {
                            crate::enter::unresolved_to_error(self.model(), b)
                        };
                        self.types().is_same_type(&a, &b)
                    }
                });
                if !same {
                    let javac = !self.syms().ecj && !self.speculative;
                    if javac {
                        self.recover_lambda_body(l, None, &info.desc.ret);
                    }
                    let frag = self.parameter_mismatch(&info.desc.params, ex);
                    let frag = self.in_context(l.syntax(), &frag);
                    self.functional_error(at, &frag, "Lambda expression's signature does not match the signature of the functional interface method");
                    if javac {
                        return Expr::error(pos);
                    }
                    return self.recover_lambda(l);
                }
                ex.clone()
            }
            None => {
                let mut params = info.desc.params.to_vec();
                if !self.syms().ecj && self.cx.sources.options.javac < 27 {
                    for (p, ty) in l.parameters().iter().zip(params.iter_mut()) {
                        let at = (self.cx.sources.options.javac >= 25)
                            .then(|| {
                                p.name()
                                    .map(|n| merapi_span::Span::new(self.cx.file, n.text_range()))
                            })
                            .flatten();
                        if self.check_synthetic_type(ty, at) {
                            *ty = Type::Error;
                        }
                    }
                }
                params
            }
        };
        let ret = info.desc.ret.clone();
        let first_local = self.locals.len() as u32;
        let saved_ser_lambda = self.serializable_lambda;
        self.serializable_lambda = self
            .types()
            .is_subtype(&info.target, &Type::class(self.syms().serializable));
        let saved_ecj_arg = std::mem::replace(&mut self.ecj_lambda_argument, argument);
        let body = self.lambda_body(l, &param_types, &ret, false);
        self.ecj_lambda_argument = saved_ecj_arg;
        self.serializable_lambda = saved_ser_lambda;
        if !self.syms().ecj {
            self.check_accessible_type(&info.target, Some(at), true);
        }
        if !self.syms().ecj && info.target != pt && !self.types().is_subtype(&info.target, &pt) {
            if argument {
                self.explicit_mismatch = Some((l.clone(), info.target, pt, 0));
            } else {
                let detail = Self::explicit_mismatch_detail(l.syntax(), info.target, pt);
                let shown = detail.shown_types();
                let text = self.numbered(&shown, || {
                    let frag = render_detail(self, &detail, 2);
                    format!("{frag}{}", self.where_clause(&shown))
                });
                self.error(messages::PROB_FOUND_REQ, at, &[text]);
            }
            return Expr::error(pos);
        }
        if self.syms().ecj
            && self.cx.sources.options.source < 25
            && self.in_prologue
            && ecj_lambda_in_ctor_args(l.syntax())
            && ecj_lambda_declares_type(l)
        {
            self.error(messages::ECJ_THIS_SUPER_IN_CTOR_CALL, at_target, &[]);
        }
        let last_local = self.locals.len() as u32;
        let func = self.functional_info(&info.target, &info.desc);
        Expr::new(
            ExprKind::Lambda(Box::new(Lambda {
                func,
                params: body.params,
                param_annos: body.param_annos,
                body: body.body,
                expression: body.expression,
                can_complete_normally: body.can_complete,
                from_method_ref: false,
                implicit_params: is_implicit(l, self.lambda_var_source()),
                captures_this: self.captures_unused_this(l.syntax()),
                locals: (first_local, last_local),
                extra: Vec::new(),
            })),
            info.target,
            pos,
        )
    }

    pub(crate) fn lambda_var_source(&self) -> u32 {
        match self.syms().ecj {
            true => u32::MAX,
            false => self.cx.sources.options.source,
        }
    }

    fn is_lambda_var(&self, c: &ast::ClassType) -> bool {
        crate::attr::is_var(c) && self.lambda_var_source() >= 10
    }

    pub(crate) fn ecj_lambda_elided(&self, l: &ast::LambdaExpr) -> bool {
        l.parameters().iter().any(|p| {
            p.ty().is_none()
                || matches!(p.ty(), Some(ast::Type::ClassType(c)) if self.is_lambda_var(&c))
        })
    }

    pub(crate) fn ecj_mixed_var_param(
        &self,
        l: &ast::LambdaExpr,
    ) -> Option<(usize, Option<merapi_span::Span>)> {
        if !self.syms().ecj || !l.has_explicit_types() {
            return None;
        }
        let params = l.parameters();
        if params.iter().any(|p| p.ty().is_none()) && params.iter().any(|p| p.ty().is_some()) {
            return Some((params.len(), None));
        }
        let vars: Vec<bool> = params
            .iter()
            .map(|p| {
                p.name()?;
                Some(matches!(p.ty()?, ast::Type::ClassType(c) if self.is_lambda_var(&c)))
            })
            .collect::<Option<_>>()?;
        let i = (1..vars.len()).find(|&i| vars[i] != vars[i - 1])?;
        let name = params[if vars[i] { i } else { i - 1 }].name()?;
        Some((
            i,
            Some(merapi_span::Span::new(self.cx.file, name.text_range())),
        ))
    }

    fn recover_lambda(&mut self, l: &ast::LambdaExpr) -> Expr {
        let pos = start(l.syntax());
        let found = crate::find::mark();
        self.recover_lambda_body(l, None, &Type::Error);
        crate::find::truncate(found);
        Expr::error(pos)
    }

    pub(crate) fn recover_lambda_argument(&mut self, node: &ast::Expr, formal: &Type) -> bool {
        let (ast::Expr::LambdaExpr(l), false) = (strip_parens(node), self.syms().ecj) else {
            return false;
        };
        let descriptor = self.types().mt.and_then(|mt| {
            let formal = mt.remove_wildcards(formal);
            mt.find_descriptor_type(&formal).ok()
        });
        if descriptor
            .as_ref()
            .is_some_and(|d| matches!(d.ret, Type::Void))
        {
            let mut values = Vec::new();
            lambda_returns(&l, &mut values, &mut false);
            for value in values {
                let key = match strip_parens(&value) {
                    ast::Expr::LambdaExpr(_) => messages::UNEXPECTED_LAMBDA,
                    ast::Expr::MethodRef(_) => messages::UNEXPECTED_MREF,
                    _ => continue,
                };
                let at = self.span_at(TextSize::from(self.return_pos(&value)), value.syntax());
                self.error(key, at, &[]);
            }
        }
        let params = descriptor.map(|d| d.params.to_vec());
        self.recover_lambda_body(&l, params.as_deref(), &Type::Error);
        true
    }

    pub(crate) fn ambivalent_lambda(&mut self, l: &ast::LambdaExpr) -> bool {
        let (mut values, mut void) = (Vec::new(), false);
        lambda_returns(l, &mut values, &mut void);
        if values.is_empty() {
            return false;
        }
        let params = vec![Type::Error; l.parameters().len()];
        void || {
            let mut fork = self.fork();
            let body = fork.lambda_body(l, &params, &Type::Error, true);
            body.can_complete
        }
    }

    pub(crate) fn recover_lambda_body(
        &mut self,
        l: &ast::LambdaExpr,
        implicit: Option<&[Type]>,
        ret: &Type,
    ) {
        let explicit = match self.syms().ecj {
            true => None,
            false => self.explicit_lambda_params(l),
        };
        let mut params = explicit.unwrap_or_else(|| implicit.unwrap_or_default().to_vec());
        params.resize(l.parameters().len(), Type::Error);
        let mut fork = self.fork();
        let _ = fork.lambda_body(l, &params, ret, false);
        if !self.syms().ecj && !self.speculative {
            let mut found = std::mem::take(&mut fork.diags);
            found.retain(|d| d.key != messages::VOID_NOT_ALLOWED);
            self.diags.extend(found);
        }
    }

    pub(crate) fn lambda_arg(&self, l: &ast::LambdaExpr) -> ArgType<'c> {
        let mut env = self.fork();
        let explicit = env.explicit_lambda_params(l);
        ArgType::Deferred(Rc::new(LambdaArg {
            env,
            node: l.clone(),
            explicit,
            display: self.deferred_display(&ast::Expr::LambdaExpr(l.clone())),
            completes: OnceCell::new(),
            explicit_body: OnceCell::new(),
            implicit_bodies: RefCell::default(),
        }))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Scalar {
    Null,
    Boolean,
    Numeric,
    Mixed,
}

pub(crate) struct ConditionalArg<'c> {
    pub branches: Vec<ArgType<'c>>,
    pub positions: Vec<u32>,
    pub keys: Vec<u32>,
    pub wrapper: &'static str,
    pub display: String,
    pub bad_branch: Option<BadBranch>,
    pub ecj_error: bool,
    pub ecj: bool,
    pub constants: Vec<Option<i32>>,
    pub settled: Option<ArgType<'c>>,
}

impl<'a, 'c> Attr<'a, 'c> {
    fn settles(&mut self, c: &ast::ConditionalExpr) -> bool {
        if self.syms().ecj || self.exact_references.borrow().is_empty() {
            return false;
        }
        match (c.condition(), c.then_expr(), c.else_expr()) {
            (Some(cond), Some(then), Some(otherwise)) => {
                self.boolean_or_numeric_branches(&cond, &then, &otherwise)
            }
            _ => false,
        }
    }

    fn settled_type(&mut self, c: &ast::ConditionalExpr) -> Option<ArgType<'c>> {
        let mark = self.diags.len();
        let found = crate::find::mark();
        let nested_mark = self.cx.nested.borrow().len();
        let mut fork = self.fork();
        fork.boolean_or_numeric_cache = std::mem::take(&mut self.boolean_or_numeric_cache);
        let ty = fork.value(&ast::Expr::ConditionalExpr(c.clone())).ty;
        self.boolean_or_numeric_cache = fork.boolean_or_numeric_cache;
        self.diags.truncate(mark);
        crate::find::truncate(found);
        self.cx.nested.borrow_mut().truncate(nested_mark);
        (ty != Type::Error).then_some(ArgType::Standalone(ty))
    }

    pub(crate) fn conditional_arg(&mut self, c: &ast::ConditionalExpr) -> Option<ArgType<'c>> {
        let (Some(t), Some(e)) = (c.then_expr(), c.else_expr()) else {
            return None;
        };
        let first_pass = crate::passes::outermost(c.syntax().clone()).text_range();
        let bound = c.condition().filter(declares_bindings);
        if let Some(ce) = &bound {
            self.first_passes.push(first_pass);
            let numeric = self.boolean_or_numeric_branches(ce, &t, &e);
            self.first_passes.pop();
            if numeric {
                return None;
            }
        }
        let bound = bound.is_some();
        let settling = self.settling;
        let nested = settling == Some(first_pass);
        let chained = [&t, &e].iter().any(|b| match strip_parens(b) {
            ast::Expr::ConditionalExpr(c) => c.condition().is_some_and(|c| declares_bindings(&c)),
            _ => false,
        });
        if !nested && chained && self.settles(c) {
            self.settling = Some(first_pass);
        }
        let mark = self.diags.len();
        let found_mark = crate::find::mark();
        let nested_mark = self.cx.nested.borrow().len();
        let (a, b, ecj_error, constants) = match c.condition() {
            Some(ce) if bound => {
                let mut fork = self.fork();
                let _ = fork.value(&ce);
                self.cx.nested.borrow_mut().truncate(nested_mark);
                let cb = fork.take_bindings();
                let (te, a, pa) = fork.in_bindings(&cb.when_true, |s| s.arg_of(&t));
                let (ee, b, pb) = fork.in_bindings(&cb.when_false, |s| s.arg_of(&e));
                let ecj_error = fork.ecj_arg_error(&t, &te, &a, pa.is_some())
                    || fork.ecj_arg_error(&e, &ee, &b, pb.is_some());
                let (a, b) = (self.branch_arg(&t, &te, a), self.branch_arg(&e, &ee, b));
                (a, b, ecj_error, [&te, &ee].map(int_constant))
            }
            _ => {
                let (te, a, pa) = self.arg_of(&t);
                let (ee, b, pb) = self.arg_of(&e);
                let ecj_error = self.ecj_arg_error(&t, &te, &a, pa.is_some())
                    || self.ecj_arg_error(&e, &ee, &b, pb.is_some());
                let (a, b) = (self.branch_arg(&t, &te, a), self.branch_arg(&e, &ee, b));
                (a, b, ecj_error, [&te, &ee].map(int_constant))
            }
        };
        self.settling = settling;
        self.diags.truncate(mark);
        crate::find::truncate(found_mark);
        self.first_passes.push(first_pass);
        let numeric = !bound && self.classify_with(&t, &a) && self.classify_with(&e, &b);
        self.first_passes.pop();
        if numeric {
            self.cx.nested.borrow_mut().truncate(nested_mark);
            return None;
        }
        let positions = vec![
            u32::from(self.pref_of(self.javac_unwrapped(&t).syntax())),
            u32::from(self.pref_of(self.javac_unwrapped(&e).syntax())),
        ];
        let branches = vec![a, b];
        let bad_branch = self.conditional_bad_branch(c, &branches, &positions);
        let settled = match nested || !self.settles(c) {
            true => None,
            false => self.settled_type(c),
        };
        Some(ArgType::Deferred(Rc::new(ConditionalArg {
            settled,
            branches,
            positions,
            keys: vec![placeholder_key(&t), placeholder_key(&e)],
            wrapper: "bad type in conditional expression",
            display: self.deferred_display(&ast::Expr::ConditionalExpr(c.clone())),
            bad_branch,
            ecj_error,
            ecj: self.syms().ecj,
            constants: constants.to_vec(),
        })))
    }

    fn conditional_bad_branch(
        &self,
        c: &ast::ConditionalExpr,
        branches: &[ArgType<'_>],
        positions: &[u32],
    ) -> Option<BadBranch> {
        let own = |i: usize| -> Option<Type> {
            match branches.get(i) {
                Some(ArgType::Standalone(t)) if !matches!(t, Type::Error) => Some(t.clone()),
                Some(ArgType::Standalone(_)) => self
                    .bad_arg_types
                    .get(&TextSize::from(positions.get(i).copied().unwrap_or(0)))
                    .cloned(),
                Some(ArgType::Call(p)) => self
                    .types()
                    .mt
                    .map(|mt| p.return_type(mt))
                    .filter(|t| !matches!(t, Type::Error)),
                _ => None,
            }
        };
        let scalar = |i: usize| -> Option<ClassId> {
            let t = own(i)?;
            if matches!(branches.get(i), Some(ArgType::Call(_))) {
                return None;
            }
            match &t {
                Type::Class(cc) if self.bad_or_missing_class(cc.class) => Some(cc.class),
                _ => None,
            }
        };
        let nested = |i: usize| -> Option<ClassId> {
            let t = own(i)?;
            if self.bad_direct_unreadable(&t) {
                return None;
            }
            self.bad_class_anywhere_of(&t)
                .or_else(|| self.bad_unreadable_class(&t))
        };
        let first_ty = own(0);
        let first_boolnum = first_ty.as_ref().is_some_and(|t| {
            matches!(t, Type::Null | Type::Primitive(_)) || self.unboxed(t).is_some()
        });
        let question = u32::from(crate::attr::pref(c.syntax()));
        let pack = |class, pos, is_question, branch| BadBranch {
            class,
            pos,
            question: is_question,
            branch,
            first_ty: first_ty.clone(),
            first_boolnum,
        };
        if let Some(class) = scalar(0) {
            return Some(pack(class, positions[0], false, 0));
        }
        if let Some(class) = nested(0) {
            return Some(pack(class, question, true, 0));
        }
        if first_boolnum && let Some(class) = nested(1) {
            return Some(pack(class, question, true, 1));
        }
        scalar(1).map(|class| pack(class, positions[1], false, 1))
    }

    fn classify_with(&mut self, e: &ast::Expr, arg: &ArgType<'_>) -> bool {
        match strip_parens(e) {
            ast::Expr::Literal(_)
            | ast::Expr::LambdaExpr(_)
            | ast::Expr::MethodRef(_)
            | ast::Expr::ConditionalExpr(_)
            | ast::Expr::SwitchExpr(_)
            | ast::Expr::NewExpr(_) => self.boolean_or_numeric(e),
            ast::Expr::MethodCall(c)
                if c.type_arguments().is_some() && !self.cx.sources.options.ecj.active =>
            {
                self.boolean_or_numeric(e)
            }
            other => {
                let bound = self.bound_names(other.syntax());
                let key = (other.syntax().text_range(), other.syntax().kind(), bound);
                if let Some(&known) = self.boolean_or_numeric_cache.get(&key) {
                    return known.is_some();
                }
                let known = self.scalar_arg(arg);
                self.boolean_or_numeric_cache.insert(key, known);
                known.is_some()
            }
        }
    }

    pub(crate) fn boolean_or_numeric_branches(
        &mut self,
        cond: &ast::Expr,
        then: &ast::Expr,
        otherwise: &ast::Expr,
    ) -> bool {
        self.scalar_branches(cond, then, otherwise).is_some()
    }

    fn scalar_branches(
        &mut self,
        cond: &ast::Expr,
        then: &ast::Expr,
        otherwise: &ast::Expr,
    ) -> Option<Scalar> {
        let ecj = self.syms().ecj;
        let bound = declares_bindings(cond);
        if bound && !ecj && self.unseen_reference(&[then, otherwise]) {
            self.scalars_in_scope(cond, then, otherwise);
        }
        let (first, second) = match bound && ecj {
            true => self.scalars_in_scope(cond, then, otherwise),
            false => {
                let first = self.scalar(then);
                (first, first.and_then(|_| self.scalar(otherwise)))
            }
        };
        match (first?, second?) {
            (Scalar::Null, other) | (other, Scalar::Null) => Some(other),
            (first, second) if first == second => Some(first),
            _ => Some(Scalar::Mixed),
        }
    }

    fn unseen_reference(&self, branches: &[&ast::Expr]) -> bool {
        let seen = self.exact_references.borrow();
        branches.iter().any(|b| {
            let mut nodes = b.syntax().descendants();
            nodes.any(|n| n.kind() == METHOD_REF && !seen.contains_key(&n.text_range()))
        })
    }

    fn scalars_in_scope(
        &mut self,
        cond: &ast::Expr,
        then: &ast::Expr,
        otherwise: &ast::Expr,
    ) -> (Option<Scalar>, Option<Scalar>) {
        let nested_mark = self.cx.nested.borrow().len();
        let found = crate::find::mark();
        let mut fork = self.fork();
        fork.boolean_or_numeric_cache = std::mem::take(&mut self.boolean_or_numeric_cache);
        let _ = fork.boolean_expr(cond);
        let bindings = fork.take_bindings();
        let first = fork.in_bindings(&bindings.when_true, |a| a.scalar(then));
        let second = match first {
            None if self.syms().ecj => None,
            _ => fork.in_bindings(&bindings.when_false, |a| a.scalar(otherwise)),
        };
        self.boolean_or_numeric_cache = fork.boolean_or_numeric_cache;
        crate::find::truncate(found);
        self.cx.nested.borrow_mut().truncate(nested_mark);
        (first, second)
    }

    fn bound_names(&mut self, node: &merapi_syntax::SyntaxNode) -> u64 {
        use std::hash::{Hash, Hasher};
        let exact = self.exact_references.borrow().values().any(|exact| *exact);
        if self.bound.is_empty() && !exact {
            return 0;
        }
        let mut hasher = rustc_hash::FxHasher::default();
        for token in node
            .descendants_with_tokens()
            .filter_map(|t| t.into_token())
        {
            let bound = self.bound.iter().rev();
            if let Some((_, pos)) = bound
                .filter(|_| !token.kind().is_trivia())
                .find(|(name, _)| name.as_str() == token.text())
            {
                pos.hash(&mut hasher);
            }
        }
        if exact {
            for reference in node.descendants().filter(|n| n.kind() == METHOD_REF) {
                self.known_reference(&reference).hash(&mut hasher);
            }
        }
        hasher.finish()
    }

    pub(crate) fn boolean_or_numeric(&mut self, e: &ast::Expr) -> bool {
        self.scalar(e).is_some()
    }

    fn scalar(&mut self, e: &ast::Expr) -> Option<Scalar> {
        let e = strip_parens(e);
        let bound = self.bound_names(e.syntax());
        let key = (e.syntax().text_range(), e.syntax().kind(), bound);
        if let Some(&known) = self.boolean_or_numeric_cache.get(&key) {
            return known;
        }
        let known = match &e {
            ast::Expr::Literal(l) => match l.value() {
                ast::LiteralValue::String(_) | ast::LiteralValue::Invalid => None,
                ast::LiteralValue::Boolean(_) => Some(Scalar::Boolean),
                ast::LiteralValue::Null => Some(Scalar::Null),
                _ => Some(Scalar::Numeric),
            },
            ast::Expr::LambdaExpr(_) | ast::Expr::MethodRef(_) => None,
            ast::Expr::SwitchExpr(_) if self.cx.sources.options.ecj.active => None,
            ast::Expr::ConditionalExpr(c) => match (c.condition(), c.then_expr(), c.else_expr()) {
                (Some(c), Some(t), Some(f)) => {
                    let ecj = self.syms().ecj;
                    self.scalar_branches(&c, &t, &f)
                        .filter(|scalar| !ecj || *scalar != Scalar::Mixed)
                }
                _ => None,
            },
            ast::Expr::NewExpr(n) => {
                let mark = self.diags.len();
                let class = n
                    .ty()
                    .and_then(|t| self.scope.resolve_class_type(&t, &mut Vec::new()));
                self.diags.truncate(mark);
                class.and_then(|c| self.scalar_type(&Type::class(c)))
            }
            other => {
                let mark = self.diags.len();
                let found = crate::find::mark();
                let nested_mark = self.cx.nested.borrow().len();
                let saved = self.take_bindings();
                let saved_poly_args = self.poly_args.clone();
                let saved_insts = std::mem::take(&mut self.nested_insts);
                let saved_log = self.resolved.take();
                let classifying = std::mem::replace(&mut self.classifying, true);
                self.classified.push(other.syntax().text_range());
                let mut variable = false;
                let a = if matches!(other, ast::Expr::SwitchExpr(_)) {
                    let v = self.value(other);
                    ArgType::Standalone(v.ty)
                } else {
                    let range = other.syntax().text_range();
                    let outer = self.erroneous_call.replace(range);
                    let (v, a, _) = self.arg_of(other);
                    self.erroneous_call = outer;
                    variable = !self.cx.sources.options.ecj.active
                        && matches!(other, ast::Expr::MethodCall(c) if c.type_arguments().is_some())
                        && self.returns_method_variable(&v);
                    a
                };
                self.classifying = classifying;
                self.classified.pop();
                self.poly_args = saved_poly_args;
                self.nested_insts = saved_insts;
                self.resolved = saved_log;
                self.bindings = saved;
                self.diags.truncate(mark);
                crate::find::truncate(found);
                self.cx.nested.borrow_mut().truncate(nested_mark);
                self.scalar_arg(&a).filter(|_| !variable)
            }
        };
        self.boolean_or_numeric_cache.insert(key, known);
        known
    }
}

impl Attr<'_, '_> {
    pub(crate) fn returns_method_variable(&self, call: &Expr) -> bool {
        self.called_method_is(
            call,
            |info| matches!(&info.ret, Type::TypeVar(v) if info.type_params.contains(v)),
        )
    }

    pub(crate) fn ecj_generic_call(&self, e: &ast::Expr, value: &Expr) -> bool {
        if !self.cx.sources.options.ecj.active || !crate::infer::is_poly_call(e) {
            return false;
        }
        let ast::Expr::MethodCall(c) = e else {
            return true;
        };
        let call = match &value.kind {
            ExprKind::CheckCast(call) => call,
            _ => value,
        };
        c.type_arguments().is_none()
            && self.called_method_is(call, |info| {
                crate::generics::mentions(&info.ret, &info.type_params)
            })
    }

    fn called_method_is(
        &self,
        call: &Expr,
        test: impl Fn(&merapi_model::MethodInfo) -> bool,
    ) -> bool {
        let ExprKind::Invoke { method, .. } = &call.kind else {
            return false;
        };
        let model = self.types().model;
        model
            .self_and_supertypes(method.owner)
            .unwrap_or_default()
            .into_iter()
            .flat_map(|c| {
                model
                    .methods_named(c, method.name.as_str())
                    .unwrap_or_default()
            })
            .filter_map(|id| model.method(id))
            .find(|info| info.descriptor == method.descriptor)
            .is_some_and(test)
    }

    fn scalar_arg(&self, a: &ArgType<'_>) -> Option<Scalar> {
        let ty = match a {
            ArgType::Standalone(t) => t.clone(),
            ArgType::Call(p) => p.return_type(self.types().mt?),
            ArgType::Deferred(_) => return None,
        };
        self.scalar_type(&ty)
    }

    fn scalar_type(&self, ty: &Type) -> Option<Scalar> {
        let primitive = match ty {
            Type::TypeVar(_) | Type::Error => return None,
            Type::Primitive(p) => *p,
            ty => self.unboxed(ty)?,
        };
        Some(match primitive {
            merapi_model::PrimitiveType::Boolean => Scalar::Boolean,
            _ => Scalar::Numeric,
        })
    }
}

impl ConditionalArg<'_> {
    fn ecj_narrowed(&self, cx: &ArgCheck<'_, '_>, i: usize, formal: &Type) -> bool {
        cx.types.ecj
            && !cx.strict
            && matches!(formal, Type::Class(_))
            && constant_assignable(cx, self.constants.get(i).copied().flatten(), formal)
    }

    fn at_branch(&self, i: usize, d: MethodCheckDetail, structural: bool) -> MethodCheckDetail {
        let standalone = matches!(self.branches.get(i), Some(ArgType::Standalone(_)));
        match (d.position(), self.positions.get(i)) {
            (None, Some(&pos)) if standalone => {
                MethodCheckDetail::functional_with(pos, self.wrapper, d)
            }
            (own, Some(&pos)) if !self.ecj && !structural => {
                MethodCheckDetail::functional_with(own.unwrap_or(pos), self.wrapper, d)
            }
            _ => d,
        }
    }
}

fn first_branch_verdict(arg: &ArgType<'_>, cx: &ArgCheck<'_, '_>, formal: &Type) -> Option<bool> {
    let ty = match arg {
        ArgType::Standalone(t) => t.clone(),
        ArgType::Call(p) => p.return_type(cx.types),
        ArgType::Deferred(d) => return d.first_branch_compatible(cx, formal),
    };
    if matches!(ty, Type::Null | Type::Error) {
        return None;
    }
    let types = cx.types;
    let (ae, fe) = (types.erasure(&ty), types.erasure(formal));
    let mut warn = merapi_types::Warner::new();
    Some(types.is_subtype_unchecked(&ae, &fe, &mut warn))
}

enum WildWalk {
    Continue,
    Stop(WildCall),
    NoPrime,
    Cancel,
}

fn wild_walk_branch(
    arg: &ArgType<'_>,
    cx: &ArgCheck<'_, '_>,
    formal: &Type,
    spans: &mut Vec<u32>,
    first: &mut Option<bool>,
) -> WildWalk {
    let ty = match arg {
        ArgType::Standalone(t) => {
            if matches!(t, Type::Null | Type::Error) {
                return WildWalk::Continue;
            }
            t.clone()
        }
        ArgType::Call(p) => {
            let ty = p.return_type(cx.types);
            if matches!(ty, Type::Null | Type::Error) {
                return WildWalk::Continue;
            }
            ty
        }
        ArgType::Deferred(d) => {
            if d.is_method_ref() {
                return match d.wildcard_prime(cx, formal) {
                    Some(wp) => {
                        spans.extend(wp.spans);
                        *first = Some(true);
                        WildWalk::Continue
                    }
                    None if first.is_none() => WildWalk::NoPrime,
                    None => WildWalk::Cancel,
                };
            }
            if let Some(wp) = d.wildcard_prime(cx, formal) {
                let call = wp.call;
                spans.extend(wp.spans);
                *first = Some(true);
                return if call == WildCall::Suppress {
                    WildWalk::Continue
                } else {
                    WildWalk::Stop(call)
                };
            }
            return if first.is_none() {
                WildWalk::NoPrime
            } else {
                WildWalk::Stop(WildCall::Apply)
            };
        }
    };
    let types = cx.types;
    let (ae, fe) = (types.erasure(&ty), types.erasure(formal));
    let mut warn = merapi_types::Warner::new();
    let compat = types.is_subtype_unchecked(&ae, &fe, &mut warn);
    if first.is_none() {
        *first = Some(compat);
    }
    WildWalk::Stop(if compat {
        WildCall::Cant
    } else {
        WildCall::Apply
    })
}

impl<'c> DeferredArg<'c> for ConditionalArg<'c> {
    fn settled(&self) -> Option<ArgType<'c>> {
        self.settled.clone()
    }

    fn is_conditional(&self) -> bool {
        true
    }

    fn ecj_raw_branch(&self, types: &merapi_types::Types<'_>, formal: &Type) -> bool {
        self.branches.iter().any(|b| b.is_raw_for(types, formal))
    }

    fn ecj_raw_call(&self, types: &merapi_types::Types<'_>, formal: &Type) -> bool {
        self.branches.iter().any(|b| match b {
            ArgType::Standalone(_) => false,
            ArgType::Call(p) => p.infers_raw_type(types, formal),
            ArgType::Deferred(d) => d.ecj_raw_call(types, formal),
        })
    }

    fn ecj_argument_error(&self) -> bool {
        self.ecj_error
    }

    fn ecj_resolved_type(&self, types: &merapi_types::Types<'_>) -> Option<Type> {
        let mut out: Option<Type> = None;
        for b in &self.branches {
            let t = match b {
                ArgType::Standalone(t) => t.clone(),
                ArgType::Call(p) => p.return_type(types),
                ArgType::Deferred(d) => d.ecj_resolved_type(types)?,
            };
            if let Some(prev) = &out
                && *prev != t
            {
                return None;
            }
            out = Some(t);
        }
        out
    }

    fn bad_branch(&self) -> Option<BadBranch> {
        self.bad_branch.clone()
    }

    fn first_branch_compatible(&self, cx: &ArgCheck<'_, '_>, formal: &Type) -> Option<bool> {
        for b in &self.branches {
            if let Some(verdict) = first_branch_verdict(b, cx, formal) {
                return Some(verdict);
            }
        }
        None
    }

    fn wildcard_prime(&self, cx: &ArgCheck<'_, '_>, formal: &Type) -> Option<WildPrime> {
        let mut spans: Vec<u32> = Vec::new();
        let mut first: Option<bool> = None;
        for b in &self.branches {
            match wild_walk_branch(b, cx, formal, &mut spans, &mut first) {
                WildWalk::Continue => {}
                WildWalk::Stop(call) => {
                    return (first == Some(true)).then_some(WildPrime { spans, call });
                }
                WildWalk::NoPrime | WildWalk::Cancel => return None,
            }
        }
        (first == Some(true)).then_some(WildPrime {
            spans,
            call: WildCall::Suppress,
        })
    }

    fn stuck(&self, cx: &ArgCheck<'_, '_>, formal: &Type) -> Stuck {
        let mut out = Stuck::default();
        for b in &self.branches {
            if let ArgType::Deferred(d) = b {
                let s = d.stuck(cx, formal);
                for v in s.vars {
                    if !out.vars.contains(&v) {
                        out.vars.push(v);
                    }
                }
                for v in s.deps {
                    if !out.deps.contains(&v) {
                        out.deps.push(v);
                    }
                }
                out.overload |= s.overload;
            }
        }
        out
    }

    fn check_structural(
        &self,
        cx: &mut ArgCheck<'_, '_>,
        formal: &Type,
    ) -> Result<(), MethodCheckDetail> {
        for (i, b) in self.branches.iter().enumerate() {
            if let ArgType::Deferred(d) = b {
                if d.stuck(cx, formal).overload {
                    d.check_structural(cx, formal)
                } else {
                    d.check(cx, formal, &mut PendingNodes::default())
                }
                .map_err(|e| self.at_branch(i, e, true))?;
            }
        }
        Ok(())
    }

    fn check(
        &self,
        cx: &mut ArgCheck<'_, '_>,
        formal: &Type,
        pending: &mut PendingNodes<'c>,
    ) -> Result<(), MethodCheckDetail> {
        if let Some(settled) = &self.settled
            && matches!(cx.mode, DeferredMode::Check | DeferredMode::CheckEager)
        {
            return cx.check_nested(settled, formal, pending);
        }
        if cx.collects_branches(&self.branches, formal) {
            cx.mode = DeferredMode::Partial;
            let checked = self.check(cx, formal, pending);
            cx.mode = DeferredMode::Check;
            checked?;
            return cx.complete_pending(std::mem::take(pending));
        }
        if cx.mode != DeferredMode::Recovery {
            for (i, b) in self.branches.iter().enumerate() {
                if self.ecj_narrowed(cx, i, formal) {
                    continue;
                }
                cx.check_nested(b, formal, pending)
                    .map_err(|d| self.at_branch(i, d, false))?;
            }
            return Ok(());
        }
        let mut first = Ok(());
        for (i, b) in self.branches.iter().enumerate() {
            let checked = cx
                .check_nested(b, formal, pending)
                .map_err(|d| self.at_branch(i, d, false));
            if first.is_ok() {
                first = checked;
            }
        }
        first
    }

    fn check_thrown(
        &self,
        cx: &mut ArgCheck<'_, '_>,
        formal: &Type,
        pending: &mut PendingNodes<'c>,
    ) -> Result<Vec<Type>, MethodCheckDetail> {
        if let Some(settled) = &self.settled
            && matches!(cx.mode, DeferredMode::Check | DeferredMode::CheckEager)
        {
            return cx.check_nested_thrown(settled, formal, pending);
        }
        if cx.collects_branches(&self.branches, formal) {
            cx.mode = DeferredMode::Partial;
            let thrown = self.check_thrown(cx, formal, pending);
            cx.mode = DeferredMode::Check;
            let thrown = thrown?;
            cx.complete_pending(std::mem::take(pending))?;
            return Ok(thrown);
        }
        let mut thrown = Vec::new();
        for (i, b) in self.branches.iter().enumerate() {
            thrown.extend(
                cx.check_nested_thrown(b, formal, pending)
                    .map_err(|e| self.at_branch(i, e, false))?,
            );
        }
        Ok(thrown)
    }

    fn check_thrown_at(
        &self,
        cx: &mut ArgCheck<'_, '_>,
        formal: &Type,
        pending: &mut PendingNodes<'c>,
    ) -> Result<Vec<(u32, Vec<Type>)>, MethodCheckDetail> {
        if let Some(settled) = &self.settled
            && matches!(cx.mode, DeferredMode::Check | DeferredMode::CheckEager)
        {
            let at = self.keys.first().copied().unwrap_or(u32::MAX);
            return cx.check_nested_thrown_at(settled, formal, at, pending);
        }
        if cx.collects_branches(&self.branches, formal) {
            cx.mode = DeferredMode::Partial;
            let thrown = self.check_thrown_at(cx, formal, pending);
            cx.mode = DeferredMode::Check;
            let thrown = thrown?;
            cx.complete_pending(std::mem::take(pending))?;
            return Ok(thrown);
        }
        let mut thrown = Vec::new();
        for (i, b) in self.branches.iter().enumerate() {
            let at = self.keys.get(i).copied().unwrap_or(u32::MAX);
            let nested = cx
                .check_nested_thrown_at(b, formal, at, pending)
                .map_err(|e| self.at_branch(i, e, false))?;
            let merged: Vec<Type> = nested.iter().flat_map(|(_, ts)| ts.clone()).collect();
            thrown.extend(
                nested
                    .into_iter()
                    .filter(|(key, _)| *key != at && *key != u32::MAX),
            );
            thrown.push((at, merged));
        }
        Ok(thrown)
    }

    fn more_specific(
        &self,
        cx: &merapi_types::SpecificCx<'_, '_>,
        s: &Type,
        t: &Type,
    ) -> Option<bool> {
        let mut result = true;
        for b in &self.branches {
            let branch = match b {
                ArgType::Deferred(d) => d.more_specific(cx, s, t)?,
                _ => false,
            };
            result &= branch;
        }
        Some(result)
    }

    fn display(&self) -> String {
        self.display.clone()
    }
}

pub(crate) struct LambdaArg<'a, 'c> {
    env: Attr<'a, 'c>,
    node: ast::LambdaExpr,
    explicit: Option<Vec<Type>>,
    display: String,
    completes: OnceCell<bool>,
    explicit_body: OnceCell<LambdaBody<'c>>,
    implicit_bodies: RefCell<Vec<ImplicitBody<'c>>>,
}

struct ImplicitBody<'c> {
    params: Vec<Type>,
    void: bool,
    body: Rc<LambdaBody<'c>>,
}

pub(crate) fn lambda_returns(
    body: &ast::LambdaExpr,
    out: &mut Vec<ast::Expr>,
    has_void_return: &mut bool,
) {
    fn scan(node: &merapi_syntax::SyntaxNode, out: &mut Vec<ast::Expr>, void: &mut bool) {
        for child in node.children() {
            match child.kind() {
                LAMBDA_EXPR | CLASS_BODY => {}
                RETURN_STMT => {
                    if let Some(r) = ast::ReturnStmt::cast(child.clone()) {
                        match r.expr() {
                            Some(e) => out.push(e),
                            None => *void = true,
                        }
                    }
                }
                _ => scan(&child, out, void),
            }
        }
    }
    if let Some(b) = body.body_block() {
        scan(b.syntax(), out, has_void_return);
    }
}

fn ecj_lambda_in_ctor_args(node: &merapi_syntax::SyntaxNode) -> bool {
    use merapi_syntax::SyntaxKind::*;
    for anc in node.ancestors().skip(1) {
        match anc.kind() {
            ARG_LIST
                if anc
                    .parent()
                    .and_then(ast::MethodCall::cast)
                    .is_some_and(|mc| mc.is_constructor_invocation()) =>
            {
                return true;
            }
            CLASS_BODY | ENUM_BODY | METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL => {
                return false;
            }
            _ => {}
        }
    }
    false
}

fn ecj_collect_local_types(
    body: &merapi_syntax::SyntaxNode,
    out: &mut Vec<(String, merapi_syntax::SyntaxNode)>,
) {
    use merapi_syntax::SyntaxKind::*;
    for n in body.descendants() {
        if !matches!(
            n.kind(),
            CLASS_DECL | INTERFACE_DECL | ENUM_DECL | RECORD_DECL
        ) {
            continue;
        }
        if let Some(d) = ast::TypeDecl::cast(n.clone())
            && let Some(tok) = crate::enter::decl_name(&d)
        {
            out.push((ast::token_name(&tok).to_string(), n));
        }
    }
}

fn ecj_lambda_declares_type(l: &ast::LambdaExpr) -> bool {
    use merapi_syntax::SyntaxKind::*;
    let Some(body) = l
        .body_block()
        .map(|b| b.syntax().clone())
        .or_else(|| l.body_expr().map(|e| e.syntax().clone()))
    else {
        return false;
    };
    let mut decls = Vec::new();
    ecj_collect_local_types(&body, &mut decls);
    for anc in l.syntax().ancestors().skip(1) {
        match anc.kind() {
            LAMBDA_EXPR => {
                if let Some(outer) = ast::LambdaExpr::cast(anc.clone())
                    && let Some(outer_body) = outer
                        .body_block()
                        .map(|b| b.syntax().clone())
                        .or_else(|| outer.body_expr().map(|e| e.syntax().clone()))
                {
                    ecj_collect_local_types(&outer_body, &mut decls);
                }
            }
            CLASS_BODY | ENUM_BODY | METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL => {
                break;
            }
            _ => {}
        }
    }
    if decls.is_empty() {
        return false;
    }
    body.descendants()
        .filter_map(ast::ClassType::cast)
        .any(|t| {
            t.qualifier().is_none()
                && t.name().is_some_and(|tok| {
                    let name = ast::token_name(&tok);
                    t.syntax().ancestors().all(|n| {
                        !decls.iter().any(|(decl_name, decl)| {
                            decl_name == name.as_ref()
                                && decl.text_range().contains_range(t.syntax().text_range())
                                && n.text_range() == decl.text_range()
                        })
                    }) && decls
                        .iter()
                        .any(|(decl_name, _)| decl_name == name.as_ref())
                })
        })
}

fn ecj_shape_dnc_unresolved(l: &ast::LambdaExpr) -> bool {
    let Some(b) = l.body_block() else {
        return false;
    };
    let Some(last) = b.statements().last() else {
        return false;
    };
    ecj_shape_dnc_stmt_unresolved(&last)
}

fn ecj_shape_dnc_stmt_unresolved(s: &ast::Stmt) -> bool {
    match s {
        ast::Stmt::Block(b) => b
            .statements()
            .last()
            .is_some_and(|s| ecj_shape_dnc_stmt_unresolved(&s)),
        ast::Stmt::IfStmt(i) => {
            i.then_branch()
                .is_some_and(|s| ecj_shape_dnc_stmt_unresolved(&s))
                && i.else_branch()
                    .is_some_and(|s| ecj_shape_dnc_stmt_unresolved(&s))
        }
        ast::Stmt::WhileStmt(w) => w
            .body()
            .is_none_or(|b| !ecj_shape_breaks_out(b.syntax(), None)),
        ast::Stmt::DoStmt(d) => d
            .body()
            .is_none_or(|b| !ecj_shape_breaks_out(b.syntax(), None)),
        ast::Stmt::ForStmt(f) => f
            .body()
            .is_none_or(|b| !ecj_shape_breaks_out(b.syntax(), None)),
        ast::Stmt::ForeachStmt(_) => false,
        ast::Stmt::TryStmt(t) => {
            let try_dnc = t.body().is_some_and(|b| ecj_shape_dnc_block_unresolved(&b));
            let catches_dnc = t
                .catches()
                .all(|c| c.body().is_some_and(|b| ecj_shape_dnc_block_unresolved(&b)));
            if try_dnc && catches_dnc {
                true
            } else if let Some(f) = t.finally() {
                f.body().is_some_and(|b| ecj_shape_dnc_block_unresolved(&b))
            } else {
                false
            }
        }
        ast::Stmt::SynchronizedStmt(s) => {
            s.body().is_some_and(|b| ecj_shape_dnc_block_unresolved(&b))
        }
        ast::Stmt::LabeledStmt(l) => {
            let label = l.label().map(|t| ast::token_name(&t).into_owned());
            l.body().is_some_and(|b| {
                !ecj_shape_breaks_out(b.syntax(), label.as_deref())
                    && ecj_shape_dnc_stmt_unresolved(&b)
            })
        }
        ast::Stmt::SwitchStmt(sw) => ecj_shape_switch_dnc(sw, false, false),
        ast::Stmt::ReturnStmt(_)
        | ast::Stmt::ThrowStmt(_)
        | ast::Stmt::BreakStmt(_)
        | ast::Stmt::ContinueStmt(_)
        | ast::Stmt::YieldStmt(_) => true,
        _ => false,
    }
}

fn ecj_shape_dnc_block_unresolved(b: &ast::Block) -> bool {
    b.statements()
        .last()
        .is_some_and(|s| ecj_shape_dnc_stmt_unresolved(&s))
}

fn ecj_shape_switch_dnc(sw: &ast::SwitchStmt, exhaustive: bool, default_case: bool) -> bool {
    let Some(block) = sw.block() else {
        return false;
    };
    let mut statements = Vec::new();
    for case in block.cases() {
        match case {
            ast::SwitchCase::SwitchGroup(g) => statements.extend(g.statements()),
            ast::SwitchCase::SwitchRule(r) => {
                if let Some(body) = r.body() {
                    statements.push(body);
                }
            }
        }
    }
    if statements.is_empty() || (!exhaustive && !default_case) {
        return false;
    }
    if statements
        .iter()
        .any(|s| ecj_shape_breaks_out(s.syntax(), None))
    {
        return false;
    }
    statements.last().is_some_and(ecj_shape_dnc_stmt_unresolved)
}

fn ecj_shape_breaks_out(node: &merapi_syntax::SyntaxNode, label: Option<&str>) -> bool {
    use merapi_syntax::SyntaxKind::*;
    match node.kind() {
        LAMBDA_EXPR | CLASS_BODY => false,
        WHILE_STMT | DO_STMT | FOR_STMT | FOREACH_STMT | SWITCH_STMT if label.is_none() => false,
        BREAK_STMT => {
            let found = ast::BreakStmt::cast(node.clone()).and_then(|b| b.label());
            match (label, found) {
                (None, None) => true,
                (Some(want), Some(got)) => ast::token_name(&got) == want,
                _ => false,
            }
        }
        _ => node.children().any(|c| ecj_shape_breaks_out(&c, label)),
    }
}

impl<'a, 'c> LambdaArg<'a, 'c> {
    fn pos(&self) -> u32 {
        u32::from(start(self.node.syntax()))
    }

    fn implicit(&self) -> bool {
        self.explicit.is_none()
    }

    fn explicit_body(&self, explicit: &[Type]) -> &LambdaBody<'c> {
        self.explicit_body.get_or_init(|| {
            let mut a = self.env.fork();
            a.resolved = Some(Vec::new());
            let mut body = a.lambda_body(&self.node, explicit, &Type::Error, true);
            body.resolved = a.resolved.take().unwrap_or_default();
            body
        })
    }

    fn implicit_body(
        &self,
        cx: &ArgCheck<'_, '_>,
        params: &[Type],
        ret: &Type,
    ) -> Rc<LambdaBody<'c>> {
        let void = matches!(ret, Type::Void);
        let cached = self.env.syms().ecj && !cx.is_free_any(params);
        if cached
            && let Some(known) =
                self.implicit_bodies.borrow().iter().find(|b| {
                    b.void == void && b.params.iter().zip(params).all(|(a, b)| a.exact_eq(b))
                })
        {
            return known.body.clone();
        }
        let mut a = self.env.fork();
        a.resolved = Some(Vec::new());
        let mut body = if cx.mode == DeferredMode::Speculative {
            a.lambda_body(&self.node, params, ret, true)
        } else {
            crate::attr::without_foreach_marks(|| a.lambda_body(&self.node, params, ret, true))
        };
        body.resolved = a.resolved.take().unwrap_or_default();
        let body = Rc::new(body);
        if cached {
            self.implicit_bodies.borrow_mut().push(ImplicitBody {
                params: params.to_vec(),
                void,
                body: body.clone(),
            });
        }
        body
    }

    fn ecj_known_parameters(
        &self,
        cx: &ArgCheck<'_, '_>,
        formal: &Type,
    ) -> Option<(Vec<Type>, Type)> {
        if !self.env.syms().ecj || cx.is_inference_var(formal) {
            return None;
        }
        let desc = cx.types.find_descriptor_type(formal).ok()?;
        let known = desc.params.len() == self.node.parameters().len()
            && !cx.is_free_any(&desc.params)
            && cx.is_free_any(std::slice::from_ref(&desc.ret));
        known.then(|| (desc.params.to_vec(), desc.ret.clone()))
    }

    fn can_complete_normally(&self) -> bool {
        *self.completes.get_or_init(|| {
            let mut a = self.env.fork();
            let n = self.node.parameters().len();
            let b = a.lambda_body(&self.node, &vec![Type::Error; n], &Type::Error, true);
            b.can_complete
        })
    }

    fn wrap_return(&self, pos: u32, mut d: MethodCheckDetail) -> MethodCheckDetail {
        if let MethodCheckDetail::Functional {
            message,
            nested: Some(_),
            ..
        } = &mut d
            && message.is_empty()
            && !self.env.syms().ecj
        {
            *message = "bad type in switch expression".to_string();
        }
        let pos = d.position().filter(|_| !self.env.syms().ecj).unwrap_or(pos);
        MethodCheckDetail::functional_with(pos, "bad return type in lambda expression", d)
    }

    fn check_returns(
        &self,
        cx: &mut ArgCheck<'_, '_>,
        body: &LambdaBody<'c>,
        ret: &Type,
        pos: u32,
        pending: &mut PendingNodes<'c>,
    ) -> Result<Vec<(u32, Vec<Type>)>, MethodCheckDetail> {
        let mut call_thrown = Vec::new();
        let void = matches!(ret, Type::Void);
        let ecj = self.env.syms().ecj;
        let elided = ecj && self.env.ecj_lambda_elided(&self.node);
        let mut values = Vec::new();
        let mut has_void_return = false;
        if !body.expression && !void {
            lambda_returns(&self.node, &mut values, &mut has_void_return);
        }
        if body.expression {
            let r = body.returns.first();
            if void {
                if !body.expr_stmt {
                    let p = r.map(|r| r.pos).unwrap_or(pos);
                    return Err(MethodCheckDetail::functional(
                        p,
                        void_body_message(body.void_target),
                    ));
                }
                if let Some(r) = r
                    && let Some(ArgType::Call(p)) = &r.arg
                {
                    call_thrown.push((u32::from(r.at), cx.check_statement_call(p)?));
                }
                return Ok(call_thrown);
            }
            if let Some(r) = r
                && let Some(arg) = &r.arg
                && !constant_assignable(cx, r.constant, ret)
            {
                let thrown = self
                    .check_return_arg(cx, arg, ret, r.at, pending)
                    .map_err(|d| self.wrap_return(r.pos, d))?;
                call_thrown.extend(thrown);
            }
            return Ok(call_thrown);
        }
        let mut own = PendingNodes::default();
        let collected = if cx.hands_over_stuck() {
            pending
        } else {
            &mut own
        };
        for r in &body.returns {
            match (&r.arg, void) {
                (Some(_), true) => {
                    return Err(self.wrap_return(
                        pos,
                        MethodCheckDetail::functional(pos, "unexpected return value"),
                    ));
                }
                (None, false) if elided => {}
                (None, false) => {
                    let missing = if self.explicit.is_some()
                        && self.env.types().syms.raw
                        && !self.env.syms().ecj
                    {
                        MethodCheckDetail::functional(pos, "missing return value")
                    } else {
                        self.env.missing_return(cx, pos, ret, false)
                    };
                    return Err(self.wrap_return(pos, missing));
                }
                (Some(_), false) if constant_assignable(cx, r.constant, ret) => {}
                (Some(arg), false) => {
                    let strict = std::mem::replace(&mut cx.strict, false);
                    let checked = cx.check_return_thrown_at(arg, ret, u32::from(r.at), collected);
                    cx.strict = strict;
                    call_thrown.extend(checked.map_err(|d| self.wrap_return(r.pos, d))?);
                }
                (None, true) => {}
            }
        }
        if body.can_complete && !void && !matches!(ret, Type::Error) {
            let missing = if elided {
                false
            } else if ecj {
                has_void_return || values.is_empty()
            } else {
                true
            };
            if missing {
                return Err(self.wrap_return(pos, self.env.missing_return(cx, pos, ret, true)));
            }
        }
        cx.complete_pending(own)?;
        Ok(call_thrown)
    }

    fn check_return_arg(
        &self,
        cx: &mut ArgCheck<'_, '_>,
        arg: &ArgType<'c>,
        ret: &Type,
        at: TextSize,
        pending: &mut PendingNodes<'c>,
    ) -> Result<Vec<(u32, Vec<Type>)>, MethodCheckDetail> {
        let strict = std::mem::replace(&mut cx.strict, false);
        let checked = cx.check_nested_thrown_at(arg, ret, u32::from(at), pending);
        cx.strict = strict;
        checked
    }
}

fn void_body_message(target: Option<&'static str>) -> String {
    match target {
        Some(target) => format!("bad return type in lambda expression\n  {target}"),
        None => "lambda body is not compatible with a void functional interface\n  (consider using a block lambda body, or use a statement expression instead)".to_string(),
    }
}

fn numeric(t: &Type) -> bool {
    matches!(t, Type::Primitive(p) if crate::types::is_numeric(*p))
}

pub(crate) fn int_constant(v: &Expr) -> Option<i32> {
    match v.ty {
        Type::Primitive(
            merapi_model::PrimitiveType::Int
            | merapi_model::PrimitiveType::Short
            | merapi_model::PrimitiveType::Char
            | merapi_model::PrimitiveType::Byte,
        ) => v.constant.as_ref().and_then(|c| c.as_int()),
        _ => None,
    }
}

fn constant_assignable(cx: &ArgCheck<'_, '_>, constant: Option<i32>, ret: &Type) -> bool {
    let Some(value) = constant else {
        return false;
    };
    let target = match ret {
        Type::Primitive(p) => Some(*p),
        Type::Class(_) => cx.types.unboxed_type(ret),
        _ => None,
    };
    matches!(
        target,
        Some(
            p @ (merapi_model::PrimitiveType::Byte
            | merapi_model::PrimitiveType::Short
            | merapi_model::PrimitiveType::Char)
        ) if crate::types::fits(p, value)
    )
}

pub(crate) fn stuck_vars_of(
    cx: &ArgCheck<'_, '_>,
    e: &ast::Expr,
    pt: &Type,
    source: u32,
    out: &mut Vec<InferVar>,
    deps: &mut Vec<InferVar>,
) {
    let push_free = |t: &Type, out: &mut Vec<InferVar>| {
        for v in cx.free_vars(t) {
            if !out.contains(&v) {
                out.push(v);
            }
        }
    };
    match strip_parens(e) {
        ast::Expr::ConditionalExpr(c) => {
            if let Some(t) = c.then_expr() {
                stuck_vars_of(cx, &t, pt, source, out, deps);
            }
            if let Some(t) = c.else_expr() {
                stuck_vars_of(cx, &t, pt, source, out, deps);
            }
        }
        ast::Expr::SwitchExpr(sw) => {
            for r in crate::switch::switch_results(&sw) {
                stuck_vars_of(cx, &r, pt, source, out, deps);
            }
        }
        ast::Expr::LambdaExpr(l) => {
            if cx.is_inference_var(pt) {
                push_free(pt, out);
                return;
            }
            let Ok(desc) = cx.types.find_descriptor_type(pt) else {
                return;
            };
            if is_implicit(&l, source) && desc.params.iter().any(|p| !cx.free_vars(p).is_empty()) {
                for p in desc.params.iter() {
                    push_free(p, out);
                }
                push_free(&desc.ret, deps);
                for t in desc.throws.iter() {
                    push_free(t, deps);
                }
            }
            if let Some(b) = l.body_expr() {
                stuck_vars_of(cx, &b, &desc.ret, source, out, deps);
            } else {
                let mut rets = Vec::new();
                let mut void = false;
                lambda_returns(&l, &mut rets, &mut void);
                for r in rets {
                    stuck_vars_of(cx, &r, &desc.ret, source, out, deps);
                }
            }
        }
        ast::Expr::MethodRef(_) => {
            if cx.is_inference_var(pt) {
                push_free(pt, out);
                return;
            }
            let Ok(desc) = cx.types.find_descriptor_type(pt) else {
                return;
            };
            if desc.params.iter().any(|p| !cx.free_vars(p).is_empty()) {
                for p in desc.params.iter() {
                    push_free(p, out);
                }
                push_free(&desc.ret, deps);
                for t in desc.throws.iter() {
                    push_free(t, deps);
                }
            }
        }
        _ => {}
    }
}

fn ecj_more_specific_result(
    cx: &merapi_types::SpecificCx<'_, '_>,
    inferred: bool,
    found: &Type,
    other: &Type,
    results: &[(bool, bool)],
) -> bool {
    match (inferred, found.is_primitive()) {
        (true, true) => cx.unbounded_var(other),
        (true, false) => false,
        (false, true) => {
            !results.is_empty()
                && results
                    .iter()
                    .all(|&(standalone, primitive)| standalone && primitive)
        }
        (false, false) => {
            !results.is_empty()
                && results
                    .iter()
                    .all(|&(standalone, primitive)| !(standalone && primitive))
        }
    }
}

pub(crate) fn is_implicit(l: &ast::LambdaExpr, source: u32) -> bool {
    let params = l.parameters();
    !params.is_empty()
        && (!l.has_explicit_types()
            || source >= 10
                && params.iter().all(
                    |p| matches!(p.ty(), Some(ast::Type::ClassType(c)) if crate::attr::is_var(&c)),
                ))
}

impl<'a, 'c> DeferredArg<'c> for LambdaArg<'a, 'c> {
    fn explicit_params(&self) -> Option<&[Type]> {
        self.explicit.as_deref()
    }

    fn ecj_failed_result(&self) -> bool {
        self.explicit.as_ref().is_some_and(|explicit| {
            self.explicit_body(explicit)
                .returns
                .iter()
                .any(|r| matches!(r.arg, Some(ArgType::Standalone(Type::Error))))
        })
    }

    fn stuck(&self, cx: &ArgCheck<'_, '_>, formal: &Type) -> Stuck {
        let mut vars = Vec::new();
        let mut deps = Vec::new();
        let mut overload = self.implicit();
        let mut returned = |returns: &[SpecReturn<'c>], ret: &Type| {
            for r in returns {
                if let Some(ArgType::Deferred(d)) = &r.arg {
                    let s = d.stuck(cx, ret);
                    overload |= s.overload;
                    for v in s.vars {
                        if !vars.contains(&v) {
                            vars.push(v);
                        }
                    }
                    for v in s.deps {
                        if !deps.contains(&v) {
                            deps.push(v);
                        }
                    }
                }
            }
        };
        match &self.explicit {
            Some(explicit) if !cx.is_inference_var(formal) => {
                if let Ok(desc) = cx.types.find_descriptor_type(formal) {
                    returned(&self.explicit_body(explicit).returns, &desc.ret);
                }
            }
            None if let Some((params, ret)) = self.ecj_known_parameters(cx, formal) => {
                returned(&self.implicit_body(cx, &params, &ret).returns, &ret);
            }
            _ => stuck_vars_of(
                cx,
                &ast::Expr::LambdaExpr(self.node.clone()),
                formal,
                self.env.lambda_var_source(),
                &mut vars,
                &mut deps,
            ),
        }
        Stuck {
            vars,
            deps,
            overload,
        }
    }

    fn check_structural(
        &self,
        cx: &mut ArgCheck<'_, '_>,
        formal: &Type,
    ) -> Result<(), MethodCheckDetail> {
        if cx.is_inference_var(formal) {
            return Ok(());
        }
        let pos = self.pos();
        let desc = cx.types.find_descriptor_type(formal).map_err(|e| {
            let message = self.env.not_functional(formal, &e);
            self.env.target_failure(pos, formal, message)
        })?;
        if desc.params.len() != self.node.parameters().len()
            && !(self.env.syms().ecj
                && self
                    .node
                    .parameters()
                    .iter()
                    .any(|p| p.ty().is_some() && p.name().is_none()))
        {
            if self.env.cx.sources.options.javac >= 27 && !self.env.cx.sources.options.ecj.active {
                return Err(MethodCheckDetail::functional(
                    pos,
                    self.env.wrong_arity(formal),
                ));
            }
            return Err(MethodCheckDetail::functional(
                pos,
                "incompatible parameter types in lambda expression",
            ));
        }
        let void = matches!(desc.ret, Type::Void);
        if let Some(e) = self.node.body_expr() {
            if void && !is_expression_statement(&e) {
                return Err(
                    self.wrap_return(pos, self.env.missing_return(cx, pos, &desc.ret, false))
                );
            }
            return Ok(());
        }
        let mut rets = Vec::new();
        let mut has_void_return = false;
        lambda_returns(&self.node, &mut rets, &mut has_void_return);
        if void {
            if !rets.is_empty() {
                let message = match self.env.syms().ecj {
                    true => "bad return type in lambda expression\n  unexpected return value",
                    false => "unexpected return value",
                };
                return Err(MethodCheckDetail::functional(pos, message));
            }
        } else if self.env.syms().ecj {
            let compatible = if has_void_return {
                false
            } else if !rets.is_empty() {
                true
            } else if self.env.ecj_lambda_elided(&self.node) {
                ecj_shape_dnc_unresolved(&self.node)
            } else {
                !self.can_complete_normally()
            };
            if !compatible {
                return Err(
                    self.wrap_return(pos, self.env.missing_return(cx, pos, &desc.ret, false))
                );
            }
        } else if has_void_return || self.can_complete_normally() {
            return Err(self.wrap_return(pos, self.env.missing_return(cx, pos, &desc.ret, false)));
        }
        Ok(())
    }

    fn check(
        &self,
        cx: &mut ArgCheck<'_, '_>,
        formal: &Type,
        pending: &mut PendingNodes<'c>,
    ) -> Result<(), MethodCheckDetail> {
        let pos = self.pos();
        if cx.is_inference_var(formal) {
            return Ok(());
        }
        let info = self
            .env
            .target_info(formal, self.explicit.as_deref(), true)
            .map_err(|f| self.env.target_failure(pos, formal, f))
            .and_then(|info| {
                self.env
                    .declared_target(pos, info, formal, self.explicit.as_deref())
            })?;
        if self.explicit.is_some() && &info.target != formal {
            let _ = cx.compatible(&info.target, formal);
        }
        let desc = info.desc;
        let n = self.node.parameters().len();
        if n != desc.params.len()
            && !(self.env.syms().ecj
                && self
                    .node
                    .parameters()
                    .iter()
                    .any(|p| p.ty().is_some() && p.name().is_none()))
        {
            return Err(MethodCheckDetail::functional(
                pos,
                self.env.wrong_arity(&info.target),
            ));
        }
        let param_types = match &self.explicit {
            Some(ex) => {
                let desc_binary = self.env.desc_is_binary(&info.target);
                for (a, b) in desc.params.iter().zip(ex.iter()) {
                    let same = if self.env.syms().ecj {
                        matches!(b, Type::Error) || cx.is_same_type(a, b)
                    } else {
                        let a = if desc_binary {
                            a.clone()
                        } else {
                            crate::enter::unresolved_to_error(self.env.model(), a)
                        };
                        let b = crate::enter::unresolved_to_error(self.env.model(), b);
                        cx.is_same_type(&a, &b)
                    };
                    if !same {
                        return Err(MethodCheckDetail::functional(
                            pos,
                            self.env.parameter_mismatch(
                                &self.env.origins(cx, &desc.params),
                                &self.env.origins(cx, ex),
                            ),
                        ));
                    }
                }
                ex.clone()
            }
            None => desc.params.iter().map(|p| cx.as_inst_type(p)).collect(),
        };
        let ret = desc.ret.clone();
        let fresh;
        let body = match &self.explicit {
            Some(ex) => self.explicit_body(ex),
            None => {
                fresh = self.implicit_body(cx, &param_types, &ret);
                &*fresh
            }
        };
        if cx.mode != DeferredMode::Speculative && !cx.is_free_any(&param_types) {
            cx.record_resolved(&body.resolved);
        }
        let call_thrown = self.check_returns(cx, body, &ret, pos, pending)?;
        if cx.mode != DeferredMode::Speculative && cx.is_free_any(&desc.throws) {
            let mut thrown_at: rustc_hash::FxHashMap<TextSize, Vec<Type>> = Default::default();
            for (at, thrown) in call_thrown {
                thrown_at
                    .entry(TextSize::from(at))
                    .or_default()
                    .extend(thrown);
            }
            let nested = self.env.cx.nested.borrow();
            let nested = match self.env.syms().ecj {
                true => nested.as_slice(),
                false => &[],
            };
            let thrown = crate::exc::lambda_thrown(
                self.env.cx.file,
                self.env.types(),
                &body.body,
                nested,
                &thrown_at,
            );
            cx.check_ex_constraints(&thrown, &desc.throws);
        }
        Ok(())
    }

    fn more_specific(
        &self,
        cx: &merapi_types::SpecificCx<'_, '_>,
        s: &Type,
        t: &Type,
    ) -> Option<bool> {
        let explicit = self.explicit.as_ref()?;
        let body = self.explicit_body(explicit);
        Some(
            cx.functional_interface_most_specific(s, t, &|t_ret, s_ret| {
                if matches!(s_ret, Type::Void) {
                    return true;
                }
                if matches!(t_ret, Type::Void) {
                    return false;
                }
                let results: Vec<&SpecReturn<'_>> =
                    body.returns.iter().filter(|r| r.arg.is_some()).collect();
                if !results.is_empty() && cx.unrelated_functional_interfaces(t_ret, s_ret) {
                    return results.iter().all(|r| match &r.arg {
                        Some(ArgType::Deferred(d)) => {
                            d.more_specific(cx, t_ret, s_ret).unwrap_or(false)
                        }
                        _ => false,
                    });
                }
                if self.env.syms().ecj
                    && t_ret.is_primitive() != s_ret.is_primitive()
                    && !results
                        .iter()
                        .any(|r| matches!(r.arg, Some(ArgType::Deferred(_))))
                {
                    return ecj_more_specific_result(
                        cx,
                        cx.free(t),
                        t_ret,
                        s_ret,
                        &results
                            .iter()
                            .map(|r| (r.standalone, r.ty.is_primitive()))
                            .collect::<Vec<_>>(),
                    );
                }
                if !results.is_empty() && t_ret.is_primitive() != s_ret.is_primitive() {
                    return results.iter().all(|r| {
                        let primitive = r.standalone && r.ty.is_primitive();
                        primitive == t_ret.is_primitive() && primitive != s_ret.is_primitive()
                    });
                }
                cx.compatible_by_subtyping(t_ret, s_ret)
            }),
        )
    }

    fn display(&self) -> String {
        self.display.clone()
    }
}

fn declares_bindings(condition: &ast::Expr) -> bool {
    condition
        .syntax()
        .descendants()
        .any(|n| ast::InstanceofExpr::cast(n).is_some_and(|i| i.pattern().is_some()))
}
