use std::collections::VecDeque;

use merapi_model::{ClassSource, Model, Type, Wildcard};

use crate::enter::{MethodSource, NestKind, Sources};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Imports,
    Hierarchy,
    Header,
    Record,
    Members,
}

impl Phase {
    fn slot(self) -> usize {
        self as usize
    }

    fn next(self) -> Option<Phase> {
        match self {
            Phase::Imports => Some(Phase::Hierarchy),
            Phase::Hierarchy => Some(Phase::Header),
            Phase::Header => Some(Phase::Record),
            Phase::Record => Some(Phase::Members),
            Phase::Members => None,
        }
    }
}

struct Sim<'a> {
    model: &'a Model,
    sources: &'a Sources,
    todo: Vec<usize>,
    started: Vec<bool>,
    hierarchy_pending: Vec<bool>,
    queues: [Vec<usize>; 5],
    members_todo: [VecDeque<usize>; 2],
    completing: [bool; 2],
    top_level: Option<Phase>,
}

pub fn javac_todo_order(model: &Model, sources: &Sources) -> Vec<usize> {
    let count = sources.classes().len();
    let mut sim = Sim {
        model,
        sources,
        todo: Vec::new(),
        started: vec![false; count],
        hierarchy_pending: vec![false; count],
        queues: Default::default(),
        members_todo: Default::default(),
        completing: [false; 2],
        top_level: None,
    };
    for i in 0..count {
        if sim.enterable(i) {
            sim.complete(i);
        } else if sources.classes()[i].kind == NestKind::Top && !sim.started[i] {
            sim.started[i] = true;
            sim.todo.push(i);
        }
    }
    sim.todo
}

