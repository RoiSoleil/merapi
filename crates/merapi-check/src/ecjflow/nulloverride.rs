use merapi_diag::Diagnostic;
use merapi_model::{ClassId, Flags, MethodId, TypeVarId};
use merapi_span::{FileId, Span, TextRange};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::SyntaxNode;

use super::nullbounds::{annotation_tag, type_location};
use super::nulls::{self, MASK, MethodNulls, Mode, NKind, NONNULL, NType, NULLABLE, Nulls};
use crate::ecj_messages as em;
use crate::enter::Sources;
use crate::ir::{ClassUnit, MethodKind};

struct Param {
    name: String,
    type_range: TextRange,
    anno_start: Option<merapi_span::TextSize>,
}

struct Decl {
    ret: Option<TextRange>,
    nullable_start: Option<merapi_span::TextSize>,
    params: Vec<Param>,
}

struct Verifier<'a, 'b> {
    n: &'b Nulls<'a>,
    mt: &'b merapi_types::Types<'a>,
    file: FileId,
    out: Vec<Diagnostic>,
}

fn is_type(kind: merapi_syntax::SyntaxKind) -> bool {
    matches!(
        kind,
        CLASS_TYPE | WILDCARD_TYPE | ARRAY_TYPE | PRIMITIVE_TYPE | VOID_TYPE
    )
}

pub(super) fn check_unit(
    n: &Nulls<'_>,
    sources: &Sources,
    mt: &merapi_types::Types<'_>,
    unit: &ClassUnit,
) -> Vec<Diagnostic> {
    let Some(index) = sources.class_index(unit.class) else {
        return Vec::new();
    };
    let Some(node) = sources.class_node(index) else {
        return Vec::new();
    };
    let file_index = sources.classes()[index].file;
    let root = node.ancestors().last().unwrap_or_else(|| node.clone());
    let mut v = Verifier {
        n,
        mt,
        file: unit.file,
        out: Vec::new(),
    };
    for mu in &unit.methods {
        if !matches!(mu.kind, MethodKind::Method) || mu.flags.contains(Flags::STATIC) {
            continue;
        }
        if mu.flags.intersects(Flags::SYNTHETIC | Flags::BRIDGE) {
            continue;
        }
        let Some(decl) = root
            .token_at_offset(mu.pos)
            .right_biased()
            .and_then(|t| t.parent())
            .filter(|p| p.kind() == METHOD_DECL)
        else {
            continue;
        };
        let decl = method_decl(n, sources, file_index, &decl);
        v.check_method(unit.class, mu.name, mu.descriptor, &decl);
    }
    v.out
}

fn method_decl(n: &Nulls<'_>, sources: &Sources, file_index: usize, node: &SyntaxNode) -> Decl {
    let ret = node
        .children()
        .find(|c| is_type(c.kind()))
        .map(|t| type_location(&t));
    let nullable_start = node
        .children()
        .find(|c| c.kind() == MODIFIERS)
        .and_then(|m| first_null_annotation(n, sources, file_index, &m, NULLABLE));
    let mut params = Vec::new();
    if let Some(list) = node.children().find(|c| c.kind() == PARAMETER_LIST) {
        for p in list.children().filter(|c| c.kind() == PARAMETER) {
            if p.children_with_tokens().any(|e| e.kind() == THIS_KW) {
                continue;
            }
            let Some(name) = p
                .children_with_tokens()
                .filter_map(|e| e.into_token())
                .filter(|t| t.kind() == IDENT)
                .last()
            else {
                continue;
            };
            let Some(ty) = p.children().find(|c| is_type(c.kind())) else {
                continue;
            };
            let mut range = type_location(&ty);
            if let Some(e) = p
                .children_with_tokens()
                .filter_map(|e| e.into_token())
                .find(|t| t.kind() == ELLIPSIS)
            {
                range = TextRange::new(range.start(), e.text_range().end());
            }
            let anno_start = p
                .children()
                .find(|c| c.kind() == MODIFIERS)
                .and_then(|m| first_null_annotation(n, sources, file_index, &m, MASK));
            params.push(Param {
                name: name.text().to_string(),
                type_range: range,
                anno_start,
            });
        }
    }
    Decl {
        ret,
        nullable_start,
        params,
    }
}

