use merapi_diag::{Diagnostic, MessageKey};
use merapi_model::{ClassId, Type};
use merapi_span::{Span, Symbol};
use merapi_syntax::ast::{self, AstNode};
use merapi_syntax::{SyntaxKind, SyntaxNode};

use crate::attr::{Attr, start};
use crate::generics::TypeOps;
use crate::lint;
use crate::messages;
use crate::resolve::Cand;

pub struct CallCtx<'x> {
    pub at: Span,
    pub param_missing: bool,
    pub site: Option<&'x Type>,
    pub arg_unchecked: Option<bool>,
}

impl Attr<'_, '_> {
    pub fn warn(&mut self, category: &'static str, key: MessageKey, at: Span, args: &[String]) {
        self.warn_where(category, key, at, args, "");
    }

    pub(crate) fn feature_check(&mut self, feature: crate::features::Feature, at: Span) -> bool {
        let options = &self.cx.sources.options;
        if options.ecj.active {
            return false;
        }
        let lang = crate::features::Lang::new(
            options.source,
            options.javac,
            options.preview,
            options.force_preview,
        );
        if let Some(d) = lang.check(feature, at) {
            if d.severity == merapi_diag::Severity::Error {
                self.diags.push(d);
            } else {
                self.warn("preview", d.key, at, &d.args);
                self.cx.uses_preview.set(true);
            }
            return true;
        }
        false
    }

    pub(crate) fn allows_pattern_switch(&self) -> bool {
        let options = &self.cx.sources.options;
        crate::features::Lang::new(
            options.source,
            options.javac,
            options.preview,
            options.force_preview,
        )
        .allows_pattern_switch()
    }

    pub(crate) fn warn_unchecked_result(&mut self, node: &SyntaxNode, found: &Type, req: &Type) {
        self.warn_unchecked_assign(self.span_of(node), found, req);
        let parens = node.ancestors().skip(1);
        let parens = parens.take_while(|p| p.kind() == merapi_syntax::SyntaxKind::PAREN_EXPR);
        for paren in parens.filter(|_| !self.syms().ecj).collect::<Vec<_>>() {
            self.warn_unchecked_assign(self.span_of(&paren), found, req);
        }
    }

    pub fn warn_unchecked_assign(&mut self, at: Span, found: &Type, req: &Type) {
        if self.cx.sources.options.ecj.active {
            let mut captures = 0u32;
            let mut seen = Vec::new();
            let args = [
                self.ecj_captured_type_into(found, &mut captures, &mut seen),
                self.ecj_captured_type_into(req, &mut captures, &mut seen),
            ];
            self.warn_where("unchecked", messages::UNCHECKED_ASSIGN, at, &args, "");
            return;
        }
        let mentioned = [found.clone(), req.clone()];
        let (found, req, where_) = self.numbered(&mentioned, || {
            (
                self.display(found),
                self.display(req),
                self.where_clause(&mentioned),
            )
        });
        self.warn_where(
            "unchecked",
            messages::UNCHECKED_ASSIGN,
            at,
            &[found, req],
            &where_,
        );
    }

    pub fn warn_where(
        &mut self,
        category: &'static str,
        key: MessageKey,
        at: Span,
        args: &[String],
        where_: &str,
    ) {
        let mut caps = self.types().take_capture_where();
        caps.insert_str(0, where_);
        let bit = lint::category_bit(category);
        let within = self.suppress & lint::WITHIN_DEPRECATED != 0
            && if self.cx.sources.options.javac < 27 {
                category == "deprecation"
            } else {
                key == messages::HAS_BEEN_DEPRECATED
            };
        if self.constant_only
            || ((self.suppress & bit != 0 || within) && !self.cx.sources.options.ecj.active)
        {
            return;
        }
        let mut d = Diagnostic::warning(key).lint(category).at(at);
        d.args = args.to_vec();
        d.where_clause = caps;
        self.diags.push(d);
    }

    pub fn needs_inference(&mut self, node: &SyntaxNode, what: &str) {
        let at = self.span_at(crate::attr::pref(node), node);
        self.needs_inference_at(at, what);
    }

    pub fn needs_inference_at(&mut self, at: Span, what: &str) {
        self.error(
            merapi_diag::messages::NOT_IMPLEMENTED,
            at,
            &[format!("type inference for {what}")],
        );
    }