impl Sim<'_> {
    fn enterable(&self, i: usize) -> bool {
        let class = &self.sources.classes()[i];
        class.supported
            && matches!(class.kind, NestKind::Top | NestKind::Member)
            && !matches!(
                class.node.kind,
                merapi_syntax::SyntaxKind::PACKAGE_DECL | merapi_syntax::SyntaxKind::MODULE_DECL
            )
    }

    fn complete(&mut self, i: usize) {
        if !self.started[i] {
            self.started[i] = true;
            self.complete_envs(Phase::Imports, vec![i]);
        } else if self.hierarchy_pending[i] && self.top_level == Some(Phase::Hierarchy) {
            self.hierarchy_pending[i] = false;
            self.run_envs(Phase::Hierarchy, vec![i]);
        }
    }

    fn complete_envs(&mut self, phase: Phase, envs: Vec<usize>) {
        let first = self.queues[phase.slot()].is_empty();
        let prev = self.top_level.replace(phase);
        self.do_complete_envs(phase, envs);
        self.top_level = prev;
        if first {
            let out = std::mem::take(&mut self.queues[phase.slot()]);
            if let Some(next) = phase.next() {
                self.complete_envs(next, out);
            }
        }
    }

    fn do_complete_envs(&mut self, phase: Phase, envs: Vec<usize>) {
        match phase {
            Phase::Hierarchy => {
                for &e in &envs {
                    self.hierarchy_pending[e] = true;
                }
                for e in envs {
                    if self.hierarchy_pending[e] {
                        self.hierarchy_pending[e] = false;
                        self.run_envs(Phase::Hierarchy, vec![e]);
                    }
                }
            }
            Phase::Record | Phase::Members => {
                let k = phase.slot() - Phase::Record.slot();
                for &e in envs.iter().rev() {
                    self.members_todo[k].push_front(e);
                }
                if self.completing[k] {
                    return;
                }
                self.completing[k] = true;
                while let Some(head) = self.members_todo[k].pop_front() {
                    self.run_envs(phase, vec![head]);
                }
                self.completing[k] = false;
            }
            _ => self.run_envs(phase, envs),
        }
    }

    fn run_envs(&mut self, phase: Phase, envs: Vec<usize>) {
        for e in envs {
            self.queues[phase.slot()].push(e);
            self.run_phase(phase, e);
        }
    }

    fn run_phase(&mut self, phase: Phase, i: usize) {
        let class = &self.sources.classes()[i];
        match phase {
            Phase::Imports => match class.kind {
                NestKind::Top => self.todo.push(i),
                _ => {
                    if let Some(outer) = class.outer {
                        self.complete(outer);
                    }
                }
            },
            Phase::Hierarchy => {
                for t in self.supertypes(i) {
                    self.complete_type(&t, false);
                }
            }
            Phase::Header => {
                for t in self.supertypes(i) {
                    if let Type::Class(c) = &t {
                        for a in c.args.iter() {
                            self.complete_type(a, true);
                        }
                    }
                }
                let Ok(info) = self.model.complete(class.id) else {
                    return;
                };
                for &var in info.type_params.iter() {
                    self.complete_bounds(var);
                }
            }
            Phase::Record => {
                let Some(header) = self.sources.header(self.model, i) else {
                    return;
                };
                let Some(record) = &header.record else {
                    return;
                };
                let components: Vec<Type> = record
                    .components
                    .iter()
                    .map(|(_, t, _)| t.clone())
                    .collect();
                for t in &components {
                    self.complete_type(t, true);
                }
                for k in self.declared_methods(i) {
                    if self.is_constructor(i, k) {
                        self.complete_method(i, k);
                    }
                }
            }
            Phase::Members => {
                let Some(header) = self.sources.header(self.model, i) else {
                    return;
                };
                let record = header.record.is_some();
                let mut members: Vec<(usize, bool, usize)> = header
                    .fields
                    .iter()
                    .enumerate()
                    .map(|(k, f)| (f.member, true, k))
                    .chain(
                        header
                            .methods
                            .iter()
                            .enumerate()
                            .filter_map(|(k, m)| match *m {
                                MethodSource::Declared { member } => Some((member, false, k)),
                                _ => None,
                            }),
                    )
                    .collect();
                members.sort_unstable();
                let Ok(info) = self.model.complete(class.id) else {
                    return;
                };
                for (_, field, k) in members {
                    if field {
                        if record
                            && info
                                .fields
                                .get(k)
                                .is_some_and(|f| !f.flags.contains(merapi_model::Flags::STATIC))
                        {
                            continue;
                        }
                        if let Some(f) = info.fields.get(k) {
                            let ty = f.ty.clone();
                            self.complete_type(&ty, true);
                        }
                    } else if !(record && self.is_constructor(i, k)) {
                        self.complete_method(i, k);
                    }
                }
            }
        }
    }

    fn supertypes(&self, i: usize) -> Vec<Type> {
        let supers = self.sources.supers(self.model, i);
        supers
            .superclass
            .iter()
            .chain(supers.interfaces.iter())
            .cloned()
            .collect()
    }

    fn declared_methods(&self, i: usize) -> Vec<usize> {
        let Some(header) = self.sources.header(self.model, i) else {
            return Vec::new();
        };
        let mut methods: Vec<(usize, usize)> = header
            .methods
            .iter()
            .enumerate()
            .filter_map(|(k, m)| match *m {
                MethodSource::Declared { member } => Some((member, k)),
                _ => None,
            })
            .collect();
        methods.sort_unstable();
        methods.into_iter().map(|(_, k)| k).collect()
    }

    fn is_constructor(&self, i: usize, k: usize) -> bool {
        let id = self.sources.classes()[i].id;
        self.model
            .complete(id)
            .ok()
            .and_then(|info| info.methods.get(k).map(|m| m.is_constructor()))
            .unwrap_or(false)
    }

    fn complete_method(&mut self, i: usize, k: usize) {
        let id = self.sources.classes()[i].id;
        let Ok(info) = self.model.complete(id) else {
            return;
        };
        let Some(m) = info.methods.get(k) else {
            return;
        };
        let vars: Vec<_> = m.type_params.to_vec();
        let params: Vec<Type> = m.params.to_vec();
        let ret = m.ret.clone();
        let throws: Vec<Type> = m.throws.to_vec();
        for var in vars {
            self.complete_bounds(var);
        }
        for p in &params {
            self.complete_type(p, true);
        }
        self.complete_type(&ret, true);
        for t in &throws {
            self.complete_type(t, true);
        }
    }

    fn complete_bounds(&mut self, var: merapi_model::TypeVarId) {
        let Some(info) = self.model.type_var_info(var) else {
            return;
        };
        let bounds: Vec<Type> = info.bounds().cloned().collect();
        for b in &bounds {
            self.complete_type(b, true);
        }
    }

    fn complete_type(&mut self, t: &Type, args: bool) {
        match t {
            Type::Class(c) => {
                if let Some(outer) = &c.outer {
                    self.complete_type(outer, args);
                }
                if let ClassSource::Source(_) = self.model.source(c.class)
                    && let Some(i) = self.sources.class_index(c.class)
                    && self.enterable(i)
                {
                    self.complete(i);
                }
                if args {
                    for a in c.args.iter() {
                        self.complete_type(a, true);
                    }
                }
            }
            Type::Array(e) => self.complete_type(e, args),
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(b) | Wildcard::Super(b) => self.complete_type(b, args),
                Wildcard::Unbounded => {}
            },
            _ => {}
        }
    }
}