fn first_null_annotation(
    n: &Nulls<'_>,
    sources: &Sources,
    file_index: usize,
    modifiers: &SyntaxNode,
    bits: u8,
) -> Option<merapi_span::TextSize> {
    modifiers
        .children()
        .filter(|c| c.kind() == ANNOTATION)
        .find(|a| annotation_tag(n, sources, file_index, a).is_some_and(|(tag, _)| tag & bits != 0))
        .map(|a| a.text_range().start())
}

impl Verifier<'_, '_> {
    fn overridden(
        &self,
        c: ClassId,
        id: MethodId,
        name: &str,
        len: usize,
    ) -> Vec<(ClassId, usize)> {
        let mut out = Vec::new();
        let mut seen = Vec::new();
        self.find_all(c, c, id, name, len, &mut seen, &mut out);
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn find_all(
        &self,
        origin: ClassId,
        current: ClassId,
        id: MethodId,
        name: &str,
        len: usize,
        seen: &mut Vec<ClassId>,
        out: &mut Vec<(ClassId, usize)>,
    ) {
        let object = self.n.model.object_class();
        if current == object {
            return;
        }
        let Ok(info) = self.n.model.complete(current) else {
            return;
        };
        let superclass = match &info.superclass {
            Some(merapi_model::Type::Class(ct)) => Some(ct.class),
            None if info.flags.contains(Flags::INTERFACE) => Some(object),
            _ => None,
        };
        let Some(superclass) = superclass else {
            return;
        };
        self.collect(origin, superclass, id, name, len, seen, out);
        for t in info.interfaces.iter() {
            if let merapi_model::Type::Class(ct) = t
                && !seen.contains(&ct.class)
            {
                seen.push(ct.class);
                self.collect(origin, ct.class, id, name, len, seen, out);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn collect(
        &self,
        origin: ClassId,
        sup: ClassId,
        id: MethodId,
        name: &str,
        len: usize,
        seen: &mut Vec<ClassId>,
        out: &mut Vec<(ClassId, usize)>,
    ) {
        let Ok(info) = self.n.model.complete(sup) else {
            return;
        };
        let mut added = false;
        for (i, m) in info.methods.iter().enumerate() {
            if m.name.as_str() != name
                || m.params.len() != len
                || m.flags.contains(Flags::STATIC)
                || m.is_constructor()
            {
                continue;
            }
            let other = MethodId {
                class: sup,
                index: i as u32,
            };
            if self.mt.overrides(id, other, origin, false) {
                out.push((sup, i));
                added = true;
            }
        }
        if !added {
            self.find_all(origin, sup, id, name, len, seen, out);
        }
    }

    fn declared(&self, c: ClassId) -> NType {
        NType::plain(NKind::Class {
            class: c,
            args: self
                .n
                .class_params(c)
                .into_iter()
                .map(|v| NType::plain(NKind::Var(v)))
                .collect(),
            outer: None,
        })
    }

    fn nullness(&self, nt: &NType) -> u8 {
        let tag = nt.tag & MASK;
        if tag != 0 {
            return tag;
        }
        match nt.kind {
            NKind::Var(v) if self.n.type_use => self.n.var_tag(v) & NONNULL,
            _ => 0,
        }
    }

    fn check_method(
        &mut self,
        c: ClassId,
        name: merapi_span::Symbol,
        desc: merapi_span::Symbol,
        decl: &Decl,
    ) {
        let n = self.n;
        let Ok(ids) = n.model.methods_named(c, name.as_str()) else {
            return;
        };
        let Some(id) = ids
            .into_iter()
            .find(|id| id.class == c && n.model.method(*id).is_some_and(|m| m.descriptor == desc))
        else {
            return;
        };
        let Some(info) = n.model.method(id) else {
            return;
        };
        let len = info.params.len();
        let supers = self.overridden(c, id, name.as_str(), len);
        if supers.is_empty() {
            return;
        }
        let (Some(explicit), Some(effective)) =
            (n.method_explicit(c, name, desc), n.method(c, name, desc))
        else {
            return;
        };
        let bits = n.method_default(c, name, desc);
        let defaults = bits != nulls::UNSPECIFIED;
        let ret_default = defaults && bits & nulls::LOC_RETURN != 0;
        let param_defaults: Vec<bool> = (0..len)
            .map(|i| {
                let b = n.param_default(c, name, desc, i);
                b != nulls::UNSPECIFIED && b & nulls::LOC_PARAMETER != 0
            })
            .collect();
        let type_params = info.type_params.to_vec();
        for (sup, index) in supers.into_iter().rev() {
            self.check_against(
                c,
                &explicit,
                &effective,
                ret_default,
                &param_defaults,
                &type_params,
                sup,
                index,
                decl,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn check_against(
        &mut self,
        c: ClassId,
        explicit: &MethodNulls,
        effective: &MethodNulls,
        ret_default: bool,
        param_defaults: &[bool],
        type_params: &[TypeVarId],
        sup: ClassId,
        index: usize,
        decl: &Decl,
    ) {
        let n = self.n;
        let Ok(sinfo) = n.model.complete(sup) else {
            return;
        };
        let Some(sm) = sinfo.methods.get(index) else {
            return;
        };
        let Some(inherited) = n.method(sup, sm.name, sm.descriptor) else {
            return;
        };
        let sup_nt = n.as_super(&self.declared(c), sup).unwrap_or_else(|| {
            NType::plain(NKind::Class {
                class: sup,
                args: Vec::new(),
                outer: None,
            })
        });
        let mut map: Vec<(TypeVarId, NType)> = match &sup_nt.kind {
            NKind::Class { args, .. } if args.len() == sinfo.type_params.len() => sinfo
                .type_params
                .iter()
                .copied()
                .zip(args.iter().cloned())
                .collect(),
            _ => Vec::new(),
        };
        if sm.type_params.len() == type_params.len() {
            for (a, b) in sm.type_params.iter().zip(type_params) {
                map.push((*a, n.from_type(&merapi_model::Type::TypeVar(*b))));
            }
        }
        let inh_ret = n.subst(&inherited.ret, &map);
        let inh_params: Vec<NType> = inherited.params.iter().map(|p| n.subst(p, &map)).collect();
        let declaring = n.render_plain(&sup_nt, true);
        let type_use = n.type_use;
        let reach = |a: TypeVarId, b: TypeVarId| n.var_reaches(a, b);
        'ret: {
            if !effective.ret.is_reference() {
                break 'ret;
            }
            let Some(ret_range) = decl.ret else {
                break 'ret;
            };
            let inh_bits = if type_use {
                self.nullness(&inh_ret)
            } else {
                inherited.decl_tag & MASK
            };
            let mut cur_bits = if type_use {
                self.nullness(&explicit.ret)
            } else {
                explicit.decl_tag & MASK
            };
            if cur_bits == 0 && ret_default && (!type_use || effective.ret.accepts_default()) {
                cur_bits = NONNULL;
            }
            let mismatch = (inh_bits & NONNULL != 0 && cur_bits != NONNULL)
                || (type_use
                    && nulls::analyse(
                        &inh_ret,
                        &effective.ret,
                        0,
                        Mode::OverrideReturn,
                        false,
                        &reach,
                        &[],
                    )
                    .is_any_mismatch());
            if mismatch {
                let start = decl.nullable_start.unwrap_or(ret_range.start());
                let sig = format!(
                    "{declaring}.{}",
                    self.method_name(sm.name.as_str(), &inh_params, sm.is_varargs())
                );
                let free =
                    type_use && matches!(inh_ret.kind, NKind::Var(_)) && inh_ret.tag & MASK == 0;
                let (key, shown) = if free {
                    (
                        em::ILLEGAL_RETURN_NULLITY_REDEFINITION_FREE_TYPE_VARIABLE,
                        n.render_plain(&inh_ret, true),
                    )
                } else if type_use {
                    (
                        em::ILLEGAL_RETURN_NULLITY_REDEFINITION,
                        n.render(&inh_ret, true),
                    )
                } else {
                    (
                        em::ILLEGAL_RETURN_NULLITY_REDEFINITION,
                        format!("@{} {}", n.nonnull_name, n.render_plain(&inh_ret, true)),
                    )
                };
                self.report(
                    key,
                    TextRange::new(start, ret_range.end()),
                    vec![sig, shown],
                );
                if type_use && !(inh_bits & NONNULL != 0 && cur_bits != NONNULL) {
                    return;
                }
            }
        }
        for (i, param) in decl.params.iter().enumerate() {
            let (Some(cur_eff), Some(inh)) = (effective.params.get(i), inh_params.get(i)) else {
                continue;
            };
            if !cur_eff.is_reference() {
                continue;
            }
            let inh_nn = if type_use {
                self.nullness(inh)
            } else {
                inherited.param_decl_tags.get(i).copied().unwrap_or(0) & MASK
            };
            let mut cur_nn = if type_use {
                explicit.params.get(i).map_or(0, |p| self.nullness(p))
            } else {
                explicit.param_decl_tags.get(i).copied().unwrap_or(0) & MASK
            };
            if cur_nn == 0
                && param_defaults.get(i).copied().unwrap_or(false)
                && (!type_use || cur_eff.accepts_default())
            {
                cur_nn = NONNULL;
            }
            if inh_nn != NONNULL && cur_nn == NONNULL {
                let start = param.anno_start.unwrap_or(param.type_range.start());
                let range = TextRange::new(start, param.type_range.end());
                if inh_nn == 0 {
                    self.report(
                        em::ILLEGAL_DEFINITION_TO_NON_NULL_PARAMETER,
                        range,
                        vec![param.name.clone(), declaring.clone()],
                    );
                } else {
                    self.report(
                        em::ILLEGAL_REDEFINITION_TO_NON_NULL_PARAMETER,
                        range,
                        vec![
                            param.name.clone(),
                            declaring.clone(),
                            n.nullable_name.clone(),
                        ],
                    );
                }
                continue;
            }
            if cur_nn == 0 {
                if inh_nn == NULLABLE {
                    self.report(
                        em::PARAMETER_LACKING_NULLABLE_ANNOTATION,
                        param.type_range,
                        vec![declaring.clone(), n.nullable_name.clone()],
                    );
                    continue;
                }
                if inh_nn == NONNULL {
                    self.report(
                        em::PARAMETER_LACKING_NON_NULL_ANNOTATION,
                        param.type_range,
                        vec![declaring.clone(), n.nonnull_name.clone()],
                    );
                    continue;
                }
            }
            if type_use
                && nulls::analyse(cur_eff, inh, 0, Mode::Override, false, &reach, &[])
                    .is_any_mismatch()
            {
                let start = param.anno_start.unwrap_or(param.type_range.start());
                self.report(
                    em::ILLEGAL_PARAMETER_NULLITY_REDEFINITION,
                    TextRange::new(start, param.type_range.end()),
                    vec![param.name.clone(), declaring.clone(), n.render(inh, true)],
                );
            }
        }
    }

    fn method_name(&self, name: &str, params: &[NType], varargs: bool) -> String {
        let last = params.len().saturating_sub(1);
        let ps: Vec<String> = params
            .iter()
            .enumerate()
            .map(|(i, p)| match &p.kind {
                NKind::Array(e) if varargs && i == last => {
                    format!("{}...", self.n.render_plain(e, true))
                }
                _ => self.n.render_plain(p, true),
            })
            .collect();
        format!("{name}({})", ps.join(", "))
    }

    fn report(&mut self, key: merapi_diag::MessageKey, range: TextRange, args: Vec<String>) {
        let mut d = Diagnostic::warning(key).at(Span::new(self.file, range));
        d.args = args;
        self.out.push(d);
    }
}