    pub(crate) fn declared_signature(&self, cand: &Cand) -> (Vec<Type>, Vec<Type>) {
        let model = self.model();
        model
            .methods_named(cand.owner, cand.name.as_str())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|id| model.method(id))
            .find(|m| m.descriptor == cand.descriptor)
            .map(|m| {
                (
                    m.type_params.iter().map(|v| Type::TypeVar(*v)).collect(),
                    m.params.to_vec(),
                )
            })
            .unwrap_or_else(|| (Vec::new(), cand.params.to_vec()))
    }

    fn hidden_return(&self, cand: &Cand) -> String {
        let method = cand.method.and_then(|m| self.model().method(m));
        match method.filter(|m| !m.is_constructor()) {
            Some(m) => self.types().hidden(std::slice::from_ref(&m.ret)),
            None => String::new(),
        }
    }

    pub fn method_desc(&self, cand: &Cand) -> (String, Vec<Type>) {
        let (tvars, params) = self.declared_signature(cand);
        let own = cand.method.filter(|m| {
            let info = self.model().method(*m);
            info.is_some_and(|i| i.params[..] == params[..])
        });
        let varargs = !self.syms().ecj
            && cand
                .method
                .and_then(|m| self.model().method(m))
                .is_some_and(|i| i.is_varargs());
        let declared = self.types().method_params(own, &params, varargs);
        let name = if cand.name.as_str() == "<init>" {
            self.types().class_symbol(cand.owner)
        } else {
            cand.name.to_string()
        };
        let prefix = if tvars.is_empty() {
            String::new()
        } else {
            format!("<{}>", self.types().display_list(&tvars))
        };
        let ret = self.hidden_return(cand);
        (format!("{prefix}{name}({declared}){ret}"), params)
    }

    pub(crate) fn member_params(&self, cand: &Cand) -> Vec<Type> {
        let explicit = self.cx.explicit_params.borrow();
        let generic = explicit
            .iter()
            .find(|(params, _)| std::sync::Arc::ptr_eq(params, &cand.params))
            .map(|(_, member)| member)
            .or(cand.unerased_params.as_ref().filter(|_| cand.infer));
        generic.unwrap_or(&cand.params).to_vec()
    }

    pub(crate) fn member_desc(&self, cand: &Cand) -> (String, Vec<Type>) {
        let explicit = self.cx.explicit_params.borrow();
        let generic = explicit
            .iter()
            .find(|(params, _)| std::sync::Arc::ptr_eq(params, &cand.params))
            .map(|(_, member)| member)
            .or(cand.unerased_params.as_ref().filter(|_| cand.infer));
        let params = generic.unwrap_or(&cand.params).to_vec();
        let name = if cand.name.as_str() == "<init>" {
            self.types().class_symbol(cand.owner)
        } else {
            cand.name.to_string()
        };
        let prefix = if generic.is_some() {
            let (tvars, _) = self.declared_signature(cand);
            format!("<{}>", self.types().display_list(&tvars))
        } else {
            String::new()
        };
        let shown = if self.source_declared(cand) {
            self.types().display_list_source(&params)
        } else {
            self.types().display_list(&params)
        };
        let own = cand.method.filter(|m| {
            let info = self.model().method(*m);
            info.is_some_and(|i| i.params[..] == params[..])
        });
        let shown = match own {
            Some(_) => self.types().method_params(own, &params, cand.varargs),
            None => crate::types::method_args(shown, cand.varargs),
        };
        let ret = match cand.name.as_str() {
            "<init>" => String::new(),
            _ => self.types().hidden(std::slice::from_ref(&cand.ret)),
        };
        (format!("{prefix}{name}({shown}){ret}"), params)
    }

    pub fn numbered<R>(&self, tys: &[Type], f: impl FnOnce() -> R) -> R {
        self.types().with_distinct_type_vars(tys, f)
    }

    pub fn warn_unchecked_call(&mut self, cand: &Cand, raw: &Type, at: Span) {
        if self.cx.sources.options.ecj.active {
            let Some(m) = cand.method else {
                return;
            };
            let model = self.model();
            let short = crate::unused::Short(model);
            let erased: Vec<Type> = model
                .method(m)
                .map(|i| i.params.iter().map(|p| self.types().erasure(p)).collect())
                .unwrap_or_default();
            let varargs = model.method(m).is_some_and(|i| i.is_varargs());
            let n = erased.len();
            let params = erased
                .iter()
                .enumerate()
                .map(|(i, p)| match p {
                    Type::Array(e) if varargs && i + 1 == n => {
                        format!("{}...", short.short_type(e))
                    }
                    p => short.short_type(p),
                })
                .collect::<Vec<_>>()
                .join(", ");
            let (key, mut args) = if cand.name.as_str() == "<init>" {
                (
                    crate::ecj_messages::UNSAFE_RAW_CONSTRUCTOR,
                    vec![short.raw_short(m.class), params, short.short_class(m.class)],
                )
            } else {
                (
                    crate::ecj_messages::UNSAFE_RAW_METHOD,
                    vec![
                        cand.name.to_string(),
                        params,
                        short.raw_short(m.class),
                        short.short_class(m.class),
                    ],
                )
            };
            if crate::generics::raw_members_name_a_variable(model, m.class, Some(cand.name)) {
                args.push(model.class_name(m.class).to_string());
            }
            let root = self.cx.sources.root(self.cx.scope.file_index);
            let at = match root.syntax().covering_element(at.range) {
                rowan::NodeOrToken::Node(n)
                    if n.kind() == merapi_syntax::SyntaxKind::METHOD_CALL =>
                {
                    Span::new(at.file, crate::unused::statement_range(&n))
                }
                _ => at,
            };
            self.warn("unchecked", key, at, &args);
            return;
        }
        let (tvars, params) = self.declared_signature(cand);
        let mut tys = tvars;
        tys.extend(params.iter().cloned());
        tys.push(raw.clone());
        let (desc, shown) = self.numbered(&tys, || {
            (
                self.method_desc(cand).0,
                format!("{}{}", self.display(raw), self.where_clause(&params)),
            )
        });
        self.warn(
            "unchecked",
            messages::UNCHECKED_CALL_MBR_OF_RAW_TYPE,
            at,
            &[desc, shown],
        );
    }

    fn ecj_raw_diamond(
        &mut self,
        cand: &Cand,
        phase: u8,
        applied: &[crate::ir::Expr],
        nodes: Option<&ast::ArgList>,
        ctx: &CallCtx<'_>,
    ) -> Option<Option<Vec<Type>>> {
        if cand.name.as_str() != "<init>" {
            return None;
        }
        let (at, site) = (ctx.at, ctx.site);
        let nodes: Vec<ast::Expr> = nodes?.args().collect();
        let innermost = self.constructor_call(at)?;
        let creation = innermost
            .ancestors()
            .take_while(|n| crate::unused::trimmed_range(n).start() == at.range.start())
            .filter_map(ast::NewExpr::cast)
            .find(|n| crate::unused::trimmed_range(n.syntax()).contains_range(at.range))
            .or_else(|| ast::NewExpr::cast(innermost.clone()))?;
        if !crate::infer::new_is_diamond(&creation) {
            return None;
        }
        let model = self.model();
        let id = cand.method?;
        let (method, class) = (model.method(id)?, model.complete(id.class).ok()?);
        let mt = self.types().mt?;
        let unchecked: Vec<usize> = applied
            .iter()
            .zip(&nodes)
            .enumerate()
            .filter(|(i, (arg, node))| {
                let param = method.params.get(*i).or(method.params.last());
                let param = match param {
                    Some(Type::Array(e)) if phase == 3 && i + 1 >= method.params.len() => {
                        Some(&**e)
                    }
                    param => param,
                };
                param.is_some_and(|param| self.ecj_infers_unchecked(arg, node, param))
            })
            .map(|(i, _)| i)
            .collect();
        if unchecked.is_empty() {
            return None;
        }
        let vars: Vec<Type> = class
            .type_params
            .iter()
            .map(|v| Type::TypeVar(*v))
            .collect();
        let bounds: Vec<Type> = vars.iter().map(|v| self.types().erasure(v)).collect();
        let generic = !method.type_params.is_empty();
        let mut erased = Vec::new();
        let mut substituted = Vec::new();
        for (i, param) in method.params.iter().enumerate() {
            let replaced = mt.subst(param, &vars, &bounds);
            erased.push(self.types().erasure(param));
            substituted.push(match cand.params.get(i) {
                Some(inferred) if generic && replaced == *param => inferred.clone(),
                _ => replaced,
            });
        }
        let shown = |types: &[Type]| {
            let mut types = types.to_vec();
            let last = match types.last_mut() {
                Some(last) if method.is_varargs() => match last {
                    Type::Array(e) => {
                        *last = (**e).clone();
                        "..."
                    }
                    _ => "",
                },
                _ => "",
            };
            format!("{}{last}", self.ecj_render_types(&types).join(", "))
        };
        let short = crate::unused::Short(model);
        let mut args = vec![
            short.raw_short(id.class),
            shown(&erased),
            short.short_class(id.class),
        ];
        match site {
            Some(Type::Class(site)) if site.outer.is_some() => {
                let outer = site.outer.as_ref()?;
                args[0] = format!("{}.{}", short.short_type(outer), short.simple(id.class));
            }
            _ => {
                let inner = !class.flags.contains(merapi_model::Flags::STATIC);
                if let merapi_model::Nesting::Member { outer } = class.nesting
                    && inner
                    && self.types().is_generic(outer)
                {
                    return None;
                }
            }
        }
        let outermost = std::iter::successors(Some(creation.syntax().clone()), |n| {
            n.parent()
                .filter(|p| p.kind() == merapi_syntax::SyntaxKind::PAREN_EXPR)
        });
        let range = crate::unused::trimmed_range(&outermost.last()?);
        let key = crate::ecj_messages::UNSAFE_RAW_CONSTRUCTOR;
        let anonymous = creation
            .syntax()
            .children()
            .any(|n| n.kind() == merapi_syntax::SyntaxKind::CLASS_BODY);
        let settles = crate::generics::raw_members_name_a_variable(model, id.class, None);
        if anonymous {
            let list = creation.syntax().children().find_map(ast::ArgList::cast)?;
            let end = crate::unused::trimmed_range(list.syntax()).end();
            let start = crate::unused::trimmed_range(creation.ty()?.syntax()).start();
            let call = merapi_span::TextRange::new(start, end);
            self.warn("unchecked", key, Span::new(at.file, range), &args);
            if settles {
                args.push(model.class_name(id.class).to_string());
            }
            self.warn("unchecked", key, Span::new(at.file, call), &args);
            return Some(None);
        }
        if settles {
            args.push(model.class_name(id.class).to_string());
            args.push(shown(&substituted));
            for node in unchecked.iter().filter_map(|i| nodes.get(*i)) {
                args.push(u32::from(self.span_of(node.syntax()).range.start()).to_string());
            }
        }
        self.warn("unchecked", key, Span::new(at.file, range), &args);
        Some(settles.then_some(substituted))
    }

    fn ecj_infers_unchecked(&self, arg: &crate::ir::Expr, node: &ast::Expr, param: &Type) -> bool {
        use crate::ir::ExprKind;
        fn leaf(ty: &Type) -> &Type {
            match ty {
                Type::Array(element) => leaf(element),
                ty => ty,
            }
        }
        if !matches!(leaf(param), Type::Class(c) if !c.args.is_empty()) {
            return false;
        }
        let node = crate::infer::strip(node);
        let inferred = match &node {
            ast::Expr::MethodCall(call) => {
                let explicit = call
                    .syntax()
                    .children()
                    .any(|n| ast::TypeArguments::can_cast(n.kind()));
                let ExprKind::Invoke { method, .. } = &arg.kind else {
                    return false;
                };
                let info = self.model().complete(method.owner).ok();
                let info = info.as_ref().and_then(|info| {
                    let same = |m: &&merapi_model::MethodInfo| {
                        m.name == method.name && m.descriptor == method.descriptor
                    };
                    info.methods.iter().find(same)
                });
                !explicit && info.is_none_or(|m| self.mentions_method_tvar(&m.ret))
            }
            ast::Expr::NewExpr(new) => crate::infer::new_is_diamond(new),
            ast::Expr::ConditionalExpr(_) | ast::Expr::SwitchExpr(_) => true,
            _ => false,
        };
        !inferred && self.is_unchecked_conversion(&arg.ty, param)
    }

    fn invocation_names(&self, cand: &Cand) -> (bool, String, String) {
        let ctor = cand.name.as_str() == "<init>";
        let name = if ctor {
            self.types().class_symbol(cand.owner)
        } else {
            cand.name.to_string()
        };
        (ctor, name, cand.name.to_string())
    }

    fn ecj_settle_raw_types(&mut self, raw: &Type, name: Symbol, at: Span) {
        let model = self.model();
        let mut seen = Vec::new();
        let mut next = raw.class_id();
        while let Some(class) = next.filter(|c| !seen.contains(c)) {
            seen.push(class);
            next = model.complete(class).ok().and_then(|i| i.superclass_id());
        }
        let settled: Vec<String> = seen
            .into_iter()
            .filter(|c| crate::generics::raw_members_name_a_variable(model, *c, Some(name)))
            .map(|c| model.class_name(c).to_string())
            .collect();
        for class in settled {
            self.diags.push(settled_raw_type(class, at));
        }
    }

    pub fn check_raw_call(
        &mut self,
        cand: &Cand,
        node: &SyntaxNode,
        (at_deferred, deferred): (usize, usize),
    ) {
        if let Some(raw) = &cand.raw_site
            && !cand.erased_params_changed
            && self.cx.sources.options.ecj.active
        {
            let at = Span::new(self.cx.file, crate::unused::statement_range(node));
            self.ecj_settle_raw_types(&raw.clone(), cand.name, at);
        }
        if let Some(raw) = &cand.raw_site
            && cand.erased_params_changed
        {
            let raw = raw.clone();
            let at = if self.cx.sources.options.ecj.active {
                Span::new(self.cx.file, crate::unused::statement_range(node))
            } else {
                self.span_at(crate::attr::pref(node), node)
            };
            let before = self.diags.len();
            self.warn_unchecked_call(cand, &raw, at);
            if deferred > 0 && at_deferred + deferred <= before {
                let added = self.diags.len() - before;
                self.diags[at_deferred..].rotate_right(added);
            }
        }
    }

    pub fn ecj_invocation_span(&self, at: Span) -> Span {
        match self
            .cx
            .sources
            .root(self.cx.scope.file_index)
            .syntax()
            .covering_element(at.range)
        {
            rowan::NodeOrToken::Node(n) => {
                let n = if n.kind() == merapi_syntax::SyntaxKind::ARG_LIST {
                    n.parent()
                } else {
                    Some(n)
                };
                match n {
                    Some(p) if p.kind() == merapi_syntax::SyntaxKind::METHOD_CALL => {
                        Span::new(at.file, crate::unused::statement_range(&p))
                    }
                    _ => at,
                }
            }
            _ => at,
        }
    }

    pub(crate) fn constructor_call(&self, at: Span) -> Option<SyntaxNode> {
        use merapi_syntax::SyntaxKind::{ENUM_CONSTANT, METHOD_CALL, NEW_EXPR};
        let root = self.cx.sources.root(self.cx.scope.file_index);
        let token = root
            .syntax()
            .token_at_offset(at.range.start())
            .right_biased();
        token.and_then(|t| {
            t.parent_ancestors()
                .find(|n| matches!(n.kind(), METHOD_CALL | NEW_EXPR | ENUM_CONSTANT))
        })
    }

    fn anonymous_call(&self, at: Span) -> Option<(bool, SyntaxNode)> {
        let call = self.constructor_call(at)?;
        let is_body = |c: &SyntaxNode| c.kind() == merapi_syntax::SyntaxKind::CLASS_BODY;
        let body = call.children().find(is_body)?;
        let new = ast::NewExpr::cast(call);
        Some((new.is_some_and(|n| crate::infer::new_is_diamond(&n)), body))
    }

    pub(crate) fn warn_anonymous_varargs(&mut self, params: &[Type], applied: &[Type], at: Span) {
        use merapi_syntax::SyntaxKind::{CLASS_BODY, ENUM_CONSTANT};
        if self.syms().ecj {
            return;
        }
        let Some(Type::Array(elem)) = params.last() else {
            return;
        };
        let call = self.constructor_call(at);
        let body = call.and_then(|c| match c.kind() {
            ENUM_CONSTANT => Some(c),
            _ => c.children().find(|c| c.kind() == CLASS_BODY),
        });
        let Some(body) = body.filter(|_| !self.types().is_reifiable(elem)) else {
            return;
        };
        let body_at = self.span_at(start(&body), &body);
        let array = applied.last().filter(|p| !self.types().is_reifiable(p));
        let array = array.map(|p| self.display(p));
        let elem = (**elem).clone();
        let shown = self.numbered(std::slice::from_ref(&elem), || {
            let clause = self.where_clause(std::slice::from_ref(&elem));
            format!("{}{clause}", self.display(&elem))
        });
        let name = format!("x{}", params.len() - 1);
        let key = messages::UNCHECKED_VARARGS_NON_REIFIABLE;
        self.warn("unchecked", key, body_at, &[shown, name]);
        if let Some(array) = array.filter(|_| self.varargs_call) {
            let key = messages::UNCHECKED_GENERIC_ARRAY_CREATION;
            self.warn("unchecked", key, at, &[array]);
        }
    }

    pub(crate) fn unchecked_constructor_span(&self, at: Span) -> Span {
        use merapi_syntax::SyntaxKind::{ARG_LIST, CLASS_BODY, ENUM_CONSTANT, METHOD_CALL};
        if self.cx.sources.options.ecj.active {
            return at;
        }
        let call = self.constructor_call(at);
        let Some(call) = call.filter(|c| c.kind() != ENUM_CONSTANT) else {
            return at;
        };
        let part = match call.kind() {
            METHOD_CALL => ARG_LIST,
            _ => CLASS_BODY,
        };
        match call.children().find(|c| c.kind() == part) {
            Some(part) => self.span_at(start(&part), &part),
            None => at,
        }
    }

    fn applied_arg_list(&self, args: &[crate::ir::Expr]) -> String {
        use crate::ir::ExprKind;
        let javac = !self.syms().ecj;
        let shown = |a: &crate::ir::Expr| match a.kind {
            ExprKind::Conditional { .. } | ExprKind::Switch { .. } if javac => self.arg_capture(a),
            _ => self.shown_type(a),
        };
        let parts: Vec<String> = args
            .iter()
            .map(|a| {
                if a.ty == Type::Error
                    && matches!(a.kind, ExprKind::Error)
                    && let Some(name) = self.error_ident_name(a.pos)
                {
                    return name;
                }
                self.types().display(&shown(a))
            })
            .collect();
        parts.join(",")
    }

    fn error_ident_name(&self, pos: merapi_span::TextSize) -> Option<String> {
        let root = self.cx.sources.root(self.cx.scope.file_index);
        let token = root.syntax().token_at_offset(pos).right_biased()?;
        if token.text_range().start() != pos {
            return None;
        }
        let mut node = match token.kind() {
            merapi_syntax::SyntaxKind::IDENT => token.parent()?,
            merapi_syntax::SyntaxKind::DOT => {
                let parent = token.parent()?;
                if parent.kind() != merapi_syntax::SyntaxKind::FIELD_ACCESS {
                    return None;
                }
                parent
            }
            _ => return None,
        };
        if token.kind() == merapi_syntax::SyntaxKind::IDENT {
            while let Some(parent) = node.parent()
                && parent.kind() == merapi_syntax::SyntaxKind::FIELD_ACCESS
                && parent.text_range().start() == pos
            {
                node = parent;
            }
        }
        node.descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| t.kind() == merapi_syntax::SyntaxKind::IDENT)
            .last()
            .map(|t| t.text().to_string())
    }

    pub fn check_call_args(
        &mut self,
        cand: &Cand,
        phase: u8,
        args: &[crate::ir::Expr],
        nodes: Option<ast::ArgList>,
        ctx: CallCtx<'_>,
    ) {
        let (at, param_missing, site) = (ctx.at, ctx.param_missing, ctx.site);
        let mut unchecked = Vec::new();
        let mut node_list: Option<Vec<ast::Expr>> = None;
        if ctx.arg_unchecked != Some(false) {
            for (i, a) in args.iter().enumerate() {
                let p = if phase < 3 {
                    cand.params.get(i)
                } else {
                    cand.vararg_param_ref(i)
                };
                if let Some(p) = p
                    && a.ty.is_reference()
                    && p.is_reference()
                    && cand.solves_param(i)
                    && self.is_unchecked_conversion(&a.ty, p)
                {
                    unchecked.push((i, a.ty.clone(), p.clone()));
                }
            }
        }
        if self.cx.sources.options.ecj.redundant_type_arguments
            && !self.speculative
            && !crate::find::active()
            && let Some(nodes) = &nodes
        {
            self.ecj_redundant_argument_types(cand, phase, nodes);
        }
        let mut raw_creation = None;
        if self.syms().ecj {
            let ecj_at = self.ecj_invocation_span(at);
            if !param_missing && (!unchecked.is_empty() || cand.unchecked_infer) {
                raw_creation = self.ecj_raw_diamond(cand, phase, args, nodes.as_ref(), &ctx);
            }
            if phase == 3
                && !param_missing
                && !cand.flags.contains(merapi_model::Flags::SAFE_VARARGS)
                && let Some(last) = cand.params.last()
                && !self.types().is_reifiable(last)
            {
                let shown = match last {
                    Type::Array(e) => self.types().display(e),
                    t => self.types().display(t),
                };
                self.warn(
                    "unchecked",
                    messages::UNCHECKED_GENERIC_ARRAY_CREATION,
                    ecj_at,
                    &[shown],
                );
            }
            if !param_missing
                && raw_creation.is_none()
                && cand.raw_site.is_none()
                && (!unchecked.is_empty()
                    || cand.unchecked_targs
                    || self.ecj_unchecked_bounds(cand))
                && let Some(m) = cand.method
                && let Some(info) = self.model().method(m)
                && !info.type_params.is_empty()
            {
                let short = crate::unused::Short(self.model());
                let ctor = cand.name.as_str() == "<init>";
                let parameterized_alloc = ctor
                    && !unchecked.is_empty()
                    && site.is_some_and(
                        |s| matches!(s, Type::Class(c) if !c.args.is_empty() && c.class == m.class),
                    );
                if parameterized_alloc {
                    let n = cand.params.len();
                    let varargs_last =
                        cand.varargs && matches!(cand.params.last(), Some(Type::Array(_)));
                    let pts: Vec<Type> = cand
                        .params
                        .iter()
                        .enumerate()
                        .map(|(i, p)| match p {
                            Type::Array(e) if cand.varargs && i + 1 == n => (**e).clone(),
                            t => t.clone(),
                        })
                        .collect();
                    let mut rendered = self.ecj_render_types(&pts);
                    if varargs_last && let Some(last) = rendered.last_mut() {
                        last.push_str("...");
                    }
                    let params = rendered.join(", ");
                    let args = [short.raw_short(m.class), params, short.short_class(m.class)];
                    self.warn(
                        "unchecked",
                        crate::ecj_messages::UNSAFE_RAW_CONSTRUCTOR,
                        ecj_at,
                        &args,
                    );
                } else {
                    let key = if ctor {
                        crate::ecj_messages::UNSAFE_RAW_GENERIC_CONSTRUCTOR
                    } else {
                        crate::ecj_messages::UNSAFE_RAW_GENERIC_METHOD
                    };
                    let owner = match site {
                        Some(site) => self.ecj_owner_display(site, m.class),
                        None => short.raw_short(m.class),
                    };
                    let name = if ctor {
                        self.types().simple_name(cand.owner)
                    } else {
                        cand.name.to_string()
                    };
                    let captured: Vec<Type> = args
                        .iter()
                        .map(|a| self.ecj_direct_capture(&a.ty))
                        .collect();
                    let shown_args = self.ecj_render_args(&captured).join(", ");
                    let args = [name, self.ecj_orig_params(cand), owner, shown_args];
                    self.warn("unchecked", key, ecj_at, &args);
                }
            }
        }

        let warned = !param_missing
            && (!unchecked.is_empty() || cand.unchecked_targs || cand.unchecked_infer);
        let creation = (warned && !self.syms().ecj && cand.name.as_str() == "<init>")
            .then(|| self.anonymous_call(at))
            .flatten();
        let anonymous = creation
            .as_ref()
            .filter(|(diamond, _)| !diamond)
            .and_then(|(_, body)| {
                let index = self.cx.sources.class_at(self.cx.scope.file_index, body)?;
                let info = self.model().method(cand.method?)?;
                Some((
                    info.type_params.is_empty(),
                    self.cx.sources.classes()[index].id,
                ))
            });
        if unchecked.is_empty()
            && !param_missing
            && !cand.unchecked_targs
            && cand.unchecked_infer
            && let Some(declared) =
                cand.method
                    .and_then(|m| self.model().method(m))
                    .map(|m| match anonymous {
                        Some((true, _)) => cand.params.to_vec(),
                        _ => m.params.to_vec(),
                    })
        {
            let (ctor, name, javac_name) = self.invocation_names(cand);
            let mentioned: Vec<Type> = declared
                .iter()
                .cloned()
                .chain(args.iter().map(|a| a.ty.clone()))
                .collect();
            let (required, found, where_) = self.numbered(&mentioned, || {
                let required = if declared.is_empty() {
                    "no arguments".to_string()
                } else {
                    self.types().display_list(&declared)
                };
                let found = if args.is_empty() {
                    "no arguments".to_string()
                } else {
                    self.applied_arg_list(args)
                };
                (required, found, self.where_clause(&mentioned))
            });
            let at = match ctor && creation.is_none() {
                true => self.unchecked_constructor_span(at),
                false => at,
            };
            let kind = if ctor { "constructor" } else { "method" };
            let owner_kind = self.types().javac_kind_name(cand.owner).to_string();
            let owner = match &anonymous {
                Some((_, class)) => {
                    let name = self.model().class_name(*class).as_str().replace('/', ".");
                    match self.syms().raw {
                        true => format!("compiler.misc.anonymous.class: {name}"),
                        false => format!("<anonymous {name}>"),
                    }
                }
                None => self.types().class_symbol(cand.owner),
            };
            self.warn_where(
                "unchecked",
                messages::UNCHECKED_METH_INVOCATION_APPLIED,
                at,
                &[
                    kind.to_string(),
                    name,
                    owner_kind,
                    owner,
                    required,
                    found,
                    javac_name.clone(),
                ],
                &where_,
            );
        }
        if !param_missing && (!unchecked.is_empty() || cand.unchecked_targs) {
            let (ctor, name, javac_name) = self.invocation_names(cand);
            let declared = cand
                .method
                .filter(|_| !self.syms().ecj)
                .and_then(|m| self.model().method(m))
                .map(|m| m.params.to_vec())
                .map(|declared| match anonymous {
                    Some((true, _)) => cand.params.to_vec(),
                    _ => declared,
                })
                .filter(|d| d.len() == cand.params.len());
            let (required, found, where_) = match &declared {
                Some(declared) => {
                    let mentioned: Vec<Type> = declared
                        .iter()
                        .cloned()
                        .chain(args.iter().map(|a| a.ty.clone()))
                        .collect();
                    self.numbered(&mentioned, || {
                        let required = if declared.is_empty() {
                            "no arguments".to_string()
                        } else {
                            self.types().display_list(declared)
                        };
                        let found = if args.is_empty() {
                            "no arguments".to_string()
                        } else {
                            self.applied_arg_list(args)
                        };
                        (required, found, self.where_clause(&mentioned))
                    })
                }
                None => (
                    if cand.params.is_empty() {
                        "no arguments".to_string()
                    } else {
                        self.types().display_list(&cand.params)
                    },
                    if args.is_empty() {
                        "no arguments".to_string()
                    } else {
                        self.applied_arg_list(args)
                    },
                    String::new(),
                ),
            };
            let at = match ctor && creation.is_none() {
                true => self.unchecked_constructor_span(at),
                false => at,
            };
            let kind = if ctor { "constructor" } else { "method" };
            let owner_kind = self.types().javac_kind_name(cand.owner).to_string();
            let owner = match &anonymous {
                Some((_, class)) => {
                    let name = self.model().class_name(*class).as_str().replace('/', ".");
                    match self.syms().raw {
                        true => format!("compiler.misc.anonymous.class: {name}"),
                        false => format!("<anonymous {name}>"),
                    }
                }
                None => self.types().class_symbol(cand.owner),
            };
            if !cand.propagated {
                self.warn_where(
                    "unchecked",
                    messages::UNCHECKED_METH_INVOCATION_APPLIED,
                    at,
                    &[
                        kind.to_string(),
                        name,
                        owner_kind,
                        owner,
                        required,
                        found,
                        javac_name.clone(),
                    ],
                    &where_,
                );
            }
            for (i, s, t) in unchecked {
                let at = match nodes.as_ref().and_then(|l| {
                    let list = node_list.get_or_insert_with(|| l.args().collect());
                    list.get(i)
                }) {
                    Some(n) => self.span_of(n.syntax()),
                    None => at,
                };
                let shown_req = match (&declared, &raw_creation) {
                    (_, Some(None)) => continue,
                    (_, Some(Some(params))) if i < params.len() => params[i].clone(),
                    (Some(d), _) if phase < 3 || i + 1 < d.len() => d[i].clone(),
                    _ => t,
                };
                let forced = nodes
                    .as_ref()
                    .and_then(|l| l.args().nth(i))
                    .zip(args.get(i))
                    .is_some_and(|(n, a)| self.ecj_forced_to_be_raw(a, n.syntax()));
                let fits = raw_creation.is_some() && !self.is_unchecked_conversion(&s, &shown_req);
                if !forced && !fits {
                    self.warn_unchecked_assign(at, &s, &shown_req);
                }
            }
        }
        if anonymous.is_none()
            && let Some((true, body)) = &creation
            && let Some(site) = ctx.site
            && let Some(mt) = self.types().mt
            && mt.is_raw(&mt.erasure(site))
            && cand
                .method
                .and_then(|m| self.model().method(m))
                .is_some_and(|m| m.params.iter().any(|p| mt.erasure(p) != *p))
        {
            let raw = mt.erasure(site);
            let at = self.span_at(start(body), body);
            self.warn_unchecked_call(cand, &raw, at);
        }
        self.varargs_call = phase == 3;
        if !self.syms().ecj
            && phase == 3
            && !param_missing
            && !cand.flags.contains(merapi_model::Flags::SAFE_VARARGS)
            && let Some(last) = cand.params.last()
            && !self.types().is_reifiable(last)
            && (cand.name.as_str() != "<init>"
                || !matches!(self.anonymous_call(at), Some((false, _))))
        {
            let shown = self.display(last);
            self.warn(
                "unchecked",
                messages::UNCHECKED_GENERIC_ARRAY_CREATION,
                at,
                &[shown],
            );
        }
    }

    fn has_safe_varargs(&mut self, mods: Option<ast::Modifiers>) -> bool {
        let Some(m) = mods else {
            return false;
        };
        let kept = self.diags.len();
        let safe = m.annotations().any(|a| {
            self.resolve_annotation_type(&a)
                .is_some_and(|c| self.cx.model.class_name(c).as_str() == "java/lang/SafeVarargs")
        });
        self.diags.truncate(kept);
        safe
    }

    pub(crate) fn check_declared_method(
        &mut self,
        info: &merapi_model::MethodInfo,
        name: Option<merapi_span::TextSize>,
        header: Option<merapi_span::Span>,
        node: &SyntaxNode,
    ) {
        let Some(pos) = name else {
            return;
        };
        let at = match header {
            Some(h) if self.syms().ecj => h,
            _ => self.span_at(pos, node),
        };
        if info.flags.contains(merapi_model::Flags::SAFE_VARARGS) {
            self.check_safe_varargs(info, at);
        }
        let plain = !info.flags.intersects(merapi_model::Flags(
            merapi_model::Flags::STATIC.0
                | merapi_model::Flags::PRIVATE.0
                | merapi_model::Flags::ABSTRACT.0,
        ));
        if !plain || !self.types().is_interface(self.cx.class) {
            return;
        }
        let object_member = match info.name.as_str() {
            "toString" | "hashCode" => info.params.is_empty(),
            "equals" => {
                matches!(&*info.params, [p] if p.class_id() == Some(self.syms().object))
            }
            _ => false,
        };
        if object_member {
            let shown = [
                info.name.to_string(),
                self.types().class_symbol(self.cx.class),
            ];
            self.error(messages::DEFAULT_OVERRIDES_OBJECT_MEMBER, at, &shown);
        }
    }

    fn check_safe_varargs(&mut self, info: &merapi_model::MethodInfo, at: merapi_span::Span) {
        let private_allowed = self.cx.sources.options.source >= 9;
        let allowed = info.is_constructor()
            || info.flags.intersects(merapi_model::Flags(
                merapi_model::Flags::STATIC.0 | merapi_model::Flags::FINAL.0,
            ))
            || private_allowed && info.flags.contains(merapi_model::Flags::PRIVATE);
        if info.is_varargs() && allowed {
            return;
        }
        let simple = if info.is_constructor() {
            let shown = self.types().class_symbol(self.cx.class);
            shown.rsplit('.').next().unwrap_or(&shown).to_string()
        } else {
            info.name.to_string()
        };
        if self.syms().ecj {
            let simple = match info.is_constructor() {
                true => self.ecj_short_type(&crate::generics::TypeOps::this_type(
                    self.types(),
                    self.cx.class,
                )),
                false => simple,
            };
            let key = match info.is_varargs() {
                true => crate::ecj_messages::SAFE_VARARGS_ON_NON_FINAL_INSTANCE,
                false => crate::ecj_messages::SAFE_VARARGS_ON_FIXED_ARITY,
            };
            self.error(key, at, &[simple]);
            return;
        }
        let mut params = self.types().display_list(&info.params);
        if info.is_varargs() && params.ends_with("[]") {
            params.truncate(params.len() - 2);
            params.push_str("...");
        }
        let tvars = crate::check::type_params_prefix(self.types(), &info.type_params);
        let ret = self.types().hidden(std::slice::from_ref(&info.ret));
        let shown = format!("{tvars}{simple}({params}){ret}");
        let reason = match (info.is_varargs(), private_allowed) {
            (false, _) => format!("Method {shown} is not a varargs method."),
            (true, true) => format!("Instance method {shown} is neither final nor private."),
            (true, false) => format!("Instance method {shown} is not final."),
        };
        let args = [self.safe_varargs_symbol(), reason];
        self.error(messages::VARARGS_INVALID_TRUSTME_ANNO, at, &args);
    }

    fn safe_varargs_symbol(&self) -> String {
        self.cx
            .model
            .find("java/lang/SafeVarargs")
            .map(|c| self.types().class_symbol(c))
            .unwrap_or_else(|| "SafeVarargs".to_string())
    }

    pub fn check_record_varargs(
        &mut self,
        minfo: &merapi_model::MethodInfo,
        header: &ast::RecordHeader,
        compact: Option<&ast::CompactConstructorDecl>,
    ) {
        use merapi_syntax::SyntaxKind;
        if !minfo.is_varargs() {
            if let Some(c) = compact
                && let Some(name) = c.name()
                && self.has_safe_varargs(c.modifiers())
            {
                let at = crate::enter::token_span(self.cx.file, &name);
                self.check_safe_varargs(minfo, at);
            }
            return;
        }
        let Some(Type::Array(elem)) = minfo.params.last() else {
            return;
        };
        let safe = self.has_safe_varargs(compact.and_then(|c| c.modifiers()));
        if self.types().is_reifiable(elem) {
            if safe
                && !self.syms().ecj
                && let Some(c) = compact
            {
                let decl = c.syntax().clone();
                let at = self.span_at(crate::lints::name_pos(&decl), &decl);
                let reason = format!("Varargs element type {} is reifiable.", self.display(elem));
                self.warn(
                    "varargs",
                    crate::lint_messages::VARARGS_REDUNDANT_TRUSTME_ANNO,
                    at,
                    &[self.safe_varargs_symbol(), reason],
                );
            }
            return;
        }
        if safe {
            return;
        }
        let compact = compact.is_some();
        let Some(last) = header.components().last() else {
            return;
        };
        let Some(name) = last.name() else {
            return;
        };
        let at = if self.syms().ecj {
            name.text_range()
        } else if !compact {
            let Some(record) = header
                .syntax()
                .parent()
                .and_then(|d| crate::enter::first_token(&d, SyntaxKind::RECORD_KW))
            else {
                return;
            };
            merapi_span::TextRange::empty(record.text_range().start())
        } else if self.cx.sources.options.javac < 27 {
            let Some(first) = header.components().next() else {
                return;
            };
            merapi_span::TextRange::empty(crate::unused::trimmed_range(first.syntax()).start())
        } else {
            let after_type = last.ty().map(|t| t.syntax().text_range().end());
            let Some(start) = last
                .syntax()
                .children_with_tokens()
                .filter(|e| !e.kind().is_trivia())
                .find(|e| after_type.is_some_and(|end| e.text_range().start() >= end))
                .map(|e| e.text_range().start())
            else {
                return;
            };
            merapi_span::TextRange::empty(start)
        };
        let at = Span::new(self.cx.file, at);
        let elem = (**elem).clone();
        let shown = if self.syms().ecj {
            self.display(&elem)
        } else {
            self.numbered(std::slice::from_ref(&elem), || {
                format!(
                    "{}{}",
                    self.display(&elem),
                    self.where_clause(std::slice::from_ref(&elem))
                )
            })
        };
        self.warn(
            "unchecked",
            messages::UNCHECKED_VARARGS_NON_REIFIABLE,
            at,
            &[shown, ast::token_name(&name).to_string()],
        );
    }

    pub fn check_varargs_decl(
        &mut self,
        minfo: &merapi_model::MethodInfo,
        list: Option<ast::ParameterList>,
        mods: Option<ast::Modifiers>,
    ) {
        if !minfo.is_varargs() {
            return;
        }
        let Some(Type::Array(elem)) = minfo.params.last() else {
            return;
        };
        let safe = self.has_safe_varargs(mods);
        if self.types().is_reifiable(elem) {
            use merapi_model::Flags;
            let mut allowed = Flags::STATIC.0 | Flags::FINAL.0;
            if self.cx.sources.options.source >= 9 {
                allowed |= Flags::PRIVATE.0;
            }
            if safe
                && (minfo.is_constructor() || minfo.flags.0 & allowed != 0)
                && let Some(decl) = list.as_ref().and_then(|l| l.syntax().parent())
            {
                let at = self.span_at(crate::lints::name_pos(&decl), &decl);
                let reason = format!("Varargs element type {} is reifiable.", self.display(elem));
                self.warn(
                    "varargs",
                    crate::lint_messages::VARARGS_REDUNDANT_TRUSTME_ANNO,
                    at,
                    &[self.safe_varargs_symbol(), reason],
                );
            }
            return;
        }
        if safe {
            return;
        }
        let first = !self.syms().ecj && self.cx.sources.options.javac < 27;
        let Some(p) = list.and_then(|l| {
            if first {
                l.params().next()
            } else {
                l.params().last()
            }
        }) else {
            return;
        };
        let Some(tok) = p.name() else {
            return;
        };
        let at = self.span_at(tok.text_range().start(), p.syntax());
        let elem = (**elem).clone();
        let shown = self.numbered(std::slice::from_ref(&elem), || {
            format!(
                "{}{}",
                self.display(&elem),
                self.where_clause(std::slice::from_ref(&elem))
            )
        });
        self.warn(
            "unchecked",
            messages::UNCHECKED_VARARGS_NON_REIFIABLE,
            at,
            &[shown, ast::token_name(&tok).to_string()],
        );
    }

    pub fn receiver_components(&self, ty: &Type) -> Vec<Type> {
        let mut out = Vec::new();
        let mut work = vec![ty.clone()];
        let mut steps = 0;
        while let Some(t) = work.pop() {
            steps += 1;
            if steps > 64 {
                break;
            }
            match &t {
                Type::TypeVar(v) => work.extend(self.types().type_var_bounds(*v).into_iter().rev()),
                Type::Captured(c) => work.push(c.upper().clone()),
                Type::Intersection(i) => work.extend(i.components.iter().rev().cloned()),
                other => out.push(other.clone()),
            }
        }
        out
    }

    pub(crate) fn outermost(&self, class: ClassId) -> ClassId {
        let mut c = class;
        for _ in 0..64 {
            match self.model().complete(c).map(|i| i.nesting) {
                Ok(merapi_model::Nesting::Member { outer }) => c = outer,
                Ok(
                    merapi_model::Nesting::Local { enclosing }
                    | merapi_model::Nesting::Anonymous { enclosing },
                ) => c = enclosing,
                _ => break,
            }
        }
        c
    }

    pub fn check_preview_api(
        &mut self,
        flags: merapi_model::Flags,
        owner: ClassId,
        name: String,
        at: Span,
    ) {
        if !flags.contains(merapi_model::Flags::PREVIEW_API) || self.constant_only {
            return;
        }
        let module = self.cx.sources.files[self.cx.scope.file_index].module;
        if crate::modules::participates_in_preview(self.model(), owner, module) {
            return;
        }
        if flags.contains(merapi_model::Flags::PREVIEW_REFLECTIVE) {
            self.warn("preview", messages::IS_PREVIEW_REFLECTIVE, at, &[name]);
        } else if self.cx.preview {
            self.cx.uses_preview.set(true);
            self.warn("preview", messages::IS_PREVIEW_WARN, at, &[name]);
        } else {
            self.error(messages::IS_PREVIEW, at, &[name]);
        }
    }

    pub fn check_deprecated(
        &mut self,
        flags: merapi_model::Flags,
        owner: ClassId,
        desc: String,
        at: Span,
    ) {
        self.check_preview_api(flags, owner, desc.clone(), at);
        self.check_deprecated_where(flags, owner, desc, String::new(), at);
    }

    pub(crate) fn check_deprecated_where(
        &mut self,
        flags: merapi_model::Flags,
        owner: ClassId,
        desc: String,
        where_clause: String,
        at: Span,
    ) {
        use merapi_model::Flags;
        if self.syms().ecj
            || !flags.intersects(Flags(Flags::DEPRECATED.0 | Flags::DEPRECATED_REMOVAL.0))
            || self.outermost(owner) == self.outermost(self.cx.class)
        {
            return;
        }
        let location = self.types().class_symbol(owner);
        if flags.contains(Flags::DEPRECATED_REMOVAL) {
            self.warn(
                "removal",
                messages::HAS_BEEN_DEPRECATED_FOR_REMOVAL,
                at,
                &[desc, location, where_clause],
            );
        } else {
            self.warn(
                "deprecation",
                messages::HAS_BEEN_DEPRECATED,
                at,
                &[desc, location, where_clause],
            );
        }
    }

    pub fn check_deprecated_cand(&mut self, cand: &Cand, at: Span) {
        if let Some(m) = cand.method {
            self.cx
                .sources
                .record_use(crate::unused::Used::Method(m), at.file, at.range.start());
        }
        if cand.flags.contains(merapi_model::Flags::PREVIEW_API) && !self.syms().ecj {
            let (tvars, params) = self.declared_signature(cand);
            let mut tys = tvars;
            tys.extend(params);
            let desc = self.numbered(&tys, || self.method_desc(cand).0);
            self.check_preview_api(cand.flags, cand.owner, desc, at);
        }
        if cand.flags.intersects(merapi_model::Flags(
            merapi_model::Flags::DEPRECATED.0 | merapi_model::Flags::DEPRECATED_REMOVAL.0,
        )) {
            let (tvars, params) = self.declared_signature(cand);
            let mut tys = tvars;
            tys.extend(params);
            let (desc, where_clause) =
                self.numbered(&tys, || (self.method_desc(cand).0, self.where_clause(&tys)));
            self.check_deprecated_where(cand.flags, cand.owner, desc, where_clause, at);
        }
    }

    pub fn check_raw_assign(&mut self, target: &crate::ir::Expr, node: &SyntaxNode) {
        if self.cx.sources.options.ecj.active {
            return;
        }
        let crate::ir::ExprKind::Field {
            receiver, field, ..
        } = &target.kind
        else {
            return;
        };
        let model = self.model();
        let Ok(merapi_model::FieldLookup::Found(id)) =
            model.find_field(field.owner, field.name.as_str())
        else {
            return;
        };
        let Some(info) = model.field(id) else {
            return;
        };
        if info.ty.erasure(model) == info.ty {
            return;
        }
        let types = self.types();
        let Some(base) = types.as_super(&types.upper_bound(&receiver.ty), id.class) else {
            return;
        };
        if !types.is_raw(&base) {
            return;
        }
        let at = self.span_of(node);
        let shown = self.display(&base);
        self.warn(
            "unchecked",
            messages::UNCHECKED_ASSIGN_TO_VAR,
            at,
            &[field.name.to_string(), shown],
        );
    }

    pub fn check_raw_assign_ecj(
        &mut self,
        target: &crate::ir::Expr,
        value: &Type,
        converted: &Type,
        constant: Option<&crate::ir::Const>,
        rhs: &ast::Expr,
        node: &SyntaxNode,
    ) {
        if matches!(value, Type::Error) || matches!(converted, Type::Error) {
            return;
        }
        let crate::ir::ExprKind::Field {
            receiver, field, ..
        } = &target.kind
        else {
            return;
        };
        let model = self.model();
        let Ok(merapi_model::FieldLookup::Found(id)) =
            model.find_field(field.owner, field.name.as_str())
        else {
            return;
        };
        let Some(info) = model.field(id) else {
            return;
        };
        if info.flags.contains(merapi_model::Flags::STATIC) {
            return;
        }
        let types = self.types();
        let Some(base) = types.as_super(&types.upper_bound(&receiver.ty), id.class) else {
            return;
        };
        if !types.is_raw(&base) {
            return;
        }
        let boxing = match (value, &target.ty) {
            (Type::Primitive(p), t) if !matches!(t, Type::Primitive(_)) => {
                types.is_subtype(&self.syms().boxed(*p), t)
            }
            (s, Type::Primitive(b)) if !matches!(s, Type::Primitive(_)) => self
                .syms()
                .unboxed(s)
                .is_some_and(|q| q == *b || crate::types::prim_widens(q, *b)),
            _ => false,
        };
        let narrowing_boxing = match (value, &target.ty, constant) {
            (
                Type::Primitive(
                    merapi_model::PrimitiveType::Byte
                    | merapi_model::PrimitiveType::Short
                    | merapi_model::PrimitiveType::Char
                    | merapi_model::PrimitiveType::Int,
                ),
                Type::Class(c),
                Some(crate::ir::Const::Int(v)),
            ) => {
                let syms = self.syms();
                let prim = match c.class {
                    x if x == syms.box_class(merapi_model::PrimitiveType::Byte) => {
                        Some(merapi_model::PrimitiveType::Byte)
                    }
                    x if x == syms.box_class(merapi_model::PrimitiveType::Short) => {
                        Some(merapi_model::PrimitiveType::Short)
                    }
                    x if x == syms.box_class(merapi_model::PrimitiveType::Char) => {
                        Some(merapi_model::PrimitiveType::Char)
                    }
                    _ => None,
                };
                prim.is_some_and(|t| match t {
                    merapi_model::PrimitiveType::Byte => (-128..=127).contains(v),
                    merapi_model::PrimitiveType::Short => (-32768..=32767).contains(v),
                    _ => (0..=65535).contains(v),
                })
            }
            _ => false,
        };
        if boxing || narrowing_boxing {
            return;
        }
        let short = crate::unused::Short(model);
        let shown = match value {
            Type::Null => "null".to_string(),
            Type::Intersection(i) if i.components.iter().all(|c| matches!(c, Type::Class(_))) => {
                let object = model.object_class();
                let stripped = crate::lambda::strip_parens(rhs);
                let explicit_first_object = matches!(&stripped, ast::Expr::CastExpr(cast)
                    if cast.ty().is_some_and(|t| t.syntax().kind() == merapi_syntax::SyntaxKind::INTERSECTION_TYPE)
                    && cast
                        .ty()
                        .and_then(|t| t.syntax().children().find_map(ast::Type::cast))
                        .and_then(|first| {
                            first
                                .syntax()
                                .descendants_with_tokens()
                                .filter_map(|e| e.into_token())
                                .filter(|t| t.kind() == merapi_syntax::SyntaxKind::IDENT)
                                .last()
                                .map(|t| t.text().to_string())
                        })
                        .is_some_and(|name| name == "Object"))
                    && i.components.iter().any(|c| c.class_id() == Some(object));
                let first_body_is_class = i
                    .components
                    .iter()
                    .find(|c| c.class_id() != Some(object))
                    .is_some_and(|c| match c {
                        Type::Class(cc) => !model
                            .complete(cc.class)
                            .is_ok_and(|info| info.flags.contains(merapi_model::Flags::INTERFACE)),
                        _ => false,
                    });
                let preserve = explicit_first_object || first_body_is_class;
                let mut parts: Vec<(String, String)> = Vec::new();
                for c in i.components.iter() {
                    if c.class_id() == Some(object) && !explicit_first_object {
                        continue;
                    }
                    let rendered = self.ecj_render_type(&self.ecj_direct_capture(c));
                    let key = match c {
                        Type::Class(cc) => model
                            .class_name(cc.class)
                            .to_string()
                            .replace(['/', '$'], "."),
                        _ => rendered.clone(),
                    };
                    if !parts.iter().any(|(k, text)| *k == key && *text == rendered) {
                        parts.push((key, rendered));
                    }
                }
                if parts.is_empty() {
                    self.ecj_render_type(value)
                } else {
                    if !preserve {
                        parts.sort();
                    }
                    parts
                        .into_iter()
                        .map(|(_, text)| text)
                        .collect::<Vec<_>>()
                        .join(" & ")
                }
            }
            t => self.ecj_render_type(&self.ecj_direct_capture(t)),
        };
        let at = ast::Expr::cast(node.clone())
            .map(|e| crate::lambda::strip_parens(&e))
            .and_then(|e| ast::FieldAccess::cast(e.syntax().clone()))
            .and_then(|f| f.name())
            .map(|t| Span::new(self.cx.file, t.text_range()))
            .unwrap_or_else(|| self.span_of(node));
        self.warn(
            "unchecked",
            crate::ecj_messages::UNSAFE_RAW_FIELD_ASSIGNMENT,
            at,
            &[
                shown,
                field.name.to_string(),
                short.raw_short(id.class),
                short.short_class(id.class),
            ],
        );
    }

    fn raw_reference(&self, class: ClassId, reference: Option<&ast::ClassType>) -> bool {
        use merapi_model::Nesting;
        let types = self.types();
        if !types.is_generic(class) {
            return false;
        }
        if !types.type_params(class).is_empty() {
            return reference.is_none_or(|r| r.type_arguments().is_none());
        }
        let outer = match self.model().complete(class).map(|i| i.nesting) {
            Ok(Nesting::Member { outer })
            | Ok(Nesting::Local { enclosing: outer })
            | Ok(Nesting::Anonymous { enclosing: outer }) => outer,
            _ => return false,
        };
        let Some(mt) = types.mt else {
            return false;
        };
        let qualifier = reference.and_then(|r| r.qualifier());
        let site = match &qualifier {
            None => {
                let class = reference.and_then(|r| self.header_scope(r.syntax()));
                mt.declared_type(class.unwrap_or(self.cx.class))
            }
            Some(q) => {
                let resolved = self
                    .scope
                    .resolve_type(&ast::Type::ClassType(q.clone()), &mut Vec::new());
                let Some(owner) = resolved.class_id() else {
                    return true;
                };
                match self.raw_reference(owner, Some(q)) {
                    true => Type::class(owner),
                    false => mt.declared_type(owner),
                }
            }
        };
        mt.as_enclosing_super(&site, outer)
            .is_none_or(|found| mt.is_raw(&found))
    }

    fn header_scope(&self, reference: &SyntaxNode) -> Option<ClassId> {
        let class = &self.cx.sources.classes()[self.cx.index];
        let outer = class.outer?;
        let clause = reference.ancestors().find(|n| {
            matches!(
                n.kind(),
                SyntaxKind::EXTENDS_CLAUSE
                    | SyntaxKind::IMPLEMENTS_CLAUSE
                    | SyntaxKind::TYPE_PARAMETERS
                    | SyntaxKind::CLASS_BODY
            )
        })?;
        let header = clause.kind() != SyntaxKind::CLASS_BODY
            && clause.parent()?.text_range() == class.node.range;
        header.then_some(self.cx.sources.classes()[outer].id)
    }

    pub fn check_raw_type(&mut self, ty: &Type, node: &SyntaxNode) {
        fn is_raw(types: &crate::types::Types<'_>, c: &merapi_model::ClassType) -> bool {
            c.args.is_empty()
                && types.is_generic(c.class)
                && (!types.type_params(c.class).is_empty()
                    || c.outer.is_none()
                    || matches!(&c.outer, Some(Type::Class(o)) if is_raw(types, o)))
        }
        let raw = match ty {
            Type::Class(c) if is_raw(self.types(), c) => c.class,
            _ => return,
        };
        let qualified_creation = || {
            let creation = node.parent().and_then(ast::NewExpr::cast);
            creation.is_some_and(|n| n.outer().is_some())
        };
        if self.types().type_params(raw).is_empty()
            && !qualified_creation()
            && !self.raw_reference(raw, ast::ClassType::cast(node.clone()).as_ref())
        {
            return;
        }
        let at = self.span_at(crate::lints::type_name_pos(node), node);
        if self.cx.sources.options.ecj.active {
            if self.cx.sources.options.ecj.avoidable_generics_only {
                let mut nodes = node.ancestors();
                let declared = nodes
                    .find(|n| !matches!(n.kind(), SyntaxKind::CLASS_TYPE | SyntaxKind::ARRAY_TYPE));
                if declared.is_some_and(|d| {
                    matches!(d.kind(), SyntaxKind::PARAMETER | SyntaxKind::METHOD_DECL)
                        && self.ecj_raw_in_supertype(&d)
                }) {
                    return;
                }
            }
            let short = crate::unused::Short(self.model());
            let args = [short.raw_short(raw), short.short_class(raw)];
            let at = Span::new(self.cx.file, crate::unused::trimmed_range(node));
            self.warn("rawtypes", messages::RAW_CLASS_USE, at, &args);
            return;
        }
        let ty = &self.types().erasure(ty);
        let this_type = self.types().this_type(raw);
        let (shown, generic) = self.numbered(&[ty.clone(), this_type.clone()], || {
            (
                self.display(ty),
                format!(
                    "{}{}",
                    self.generic_display(raw),
                    self.where_clause(std::slice::from_ref(&this_type))
                ),
            )
        });
        self.warn("rawtypes", messages::RAW_CLASS_USE, at, &[shown, generic]);
    }

    pub(crate) fn shown_where_clause(&self, tys: &[Type]) -> String {
        if self.syms().names {
            return String::new();
        }
        self.where_clause(tys)
    }

    pub fn where_clause(&self, tys: &[Type]) -> String {
        self.types().where_clause(tys)
    }

    pub fn generic_display(&self, class: ClassId) -> String {
        let types = self.types();
        types.display(&types.this_type(class))
    }

    pub fn validate_node(&mut self, node: &ast::Type, check_raw: bool) {
        let mut ignored = Vec::new();
        let ty = self.scope.resolve_type(node, &mut ignored);
        self.validate_type(node, &ty, check_raw);
    }

    #[cold]
    pub(crate) fn validate_type_arguments(&mut self, list: Option<&ast::TypeArguments>) {
        if self.syms().ecj || self.speculative {
            return;
        }
        for arg in list.iter().flat_map(|l| l.args()) {
            self.validate_node(&arg, true);
        }
    }

    pub(crate) fn signature_type(&self, node: &ast::Type, known: Option<&Type>) -> Type {
        if let Some(t) = known
            && !self.cx.sources.options.ecj.active
            && !self.model().completion_reads_tracked()
            && !crate::enter::is_erroneous_type(self.model(), t)
        {
            return t.clone();
        }
        self.scope.resolve_type(node, &mut Vec::new())
    }

    pub(crate) fn validate_signature_type(&mut self, node: &ast::Type, known: Option<&Type>) {
        let ty = self.signature_type(node, known);
        self.validate_type(node, &ty, true);
    }

    fn receiver_name_type(
        &mut self,
        node: &merapi_syntax::SyntaxNode,
        this_tok: Option<&merapi_syntax::SyntaxToken>,
        is_static: bool,
    ) -> Option<(Type, Span)> {
        if let Some(t) = this_tok {
            if is_static {
                return None;
            }
            let at = self.span_at(t.text_range().start(), node);
            return Some((self.cx.this_type.clone(), at));
        }
        let name = node
            .children()
            .find(|c| c.kind() == merapi_syntax::SyntaxKind::NAME)?;
        let tokens: Vec<merapi_syntax::SyntaxToken> = name
            .children_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| !t.kind().is_trivia())
            .collect();
        let (this, rest) = tokens.split_last()?;
        if this.kind() != merapi_syntax::SyntaxKind::THIS_KW || rest.len() % 2 != 0 {
            return None;
        }
        let segments: Vec<&merapi_syntax::SyntaxToken> = rest.iter().step_by(2).collect();
        let dots: Vec<&merapi_syntax::SyntaxToken> = rest.iter().skip(1).step_by(2).collect();
        if segments
            .iter()
            .any(|t| t.kind() != merapi_syntax::SyntaxKind::IDENT)
        {
            return None;
        }
        let at = self.span_at(dots.last()?.text_range().start(), node);
        let class = self.receiver_qualifier(&segments, &dots, &name, node)?;
        if class == self.cx.class {
            if is_static {
                self.error(messages::NON_STATIC_THIS, at, &["this".to_string()]);
                return None;
            }
            return Some((self.cx.this_type.clone(), at));
        }
        match self.outer_level_this(class) {
            Some((ty, true)) if !is_static => Some((ty, at)),
            Some((ty, false)) if !is_static && self.outer_level_early(class) => Some((ty, at)),
            Some(_) => {
                self.error(messages::NON_STATIC_THIS, at, &["this".to_string()]);
                None
            }
            None => {
                let shown = self.types().class_symbol(class);
                self.error(messages::NOT_ENCL_CLASS, at, &[shown]);
                None
            }
        }
    }

    fn receiver_qualifier(
        &mut self,
        segments: &[&merapi_syntax::SyntaxToken],
        dots: &[&merapi_syntax::SyntaxToken],
        name: &merapi_syntax::SyntaxNode,
        node: &merapi_syntax::SyntaxNode,
    ) -> Option<ClassId> {
        enum Qualifier {
            Class(ClassId),
            Package(String),
        }
        let first = segments.first()?;
        let mut current = match self.scope.lookup_type_in_scope(first.text(), name) {
            crate::enter::Lookup::Found(c) => Qualifier::Class(c),
            crate::enter::Lookup::Ambiguous(a, b) => {
                let at = self.span_at(first.text_range().start(), node);
                let (key, args) = self
                    .cx
                    .sources
                    .type_ambiguity(self.model(), first.text(), a, b);
                self.error(key, at, &args);
                return None;
            }
            _ if segments.len() > 1 => Qualifier::Package(first.text().to_string()),
            _ => {
                let at = self.span_at(first.text_range().start(), node);
                let location = self.cx.sources.site_location(self.model(), self.cx.class);
                self.error(
                    messages::CANT_RESOLVE_TYPE,
                    at,
                    &[first.text().to_string(), location],
                );
                return None;
            }
        };
        for (i, segment) in segments.iter().enumerate().skip(1) {
            let at = self.span_at(dots[i - 1].text_range().start(), node);
            let text = segment.text().to_string();
            current = match current {
                Qualifier::Class(c) => {
                    let shown = || {
                        let names: Vec<&str> = segments[..=i].iter().map(|s| s.text()).collect();
                        names.join(".")
                    };
                    match self.unambiguous_member_type(c, &text, |cx| {
                        if cx.syms().ecj {
                            let range = first.text_range().cover(segment.text_range());
                            (shown(), Span::new(cx.cx.file, range))
                        } else {
                            (text.clone(), at)
                        }
                    }) {
                        Err(()) => return None,
                        Ok(Some(m)) => Qualifier::Class(m),
                        Ok(None) => {
                            let location = self.cx.sources.location(self.model(), c);
                            self.error(messages::CANT_RESOLVE_TYPE, at, &[text, location]);
                            return None;
                        }
                    }
                }
                Qualifier::Package(p) => {
                    let file_index = self.cx.scope.file_index;
                    let internal = format!("{}/{}", p.replace('.', "/"), text);
                    if let Some(c) = self.cx.sources.find(self.model(), file_index, &internal) {
                        let file = &self.cx.sources.files[file_index];
                        if !self.cx.sources.class_visible(
                            self.model(),
                            c,
                            file.module,
                            file.package,
                        ) {
                            let shown = if self.syms().raw || self.syms().ecj {
                                format!("{p}.{text}")
                            } else {
                                text
                            };
                            self.error(messages::CLASS_NOT_PUBLIC, at, &[shown, p]);
                            return None;
                        }
                        Qualifier::Class(c)
                    } else if i + 1 < segments.len() {
                        Qualifier::Package(format!("{p}.{text}"))
                    } else {
                        let module = self.cx.sources.files[file_index].module;
                        let package = p.replace('.', "/");
                        let pid = self.model().lookup_package(module, &package);
                        let has_sources = self
                            .cx
                            .sources
                            .files
                            .iter()
                            .any(|f| f.package.as_str() == package && f.module == module);
                        let package_at = Span::new(
                            self.cx.file,
                            merapi_span::TextRange::new(
                                dots[0].text_range().start(),
                                dots[i - 1].text_range().start(),
                            ),
                        );
                        let ecj_site = self.syms().ecj.then(|| crate::modules::PackageSite {
                            kind: crate::modules::PackageSiteKind::Type,
                            full: segments
                                .iter()
                                .map(|t| t.text().to_string())
                                .collect::<Vec<_>>()
                                .join("."),
                            ranges: segments.iter().map(|t| t.text_range()).collect(),
                            file: self.cx.file,
                            west: None,
                            east: None,
                        });
                        if let Some(d) = crate::modules::invisible_package(
                            self.model(),
                            module,
                            &package,
                            package_at,
                            true,
                            ecj_site,
                        ) {
                            self.diags.push(d);
                        } else if !self.model().package_exists(pid)
                            && !has_sources
                            && !self.cx.sources.encloses_package(&package)
                        {
                            self.error(messages::PACKAGE_DOES_NOT_EXIST, at, &[p]);
                        } else {
                            self.error(
                                messages::CANT_RESOLVE_TYPE,
                                at,
                                &[text, format!("package {p}")],
                            );
                        }
                        return None;
                    }
                }
            };
        }
        match current {
            Qualifier::Class(c) => Some(c),
            Qualifier::Package(_) => None,
        }
    }

    fn check_receiver_ecj(
        &mut self,
        node: &SyntaxNode,
        ty_node: &ast::Type,
        ty: &Type,
        is_ctor: bool,
        is_static: bool,
    ) {
        if matches!(ty, Type::Error) {
            return;
        }
        let Some(this_tok) = node
            .descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .find(|t| t.kind() == merapi_syntax::SyntaxKind::THIS_KW)
        else {
            return;
        };
        let file = self.cx.file;
        let end = this_tok.text_range().end();
        let name = node
            .children()
            .find(|c| c.kind() == merapi_syntax::SyntaxKind::NAME);
        let anonymous = matches!(
            self.model().complete(self.cx.class).map(|i| i.nesting),
            Ok(merapi_model::Nesting::Anonymous { .. })
        );
        let disallowed = Span::new(file, this_tok.text_range());
        if is_static || anonymous {
            self.error(
                messages::RECEIVER_PARAMETER_NOT_APPLICABLE_CONSTRUCTOR_TOPLEVEL_CLASS,
                disallowed,
                &[],
            );
            return;
        }
        let mut expected_class = self.cx.class;
        if is_ctor {
            let nested = self.model().complete(self.cx.class).ok().filter(|i| {
                !i.flags.contains(merapi_model::Flags::STATIC)
                    && matches!(
                        i.nesting,
                        merapi_model::Nesting::Member { .. } | merapi_model::Nesting::Local { .. }
                    )
            });
            match nested.and(self.cx.sources.outer_class(self.cx.model, self.cx.class)) {
                Some(outer) => expected_class = outer,
                None => {
                    self.error(
                        messages::RECEIVER_PARAMETER_NOT_APPLICABLE_CONSTRUCTOR_TOPLEVEL_CLASS,
                        disallowed,
                        &[],
                    );
                    return;
                }
            }
        }
        let qualifier: Vec<String> = name
            .iter()
            .flat_map(|n| n.children_with_tokens())
            .filter_map(|e| e.into_token())
            .filter(|t| t.kind() == merapi_syntax::SyntaxKind::IDENT)
            .map(|t| t.text().to_string())
            .collect();
        let qualified_at = Span::new(
            file,
            merapi_span::TextRange::new(
                name.as_ref()
                    .map_or(this_tok.text_range().start(), |n| n.text_range().start()),
                end,
            ),
        );
        if is_ctor {
            let simple = self.types().simple_name(expected_class);
            if qualifier.len() != 1 || qualifier[0] != simple {
                self.error(
                    messages::INCORRECT_CONSTRUCTOR_RECEIVER_NAME,
                    qualified_at,
                    &[simple],
                );
            }
        } else if !qualifier.is_empty() {
            self.error(messages::RECEIVER_QUALIFIED_IN_METHOD, qualified_at, &[]);
        }
        let expected = self.types().this_type(expected_class);
        if !self.types().is_same_type(&expected, ty) {
            let at = Span::new(file, crate::unused::trimmed_range(ty_node.syntax()));
            let shown = self.ecj_site_name(&expected, expected_class);
            self.error(messages::INCORRECT_RECEIVER_TYPE, at, &[shown]);
        }
    }

    pub fn check_receiver(
        &mut self,
        recv: &ast::ReceiverParameter,
        is_ctor: bool,
        is_static: bool,
    ) {
        let node = recv.syntax();
        let Some(ty_node) = node.children().find_map(ast::Type::cast) else {
            return;
        };
        let name_pos = node
            .children_with_tokens()
            .find(|e| {
                matches!(
                    e.kind(),
                    merapi_syntax::SyntaxKind::THIS_KW | merapi_syntax::SyntaxKind::NAME
                )
            })
            .map_or_else(|| start(node), |e| e.text_range().start());
        let mut found_diags = Vec::new();
        let ty = self.scope.resolve_type(&ty_node, &mut found_diags);
        self.diags.extend(found_diags);
        let this_tok = node
            .children_with_tokens()
            .filter_map(|e| e.into_token())
            .find(|t| t.kind() == merapi_syntax::SyntaxKind::THIS_KW);
        if self.cx.sources.options.ecj.active {
            self.check_receiver_ecj(node, &ty_node, &ty, is_ctor, is_static);
        } else {
            if is_static && let Some(t) = &this_tok {
                let at = self.span_at(t.text_range().start(), node);
                self.error(messages::NON_STATIC_THIS, at, &["this".to_string()]);
            }
            let name_ty = self.receiver_name_type(node, this_tok.as_ref(), is_static);
            let expected = if is_ctor {
                match self.cx.sources.outer_class(self.cx.model, self.cx.class) {
                    Some(outer) => Some((
                        self.types().this_type(outer),
                        messages::INCORRECT_CONSTRUCTOR_RECEIVER_TYPE,
                        messages::INCORRECT_CONSTRUCTOR_RECEIVER_NAME,
                    )),
                    None => {
                        let at = self.span_at(name_pos, node);
                        self.error(
                            messages::RECEIVER_PARAMETER_NOT_APPLICABLE_CONSTRUCTOR_TOPLEVEL_CLASS,
                            at,
                            &[],
                        );
                        None
                    }
                }
            } else {
                Some((
                    self.types().this_type(self.cx.class),
                    messages::INCORRECT_RECEIVER_TYPE,
                    messages::INCORRECT_RECEIVER_NAME,
                ))
            };
            if let Some((expected, type_key, name_key)) = expected {
                if !matches!(ty, Type::Error) && !self.types().is_same_type(&expected, &ty) {
                    let type_pos = crate::enter::javac_type_pos(ty_node.syntax());
                    let at = self.span_at(type_pos, node);
                    let args = [self.display(&expected), self.display(&ty)];
                    self.error(type_key, at, &args);
                }
                if let Some((found, name_at)) = &name_ty
                    && !self.types().is_same_type(&expected, found)
                {
                    let args = [self.display(&expected), self.display(found)];
                    self.error(name_key, *name_at, &args);
                }
            }
        }
        let mods = node.children().find_map(ast::Modifiers::cast);
        let flags = crate::enter::modifier_flags(mods.as_ref());
        if flags.0 != 0 {
            let at = self.span_at(name_pos, node);
            self.error(
                messages::MOD_NOT_ALLOWED_HERE,
                at,
                &[crate::enter::flag_set(flags.0)],
            );
        }
    }

    pub fn receiver_annotations(&mut self, recv: &ast::ReceiverParameter) {
        let node = recv.syntax();
        let Some(ty_node) = node.children().find_map(ast::Type::cast) else {
            return;
        };
        let mut ignored = Vec::new();
        let ty = self.scope.resolve_type(&ty_node, &mut ignored);
        if !matches!(ty, Type::Error)
            && let Some(m) = node.children().find_map(ast::Modifiers::cast)
        {
            self.receiver_declaration_annotations(&m);
        }
    }

    pub fn validate_type_params(&mut self, tps: Option<ast::TypeParameters>) {
        let Some(tps) = tps else {
            return;
        };
        if !self.cx.sources.options.ecj.active {
            for p in tps.params() {
                self.lint_type_param_bounds(&p);
            }
        }
        for p in tps.params() {
            for b in p.bounds() {
                self.validate_node(&b, true);
            }
        }
    }

    fn lint_type_param_bounds(&mut self, p: &ast::TypeParameter) {
        let bounds = p.bounds();
        if bounds.len() < 2 {
            return;
        }
        let mut ignored = Vec::new();
        let tys: Vec<Type> = bounds
            .iter()
            .map(|b| self.scope.resolve_type(b, &mut ignored))
            .collect();
        if tys.iter().all(|t| matches!(t, Type::Class(_))) {
            let at = self.span_at(start(p.syntax()), p.syntax());
            self.lint_intersection(&tys, at);
        }
    }

    pub fn note_fused_bound_annotation_errors(
        &mut self,
        tps: Option<ast::TypeParameters>,
        target_void: bool,
    ) {
        if !self.cx.sources.options.ecj.active || !target_void {
            return;
        }
        let Some(tps) = tps else {
            return;
        };
        for p in tps.params() {
            let Some(bound) = p.syntax().children().find(|n| {
                (n.kind() == merapi_syntax::SyntaxKind::TYPE_BOUND
                    || n.kind() == merapi_syntax::SyntaxKind::ERROR)
                    && n.descendants()
                        .any(|d| d.kind() == merapi_syntax::SyntaxKind::ERROR && d.text() == "<>")
            }) else {
                continue;
            };
            for a in bound.descendants().filter_map(ast::Annotation::cast) {
                let Some(name) = a.name() else {
                    continue;
                };
                let segments: Vec<String> = name
                    .segments()
                    .map(|t| ast::token_name(&t).to_string())
                    .collect();
                let Some(c) = self.scope.resolve_dotted(&segments, a.syntax()) else {
                    continue;
                };
                let Some(targets) = self
                    .cx
                    .model
                    .complete(c)
                    .ok()
                    .and_then(|i| i.annotation_meta.targets.as_ref().map(|t| t.to_vec()))
                else {
                    continue;
                };
                let has_type_use = targets.iter().any(|t| t.as_str() == "TYPE_USE");
                let has_method = targets.iter().any(|t| t.as_str() == "METHOD");
                if has_type_use && !has_method {
                    let at = self.span_at(start(a.syntax()), a.syntax());
                    self.error(
                        crate::ecj_messages::ILLEGAL_TYPE_ANNOTATION_FOR_VOID_METHOD,
                        at,
                        &[],
                    );
                }
            }
        }
    }

    pub(crate) fn ecj_annotated_package(&mut self, annos: &[SyntaxNode], ty: &ast::Type) {
        let mut element = ty.clone();
        while let ast::Type::ArrayType(a) = &element
            && let Some(e) = a.element()
        {
            element = e;
        }
        let ast::Type::ClassType(ct) = &element else {
            return;
        };
        let mut names = Vec::new();
        let mut segment = Some(ct.clone());
        while let Some(s) = segment {
            let Some(token) = s.name() else {
                return;
            };
            names.push(ast::token_name(&token).to_string());
            segment = s.qualifier();
        }
        names.reverse();
        let Some(class) = self.scope.resolve_dotted(&names, ct.syntax()) else {
            return;
        };
        let package = self.model().package_name(self.model().class_package(class));
        let first = package.as_str().split(['.', '/']).next();
        if names.len() < 2 || first != Some(names[0].as_str()) {
            return;
        }
        for a in annos {
            let at = self.span_at(start(a), a);
            self.error(
                messages::TYPE_ANNOTATION_INADMISSIBLE,
                at,
                &[String::new(), String::new(), String::new()],
            );
        }
    }

    pub(crate) fn check_package_annotations(&mut self, ty: &ast::Type) {
        match ty {
            ast::Type::ArrayType(a) => {
                if let Some(e) = a.element() {
                    self.check_package_annotations(&e);
                }
            }
            ast::Type::WildcardType(w) => {
                if let Some(b) = w.bound() {
                    self.check_package_annotations(&b);
                }
            }
            ast::Type::IntersectionType(i) => {
                for t in i.types() {
                    self.check_package_annotations(&t);
                }
            }
            ast::Type::UnionType(u) => {
                for t in u.types() {
                    self.check_package_annotations(&t);
                }
            }
            ast::Type::ClassType(ct) => self.check_class_package_annotations(ct),
            _ => {}
        }
    }

    fn check_class_package_annotations(&mut self, ct: &ast::ClassType) {
        let mut segments = vec![ct.clone()];
        while let Some(q) = segments.last().and_then(|s| s.qualifier()) {
            segments.push(q);
        }
        for seg in &segments {
            if let Some(args) = seg.type_arguments() {
                for a in args.args() {
                    self.check_package_annotations(&a);
                }
            }
        }
        if segments.len() < 2 {
            return;
        }
        let mut names = Vec::with_capacity(segments.len());
        for seg in segments.iter().rev() {
            let Some(tok) = seg.name() else {
                return;
            };
            names.push(ast::token_name(&tok).to_string());
        }
        let Some(class) = self.scope.resolve_dotted(&names, ct.syntax()) else {
            return;
        };
        let pkg = self
            .cx
            .model
            .package_name(self.cx.model.class_package(class));
        let pkg_parts: Vec<&str> = pkg
            .as_str()
            .split(['.', '/'])
            .filter(|p| !p.is_empty())
            .collect();
        if pkg_parts.is_empty()
            || names.len() <= pkg_parts.len()
            || !names[..pkg_parts.len()]
                .iter()
                .zip(pkg_parts.iter())
                .all(|(a, b)| a == b)
        {
            return;
        }
        for j in 0..pkg_parts.len() {
            let seg = &segments[segments.len() - 1 - j];
            let annos: Vec<ast::Annotation> = seg
                .syntax()
                .children()
                .filter_map(ast::Annotation::cast)
                .collect();
            if annos.is_empty() {
                continue;
            }
            if j == 0 {
                for a in annos {
                    let at = self.span_at(start(a.syntax()), a.syntax());
                    let mut d = Diagnostic::error(messages::TYPE_ANNOTATION_INADMISSIBLE).at(at);
                    d.args = vec![String::new(), String::new(), String::new()];
                    self.diags.push(d);
                }
            } else {
                let at = Span::new(
                    self.cx.file,
                    merapi_span::TextRange::new(
                        start(annos[0].syntax()),
                        annos[annos.len() - 1].syntax().text_range().end(),
                    ),
                );
                self.diags.push(
                    Diagnostic::error(merapi_syntax::messages::TYPE_ANNOTATIONS_ILLEGAL_HERE)
                        .at(at),
                );
            }
        }
    }

    fn record_ecj_type_ref(&mut self, node: &ast::Type, ty: &Type) {
        if self.cx.sources.options.ecj.null_types {
            let range = node.syntax().text_range();
            self.cx
                .sources
                .ecj_type_refs
                .lock()
                .entry(self.cx.file)
                .or_default()
                .entry(range.start())
                .or_insert((range.end(), ty.clone()));
        }
    }

    #[inline(never)]
    fn validate_ecj_type(&mut self, node: &ast::Type, ty: &Type) {
        self.record_ecj_type_ref(node, ty);
        if !self.speculative {
            let green = node.syntax().green();
            if green.children().len() > 1 && crate::annotate::green_has_annotation(&green) {
                self.check_package_annotations(node);
            }
        }
    }

    #[inline]
    pub fn validate_type(&mut self, node: &ast::Type, ty: &Type, check_raw: bool) {
        if self.syms().ecj {
            self.validate_ecj_type(node, ty);
        }
        self.validate_type_in(node, ty, check_raw, true, false);
    }

    pub fn validate_ecj_clause_type(&mut self, node: &ast::Type, ty: &Type) {
        self.record_ecj_type_ref(node, ty);
        self.validate_type_in(node, ty, true, true, true);
    }

    pub fn validate_ecj_clause_node(&mut self, node: &ast::Type) {
        let mut ignored = Vec::new();
        let ty = self.scope.resolve_type(node, &mut ignored);
        self.validate_ecj_clause_type(node, &ty);
    }

    fn raw_qualified_inner(&self, ct: &ast::ClassType, class: ClassId) -> bool {
        ct.qualifier().is_some_and(|q| q.type_arguments().is_none())
            && self.cx.sources.has_outer_instance(self.model(), class)
            && self
                .model()
                .complete(class)
                .is_ok_and(|info| match info.nesting {
                    merapi_model::Nesting::Member { outer } => {
                        !self.types().type_params(outer).is_empty()
                            && !self.parameterized_through(ct, outer)
                    }
                    _ => false,
                })
    }

    fn parameterized_through(&self, ct: &ast::ClassType, outer: ClassId) -> bool {
        let Some(q) = ct.qualifier() else {
            return false;
        };
        let site = self
            .scope
            .resolve_type(&ast::Type::ClassType(q), &mut Vec::new());
        let (Some(mt), Some(c)) = (self.types().mt, site.class_id()) else {
            return false;
        };
        c != outer && !mt.is_raw(&site) && mt.as_super(&site, outer).is_some_and(|t| !mt.is_raw(&t))
    }

    fn qualified_by_type_var(&self, ct: &ast::ClassType) -> bool {
        let Some(q) = ct.qualifier() else {
            return false;
        };
        if q.qualifier().is_some() {
            return false;
        }
        let Some(name) = q.name() else {
            return false;
        };
        matches!(
            self.scope
                .lookup_type_in_scope(&ast::token_name(&name), q.syntax()),
            crate::enter::Lookup::TypeVar(..)
        )
    }

    fn ecj_missing_args_link(&self, ct: &ast::ClassType) -> Option<(ast::ClassType, Type)> {
        let mut links = vec![ct.clone()];
        while let Some(q) = links.last().and_then(|l| l.qualifier()) {
            links.push(q);
        }
        links.reverse();
        if links.iter().all(|l| l.type_arguments().is_none()) {
            return None;
        }
        let sources = self.cx.sources;
        let mut prev: Option<(ClassId, Type)> = None;
        let mut param = false;
        let mut raw = false;
        for link in links {
            let ty = self
                .scope
                .resolve_type(&ast::Type::ClassType(link.clone()), &mut Vec::new());
            let Type::Class(lc) = &ty else {
                if prev.is_some() {
                    return None;
                }
                continue;
            };
            let class = lc.class;
            let inner = sources.has_outer_instance(self.model(), class);
            let outer = sources.outer_class(self.model(), class);
            let qualifying = match &prev {
                None => outer
                    .filter(|&o| inner && self.ecj_converts_parameterized(o))
                    .map(|o| self.types().this_type(o)),
                Some((p, qt)) if outer == Some(*p) && param => Some(qt.clone()),
                _ => None,
            };
            let qualified_raw = matches!(&prev, Some((p, _)) if outer == Some(*p) && raw);
            let generic = !self.types().type_params(class).is_empty();
            if link.type_arguments().is_some() {
                param = true;
                raw = false;
            } else if generic {
                if inner && let Some(q) = qualifying {
                    return Some((link, q));
                }
                param = false;
                raw = true;
            } else {
                param = inner && (qualifying.is_some() || qualified_raw);
                raw = false;
            }
            prev = Some((class, ty));
        }
        None
    }

    fn ecj_converts_parameterized(&self, class: ClassId) -> bool {
        let sources = self.cx.sources;
        !self.types().type_params(class).is_empty()
            || (sources.has_outer_instance(self.model(), class)
                && sources
                    .outer_class(self.model(), class)
                    .is_some_and(|o| self.ecj_converts_parameterized(o)))
    }

    fn qualifier_parameterized(&self, ct: &ast::ClassType) -> bool {
        self.parameterized_qualifier(ct)
            .is_some_and(|(_, qt)| self.all_params_nonempty(&qt))
    }

    fn all_params_nonempty(&self, t: &Type) -> bool {
        let Type::Class(c) = t else {
            return false;
        };
        if c.args.is_empty() && !self.types().type_params(c.class).is_empty() {
            return false;
        }
        !c.args.is_empty()
            || c.outer
                .as_ref()
                .is_some_and(|o| self.all_params_nonempty(o))
    }

    fn validate_type_in(
        &mut self,
        node: &ast::Type,
        ty: &Type,
        check_raw: bool,
        is_outer: bool,
        ecj_clause: bool,
    ) {
        match (node, ty) {
            (ast::Type::ArrayType(a), Type::Array(c)) => {
                if let Some(e) = a.element() {
                    self.validate_type_in(&e, c, check_raw, is_outer, ecj_clause);
                }
            }
            (ast::Type::ClassType(ct), Type::Class(c)) => {
                let hidden_clause = ecj_clause
                    && self.cx.sources.options.ecj.active
                    && self.scope.inaccessible_member_type(ty);
                let mut qualifier = None;
                if !self.signature_types {
                    if let Some((q, qt)) = qualifier.insert(self.parameterized_qualifier(ct)) {
                        self.deprecated_in(q, qt);
                        self.ecj_name_type(c.class, ty);
                        self.lint_deprecated_name(c.class, ct.syntax());
                    } else {
                        self.ecj_name_type(c.class, ty);
                        self.lint_deprecated_type(c.class, ct.syntax());
                    }
                }
                let own_generic = !self.types().type_params(c.class).is_empty();
                if self.syms().ecj {
                    let top = ct
                        .syntax()
                        .parent()
                        .is_none_or(|p| p.kind() != merapi_syntax::SyntaxKind::CLASS_TYPE);
                    if top && let Some((link, qualifying)) = self.ecj_missing_args_link(ct) {
                        let end = link
                            .name()
                            .map_or(link.syntax().text_range().end(), |n| n.text_range().end());
                        let range = merapi_span::TextRange::new(start(ct.syntax()), end);
                        let class = match self
                            .scope
                            .resolve_type(&ast::Type::ClassType(link.clone()), &mut Vec::new())
                        {
                            Type::Class(lc) => lc.class,
                            _ => c.class,
                        };
                        let member = format!(
                            "{}.{}",
                            self.display(&qualifying),
                            crate::unused::Short(self.model()).simple(class)
                        );
                        self.error(
                            messages::IMPROPERLY_FORMED_TYPE_PARAM_MISSING,
                            Span::new(self.cx.file, range),
                            &[member],
                        );
                        return;
                    }
                } else if ct.type_arguments().is_none()
                    && own_generic
                    && self.qualifier_parameterized(ct)
                {
                    let dot = ct
                        .syntax()
                        .children_with_tokens()
                        .filter_map(|e| e.into_token())
                        .find(|t| t.kind() == merapi_syntax::SyntaxKind::DOT)
                        .map_or_else(|| start(ct.syntax()), |t| t.text_range().start());
                    let at = self.span_at(dot, ct.syntax());
                    self.error(messages::IMPROPERLY_FORMED_TYPE_PARAM_MISSING, at, &[]);
                    if check_raw {
                        self.check_raw_type(&self.types().erasure(ty), node.syntax());
                    }
                    return;
                }
                let inner_raw = ct.type_arguments().filter(|_| {
                    !self.qualified_by_type_var(ct)
                        && !(self.syms().ecj && self.ecj_missing_args_link(ct).is_some())
                        && (matches!(&c.outer, Some(Type::Class(o))
                            if o.args.is_empty()
                                && !self.types().type_params(o.class).is_empty())
                            || self.raw_qualified_inner(ct, c.class)
                            || c.outer.is_none() && self.raw_simple_inner(ct, c.class))
                });
                if let Some(args) = ct.type_arguments() {
                    let args_raw = self.syms().ecj
                        || !(is_outer
                            && self.model().class_name(c.class).as_str() == "java/lang/Class");
                    let nodes: Vec<ast::Type> = args.args().collect();
                    let params = self.types().type_params(c.class).to_vec();
                    if nodes.len() == c.args.len() && params.len() == c.args.len() {
                        let mut all_params = Vec::new();
                        let mut all_args = Vec::new();
                        let mut outer = c.outer.clone();
                        while let Some(Type::Class(o)) = outer {
                            let ps = self.types().type_params(o.class).to_vec();
                            if ps.len() == o.args.len() {
                                all_params.extend(ps);
                                all_args.extend(o.args.iter().cloned());
                            }
                            outer = o.outer.clone();
                        }
                        all_params.extend(params.iter().copied());
                        all_args.extend(c.args.iter().cloned());
                        let declared_binary =
                            crate::enter::is_binary_origin_class(self.model(), c.class);
                        let bad = if hidden_clause {
                            None
                        } else {
                            (0..params.len())
                                .find(|&i| {
                                    !self.within_bounds(
                                        &c.args[i],
                                        params[i],
                                        &all_params,
                                        &all_args,
                                        declared_binary,
                                    )
                                })
                                .or_else(|| {
                                    if !c.args.iter().any(|a| matches!(a, Type::Wildcard(_))) {
                                        return None;
                                    }
                                    let mt = self.types().mt.filter(|_| !self.syms().ecj)?;
                                    let bounds: Vec<Type> = params
                                        .iter()
                                        .map(|&v| {
                                            self.types().subst(
                                                &mt.type_var_upper(v),
                                                &all_params,
                                                &all_args,
                                            )
                                        })
                                        .collect();
                                    mt.first_erroneous_capture(ty, &bounds)
                                })
                        };
                        let shared = !self.syms().ecj
                            && bad.is_some_and(|first| match &c.args[first] {
                                Type::TypeVar(_) => true,
                                Type::Class(class) => {
                                    class.args.is_empty()
                                        && class.outer.is_none()
                                        && !self.types().is_generic(class.class)
                                }
                                _ => false,
                            });
                        let annotated = |i: usize| {
                            nodes[i]
                                .syntax()
                                .descendants()
                                .any(|n| n.kind() == merapi_syntax::SyntaxKind::ANNOTATION)
                        };
                        let bad = bad.into_iter().flat_map(|first| {
                            (0..params.len()).filter(move |&i| {
                                i == first
                                    || shared
                                        && c.args[i] == c.args[first]
                                        && !annotated(first)
                                        && !annotated(i)
                            })
                        });
                        for i in bad {
                            let (n, a) = (&nodes[i], &c.args[i]);
                            let mut at = match self.syms().ecj {
                                true => self.span_at(start(n.syntax()), n.syntax()),
                                false => self
                                    .span_at(crate::enter::javac_type_pos(n.syntax()), n.syntax()),
                            };
                            if self.syms().ecj
                                && let Some(ast::Type::ClassType(b)) = match a {
                                    Type::Wildcard(_) => {
                                        n.syntax().children().find_map(ast::Type::cast)
                                    }
                                    _ => ast::Type::cast(n.syntax().clone()),
                                }
                                && let Some(name) = b.name().filter(|_| b.qualifier().is_none())
                                && b.type_arguments().is_some()
                            {
                                let end = name.text_range().end();
                                let range = crate::unused::trimmed_range(n.syntax());
                                at = Span::new(
                                    self.cx.file,
                                    merapi_span::TextRange::new(range.start(), end),
                                );
                            }
                            let var_ty = Type::TypeVar(params[i]);
                            let mentioned = [a.clone(), var_ty.clone()];
                            let (shown, var, where_) = self.numbered(&mentioned, || {
                                (
                                    self.display(a),
                                    self.display(&var_ty),
                                    self.where_clause(&mentioned),
                                )
                            });
                            let var = if self.syms().ecj {
                                let bounds: Vec<String> = self
                                    .model()
                                    .type_var_info(params[i])
                                    .map(|info| {
                                        info.class_bound
                                            .iter()
                                            .chain(info.interface_bounds.iter())
                                            .map(|b| self.display(b))
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                let generic =
                                    crate::unused::Short(self.model()).short_class(c.class);
                                let extends = if bounds.is_empty() {
                                    String::new()
                                } else {
                                    format!(" extends {}", bounds.join(" & "))
                                };
                                format!(
                                    "<{}{}> of the type {}",
                                    self.display(&var_ty),
                                    extends,
                                    generic
                                )
                            } else {
                                var
                            };
                            self.error_where(
                                messages::NOT_WITHIN_BOUNDS,
                                at,
                                &[shown, var],
                                &where_,
                            );
                        }
                        for (n, a) in nodes.iter().zip(c.args.iter()) {
                            self.validate_type_in(n, a, args_raw, false, ecj_clause);
                        }
                    }
                } else if check_raw
                    && !(hidden_clause
                        && self.raw_qualified_inner(ct, c.class)
                        && self.types().type_params(c.class).is_empty())
                {
                    self.check_raw_type(ty, node.syntax());
                }
                if let Some(args) = inner_raw {
                    if self.syms().ecj {
                        let mut top = ct.syntax().clone();
                        while let Some(p) = top
                            .parent()
                            .filter(|p| p.kind() == merapi_syntax::SyntaxKind::CLASS_TYPE)
                        {
                            top = p;
                        }
                        let range = if top == *ct.syntax() {
                            let end = ct
                                .name()
                                .map_or(ct.syntax().text_range().end(), |n| n.text_range().end());
                            merapi_span::TextRange::new(start(ct.syntax()), end)
                        } else {
                            crate::unused::trimmed_range(&top)
                        };
                        let shown: Vec<String> = c.args.iter().map(|a| self.display(a)).collect();
                        let member = format!(
                            "{}<{}>",
                            crate::unused::Short(self.model()).raw_short(c.class),
                            shown.join(",")
                        );
                        self.error(
                            messages::IMPROPERLY_FORMED_TYPE_INNER_RAW_PARAM,
                            Span::new(self.cx.file, range),
                            &[member],
                        );
                    } else {
                        let at = self.span_at(start(args.syntax()), ct.syntax());
                        self.error(messages::IMPROPERLY_FORMED_TYPE_INNER_RAW_PARAM, at, &[]);
                    }
                }
                if let Some((q, qt)) = qualifier.unwrap_or_else(|| self.parameterized_qualifier(ct))
                {
                    let saved = std::mem::replace(&mut self.signature_types, true);
                    self.validate_type_in(&q, &qt, false, false, ecj_clause);
                    self.signature_types = saved;
                }
            }
            (ast::Type::WildcardType(w), Type::Wildcard(wt)) => {
                if let (
                    Some(b),
                    merapi_model::Wildcard::Extends(t) | merapi_model::Wildcard::Super(t),
                ) = (w.bound(), &**wt)
                {
                    self.validate_type_in(&b, t, true, is_outer, ecj_clause);
                }
            }
            _ => {}
        }
    }

    fn erroneous_type_arg(&self, t: &Type) -> bool {
        match t {
            Type::Wildcard(w) => match &**w {
                merapi_model::Wildcard::Extends(b) | merapi_model::Wildcard::Super(b) => {
                    self.erroneous_type_arg(b)
                }
                merapi_model::Wildcard::Unbounded => false,
            },
            _ => crate::enter::is_erroneous_type(self.model(), t),
        }
    }

    fn raw_simple_inner(&self, ct: &ast::ClassType, class: ClassId) -> bool {
        use merapi_model::Nesting;
        let model = self.model();
        if self.syms().ecj
            || ct.qualifier().is_some()
            || !self.cx.sources.has_outer_instance(model, class)
        {
            return false;
        }
        let Ok(Nesting::Member { outer }) = model.complete(class).map(|i| i.nesting) else {
            return false;
        };
        let Some(mt) = self
            .types()
            .mt
            .filter(|_| !self.types().type_params(outer).is_empty())
        else {
            return false;
        };
        let mut current = self.cx.class;
        for _ in 0..64 {
            let this = crate::generics::TypeOps::this_type(self.types(), current);
            if let Some(found) = mt.as_super(&this, outer) {
                return mt.is_raw(&found);
            }
            current = match model.complete(current).map(|i| i.nesting) {
                Ok(Nesting::Member { outer }) => outer,
                Ok(Nesting::Local { enclosing } | Nesting::Anonymous { enclosing }) => enclosing,
                _ => return true,
            };
        }
        false
    }

    fn ecj_superclass(&self, t: &Type) -> Option<Type> {
        let object = || self.syms().object_type();
        let class = |t: &Type| !t.class_id().is_some_and(|c| self.types().is_interface(c));
        match t {
            Type::TypeVar(v) => {
                let first = self.types().type_var_bounds(*v).first().cloned();
                Some(first.filter(class).unwrap_or_else(object))
            }
            Type::Class(c) if c.class == self.syms().object => None,
            Type::Class(c) if self.types().is_interface(c.class) => Some(object()),
            Type::Class(_) => self.types().mt.and_then(|mt| mt.supertype(t)),
            _ => None,
        }
    }

    fn ecj_distinct_bound(&self, upper: &Type, bound: &Type) -> bool {
        let (Some(mt), Type::Class(b)) = (self.types().mt, bound) else {
            return false;
        };
        let distinct = |a: &Type, b: &Type| self.ecj_distinct_types(a, b);
        if let Some(found) = mt.as_super(upper, b.class) {
            return distinct(bound, &found);
        }
        match upper {
            Type::Class(u) if !self.types().is_interface(u.class) => {
                let found = mt.as_super(bound, u.class);
                found.is_some_and(|found| distinct(&found, upper))
            }
            _ => false,
        }
    }

    pub(crate) fn is_enum_class(&self, class: ClassId) -> bool {
        let info = self.model().complete(class);
        info.is_ok_and(|i| i.flags.contains(merapi_model::Flags::ENUM))
    }

    fn ecj_variable_bound(&self, upper: &merapi_model::ClassType, bound: &Type) -> bool {
        let types = self.types();
        let mut next = Some(bound.clone());
        while let Some(t) = next {
            if t.class_id() == Some(upper.class) {
                let upper = Type::Class(std::sync::Arc::new(upper.clone()));
                return !self.ecj_distinct_types(&t, &upper);
            }
            next = self.ecj_superclass(&t);
        }
        let superclass = self.ecj_superclass(bound);
        let object = self.syms().object;
        if superclass
            .is_some_and(|s| s.class_id() != Some(object) && !matches!(s, Type::TypeVar(_)))
        {
            return false;
        }
        let Type::TypeVar(v) = bound else {
            return false;
        };
        self.is_enum_class(upper.class)
            || types.type_var_bounds(*v).first().is_some_and(|b| {
                b.class_id() != Some(object)
                    && types
                        .erasure(b)
                        .class_id()
                        .is_some_and(|c| types.is_subclass(c, upper.class))
            })
    }

    fn ecj_class_bound(&self, var: &Type, bound: &merapi_model::ClassType) -> bool {
        let mut next = self.ecj_superclass(var);
        while let Some(t) = next {
            if t.class_id() == Some(bound.class) {
                let bound = Type::Class(std::sync::Arc::new(bound.clone()));
                return !self.ecj_distinct_types(&bound, &t);
            }
            next = self.ecj_superclass(&t);
        }
        let relevant =
            |t: &Type| t.class_id() != Some(self.syms().object) && !matches!(t, Type::TypeVar(_));
        self.is_enum_class(bound.class) && !self.ecj_superclass(var).is_some_and(|s| relevant(&s))
    }

    fn ecj_within_wildcard(
        &self,
        arg: &Type,
        bound: &merapi_model::Wildcard,
        owner: merapi_model::TypeVarId,
    ) -> bool {
        use merapi_model::Wildcard;
        let types = self.types();
        let object = self.syms().object;
        let is_object = |t: &Type| t.class_id() == Some(object);
        let bound = match bound {
            Wildcard::Extends(b) if is_object(b) => &Wildcard::Unbounded,
            _ => bound,
        };
        let fits = |t: &Type| match bound {
            Wildcard::Unbounded => true,
            Wildcard::Extends(b) | Wildcard::Super(b) => {
                types.is_subtype_unchecked(t, b) != crate::generics::Conversion::No
            }
        };
        let arg = match arg {
            Type::Error => return true,
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => return true,
                Wildcard::Super(u) => {
                    let open = matches!(u, Type::TypeVar(_))
                        && self.ecj_superclass(u).is_none_or(|s| is_object(&s));
                    return open || fits(u);
                }
                Wildcard::Extends(u) => u,
            },
            other => return fits(other),
        };
        if arg.class_id().is_some_and(|c| types.is_interface(c)) {
            return true;
        }
        if matches!(arg, Type::Array(_)) {
            return fits(arg);
        }
        let mut next = match bound {
            Wildcard::Extends(b @ (Type::Class(_) | Type::TypeVar(_)))
                if !b.class_id().is_some_and(|c| types.is_interface(c)) =>
            {
                Some(b.clone())
            }
            _ => self.ecj_superclass(&Type::TypeVar(owner)),
        };
        while let Some(t) = next {
            let same = match (&t, arg) {
                (Type::Class(a), Type::Class(b)) => a.class == b.class,
                (a, b) => a == b,
            };
            if same {
                return !self.ecj_distinct_types(&t, arg);
            }
            next = self.ecj_superclass(&t);
        }
        let Type::TypeVar(v) = arg else {
            return false;
        };
        let superclass = self.ecj_superclass(arg);
        if superclass.is_some_and(|s| !is_object(&s) && !matches!(s, Type::TypeVar(_))) {
            return false;
        }
        let erased = match bound {
            Wildcard::Extends(b) => types.erasure(b),
            _ => types.erasure(&Type::TypeVar(owner)),
        };
        is_object(&erased)
            || types
                .type_var_bounds(*v)
                .first()
                .is_some_and(|b| !is_object(b) && types.is_subtype(&types.erasure(b), &erased))
    }

    fn relevant_class(&self, t: &Type) -> bool {
        match t {
            Type::TypeVar(v) => self
                .types()
                .type_var_bounds(*v)
                .iter()
                .any(|b| self.relevant_class(b)),
            Type::Class(c) => c.class != self.syms().object && !self.types().is_interface(c.class),
            Type::Array(_) => true,
            _ => false,
        }
    }

    fn within_bounds(
        &self,
        arg: &Type,
        var: merapi_model::TypeVarId,
        params: &[merapi_model::TypeVarId],
        args: &[Type],
        declared_binary: bool,
    ) -> bool {
        if !self.syms().ecj && self.erroneous_type_arg(arg) {
            return true;
        }
        if self.syms().ecj
            && let Type::Wildcard(w) = arg
            && matches!(&**w, merapi_model::Wildcard::Extends(Type::TypeVar(v)) if *v == var)
        {
            return true;
        }
        let types = self.types();
        let bounds = types.type_var_bounds(var);
        let single = bounds.len() == 1;
        let formal_types: Vec<Type> = params.iter().map(|&v| Type::TypeVar(v)).collect();
        if !self.syms().ecj
            && let (Type::Wildcard(w), Some(mt)) = (arg, types.mt)
        {
            let bound = types.subst(&mt.type_var_upper(var), params, args);
            if crate::enter::is_erroneous_type(self.model(), &bound)
                || single
                    && mt.declared_bound_source_erroneous(
                        &bounds[0],
                        &formal_types,
                        args,
                        declared_binary,
                    )
            {
                return true;
            }
            return match &**w {
                merapi_model::Wildcard::Unbounded => true,
                merapi_model::Wildcard::Extends(u) => {
                    let u = mt.wild_upper_bound(u);
                    let at = |t: &Type| formal_types.iter().position(|f| f == t);
                    let known = at(&bounds[0]) < at(&Type::TypeVar(var)) && {
                        let lower = mt.wild_lower_bound(&bound);
                        !matches!(lower, Type::TypeVar(_)) && !self.relevant_class(&lower)
                            || matches!((&u, &lower), (Type::Array(_), Type::Array(_)))
                                && mt.is_castable(&u, &lower, &mut merapi_types::Warner::new())
                            || mt.is_subtype(&u, &lower)
                            || mt.is_subtype(&lower, &u)
                    };
                    !(is_super_wildcard(&bound)
                        && !known
                        && (matches!(u, Type::TypeVar(_)) || self.relevant_class(&u)))
                        && mt.is_castable(&bound, &u, &mut merapi_types::Warner::new())
                }
                merapi_model::Wildcard::Super(l) => {
                    !mt.not_soft_subtype(&mt.wild_lower_bound(l), &bound)
                }
            };
        }
        let owners = self.syms().ecj.then(|| {
            if !args.iter().any(|a| matches!(a, Type::Wildcard(_))) {
                return Vec::new();
            }
            let wildcards = params
                .iter()
                .zip(args)
                .filter(|(_, a)| matches!(a, Type::Wildcard(_)));
            wildcards
                .flat_map(|(&v, _)| types.type_var_bounds(v).to_vec())
                .collect::<Vec<_>>()
        });
        let saved = self.ecj_wildcard_owners.replace(owners);
        let within = bounds.iter().all(|b| {
            let bound = types.subst(b, params, args);
            if self.syms().ecj
                && let (Type::TypeVar(owner), Type::Wildcard(w)) = (b, &bound)
            {
                return self.ecj_within_wildcard(arg, w, *owner);
            }
            if single
                && !self.syms().ecj
                && types.mt.is_some_and(|mt| {
                    mt.declared_bound_source_erroneous(b, &formal_types, args, declared_binary)
                })
            {
                return true;
            }
            match arg {
                Type::Wildcard(w) => match &**w {
                    merapi_model::Wildcard::Extends(u) => {
                        let interface =
                            |t: &Type| t.class_id().is_some_and(|c| types.is_interface(c));
                        if self.syms().ecj && self.ecj_distinct_bound(u, &bound) {
                            return false;
                        }
                        if self.syms().ecj
                            && let (Type::TypeVar(_), Type::TypeVar(_)) = (u, &bound)
                        {
                            return types.is_subtype(u, &bound) || types.is_subtype(&bound, u);
                        }
                        if self.syms().ecj
                            && let (Type::Class(c), Type::TypeVar(_)) = (u, &bound)
                            && !interface(u)
                        {
                            return self.ecj_variable_bound(c, &bound);
                        }
                        if self.syms().ecj
                            && matches!(u, Type::TypeVar(_))
                            && let Type::Class(b) = &bound
                            && b.class != self.syms().object
                            && !interface(&bound)
                        {
                            return self.ecj_class_bound(u, b);
                        }
                        self.syms().ecj && interface(u) && !interface(&bound)
                            || self.syms().ecj
                                && matches!(b, Type::TypeVar(_))
                                && interface(&bound)
                                && !matches!(u, Type::Array(_))
                            || types.is_castable(u, &types.erasure(&bound))
                    }
                    merapi_model::Wildcard::Super(u) if self.syms().ecj => {
                        let open = matches!(u, Type::TypeVar(_))
                            && self
                                .ecj_superclass(u)
                                .is_none_or(|s| s.class_id() == Some(self.syms().object));
                        let nested = |t: &Type| {
                            matches!(t, Type::Wildcard(w)
                            if matches!(&**w, merapi_model::Wildcard::Super(b)
                                if formal_types.iter().position(|f| f == b).is_some_and(
                                    |i| matches!(args[i], Type::Wildcard(_)),
                                )))
                        };
                        if !open && matches!(b, Type::Class(c) if c.args.iter().any(nested)) {
                            return false;
                        }
                        if !open && !self.ecj_nested_arguments_fit(u, &bound) {
                            return false;
                        }
                        open || crate::enter::is_erroneous_type(self.model(), &bound)
                            || types.mt.is_none_or(|mt| match &bound {
                                Type::Wildcard(b) => match &**b {
                                    merapi_model::Wildcard::Extends(b)
                                    | merapi_model::Wildcard::Super(b) => mt.is_subtype(u, b),
                                    _ => true,
                                },
                                bound => {
                                    let open = matches!(bound, Type::Class(c)
                                        if c.args.iter().all(|a| matches!(a, Type::Wildcard(w)
                                            if matches!(**w, merapi_model::Wildcard::Unbounded))));
                                    mt.is_subtype(u, bound)
                                        || open
                                            && types.is_subtype_unchecked(u, bound)
                                                != crate::generics::Conversion::No
                                }
                            })
                    }
                    _ => true,
                },
                Type::Error => true,
                other => {
                    types.is_subtype(other, &bound)
                        && (!self.syms().ecj || self.ecj_nested_arguments_fit(other, &bound))
                }
            }
        });
        self.ecj_wildcard_owners.replace(saved);
        within
    }
}

