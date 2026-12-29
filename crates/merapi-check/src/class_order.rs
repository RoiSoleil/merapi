use merapi_model::{Model, Type, TypeVarId};
use merapi_span::{FileId, Symbol, TextRange};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};
use rustc_hash::FxHashMap;

use crate::enter::{Place, Sources};

pub type Names = FxHashMap<Symbol, Symbol>;
pub(crate) type Calls = FxHashMap<(FileId, TextRange), Call>;

#[derive(Clone, Default)]
pub(crate) struct Call {
    pub generic: bool,
    pub returned: Vec<TypeVarId>,
    pub parameters: Vec<Parameter>,
}

#[derive(Clone, Default)]
pub(crate) struct Parameter {
    pub variables: Vec<TypeVarId>,
    pub own: Vec<TypeVarId>,
    pub inputs: Vec<TypeVarId>,
    pub outputs: Option<Vec<TypeVarId>>,
}

impl Call {
    pub fn parameter(&self, index: usize) -> Option<&Parameter> {
        self.parameters
            .get(index)
            .or_else(|| self.parameters.last())
    }
}

impl Parameter {
    pub fn linked(&self, argument: &SyntaxNode) -> Vec<TypeVarId> {
        let lambda = match argument.kind() {
            PAREN_EXPR | CONDITIONAL_EXPR => argument.children().any(|c| c.kind() == LAMBDA_EXPR),
            kind => kind == LAMBDA_EXPR,
        };
        let outputs = self.outputs.as_ref().filter(|_| lambda);
        outputs.unwrap_or(&self.variables).clone()
    }

    pub fn stuck_on(&self, argument: &SyntaxNode) -> &[TypeVarId] {
        match argument.kind() {
            LAMBDA_EXPR if !self.own.is_empty() => &self.own,
            LAMBDA_EXPR => {
                let implicit = ast::LambdaExpr::cast(argument.clone())
                    .is_some_and(|l| !l.parameters().is_empty() && !l.has_explicit_types());
                if implicit { &self.inputs } else { &[] }
            }
            PAREN_EXPR | CONDITIONAL_EXPR => {
                let conditional = usize::from(argument.kind() == CONDITIONAL_EXPR);
                let mut results = argument.children().skip(conditional);
                results
                    .find_map(|result| {
                        let stuck = self.stuck_on(&result);
                        (!stuck.is_empty()).then_some(stuck)
                    })
                    .unwrap_or_default()
            }
            _ => &[],
        }
    }
}

pub(crate) enum Listener {
    Class {
        body: SyntaxNode,
        arguments: Vec<SyntaxNode>,
        place: Place,
        early: bool,
    },
    Context(usize),
}

pub(crate) struct Stuck {
    pub argument: SyntaxNode,
    pub variables: Vec<TypeVarId>,
    pub formal: Vec<TypeVarId>,
    pub place: Place,
    pub early: bool,
}

#[derive(Default)]
pub(crate) struct Context {
    pub listeners: Vec<(Vec<TypeVarId>, Listener)>,
    pub stuck: Vec<Stuck>,
    pub links: Vec<(Vec<TypeVarId>, Vec<TypeVarId>)>,
}