fn is_super_wildcard(t: &Type) -> bool {
    matches!(t, Type::Wildcard(w) if matches!(&**w, merapi_model::Wildcard::Super(_)))
}

fn settled_raw_type(class: String, at: Span) -> Diagnostic {
    let mut args = vec![String::new(); 4];
    args.push(class);
    let mut d = Diagnostic::warning(crate::ecj_messages::UNSAFE_RAW_METHOD).at(at);
    d.args = args;
    d
}

pub(crate) fn ecj_inherited_raw_types(
    cx: &crate::attr::ClassCx<'_>,
    local: bool,
    start: merapi_span::TextSize,
) -> Vec<Diagnostic> {
    let model = cx.model;
    let mut out = Vec::new();
    let mut raw = false;
    let mut seen = Vec::new();
    let mut superclass = cx.info.superclass.clone();
    while let Some(Type::Class(class)) = superclass {
        if seen.contains(&class.class) {
            break;
        }
        seen.push(class.class);
        let Ok(info) = model.complete(class.class) else {
            break;
        };
        raw |= class.args.is_empty() && !info.type_params.is_empty();
        if raw && crate::generics::raw_members_name_a_variable(model, class.class, None) {
            let start = if local { start } else { 0.into() };
            let at = Span::new(cx.file, merapi_span::TextRange::empty(start));
            let name = model.class_name(class.class).to_string();
            out.push(settled_raw_type(name, at));
        }
        superclass = info.superclass.clone();
    }
    out
}