impl Context {
    pub fn solve(&self, solved: &mut Vec<TypeVarId>) {
        let mut before = None;
        while before != Some(solved.len()) {
            before = Some(solved.len());
            for (one, other) in &self.links {
                for (from, to) in [(one, other), (other, one)] {
                    if from.iter().any(|v| solved.contains(v)) {
                        let new = to.iter().filter(|v| !solved.contains(v));
                        solved.extend(new.copied().collect::<Vec<_>>());
                    }
                }
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Order {
    pub calls: FxHashMap<TextRange, Call>,
    pub contexts: Vec<Context>,
    pub results: [Option<usize>; 2],
    pub formal: Vec<TypeVarId>,
    pub repeated: bool,
}

impl crate::attr::Attr<'_, '_> {
    pub(crate) fn record_call(
        &self,
        node: &SyntaxNode,
        cand: &crate::resolve::Cand,
        diamond: bool,
        explicit: bool,
    ) {
        let sources = self.cx.sources;
        if self.syms().ecj || !sources.files[self.cx.scope.file_index].deferred_classes {
            return;
        }
        let model = self.model();
        let Some(method) = cand.method.and_then(|m| Some((m, model.method(m)?))) else {
            return;
        };
        let (id, info) = method;
        let mut variables = info.type_params.to_vec();
        if diamond && let Ok(class) = model.complete(id.class) {
            variables.extend(class.type_params.iter().copied());
        }
        let generic = !variables.is_empty() && !explicit;
        let mentioned = |t: &Type| -> Vec<TypeVarId> {
            let mentions = |v: &TypeVarId| crate::generics::mentions(t, std::slice::from_ref(v));
            variables.iter().copied().filter(mentions).collect()
        };
        let parameter = |t: &Type| {
            let own = match t {
                Type::TypeVar(v) if variables.contains(v) => vec![*v],
                _ => Vec::new(),
            };
            let descriptor = self
                .types()
                .mt
                .filter(|_| matches!(t, Type::Class(_)))
                .and_then(|mt| mt.find_descriptor_type(t).ok());
            let mut inputs = Vec::new();
            for input in descriptor.iter().flat_map(|d| d.params.iter()) {
                inputs.extend(mentioned(input));
            }
            Parameter {
                variables: mentioned(t),
                own,
                inputs,
                outputs: descriptor.map(|d| mentioned(&d.ret)),
            }
        };
        let last = info.params.len().wrapping_sub(1);
        let element = |(i, t): (usize, &Type)| match t {
            Type::Array(e) if info.is_varargs() && i == last => parameter(e),
            t => parameter(t),
        };
        let call = match generic {
            true => Call {
                generic,
                returned: match diamond {
                    true => variables.clone(),
                    false => mentioned(&info.ret),
                },
                parameters: info.params.iter().enumerate().map(element).collect(),
            },
            false => Call::default(),
        };
        let key = (self.cx.file, node.text_range());
        sources.resolved_calls.lock().insert(key, call);
    }
}

pub fn renamed_text(text: &str, names: &Names) -> Option<String> {
    if !text.contains('$') {
        return None;
    }
    let known = |name: &str| names.get(&Symbol::intern(name));
    if let Some(name) = known(text) {
        return Some(name.as_str().to_string());
    }
    if !text.contains(';') {
        return None;
    }
    let mut out = String::new();
    let mut copied = 0;
    let mut at = 0;
    while let Some(kind) = text.as_bytes().get(at) {
        at += 1;
        if !matches!(kind, b'L' | b'T' | b'.') {
            continue;
        }
        let Some(length) = text[at..].find([';', '<', '.', ':']) else {
            break;
        };
        let end = at + length;
        if *kind == b'L'
            && let Some(name) = known(&text[at..end])
        {
            out.push_str(&text[copied..at]);
            out.push_str(name.as_str());
            copied = end;
        }
        at = end;
    }
    (copied > 0).then(|| out + &text[copied..])
}

pub fn final_names(model: &Model, sources: &Sources) -> FxHashMap<FileId, Names> {
    let mut names = FxHashMap::default();
    let calls = std::mem::take(&mut *sources.resolved_calls.lock());
    if !calls.values().any(|call| call.generic) {
        return names;
    }
    let mut by_file: FxHashMap<FileId, FxHashMap<TextRange, Call>> = FxHashMap::default();
    for ((file, range), call) in calls {
        by_file.entry(file).or_default().insert(range, call);
    }
    for (index, file) in sources.files.iter().enumerate() {
        if let Some(calls) = by_file.remove(&file.file) {
            let renamed = sources.renumber(model, index, calls);
            if !renamed.is_empty() {
                names.insert(file.file, renamed);
            }
        }
    }
    names
}
