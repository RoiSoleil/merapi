use merapi_model::{InferVar, Type};
use rustc_hash::FxHashMap;

use super::{ALL_BOUNDS, InferenceContext, InferenceError, Step};
use crate::types::{Types, mentions};
use crate::warn::Warner;

const STEP_SETS: [&[Step]; 3] = [
    &[Step::Eq],
    &[Step::Eq, Step::Lower],
    &[
        Step::Eq,
        Step::Lower,
        Step::Throws,
        Step::Upper,
        Step::Captured,
    ],
];

struct Node {
    data: Vec<InferVar>,
    deps: Vec<usize>,
}

struct Graph {
    nodes: Vec<Node>,
    order: Vec<usize>,
}

impl Graph {
    fn new(ic: &InferenceContext) -> Graph {
        let rest = ic.restvars();
        let mut nodes: Vec<Node> = rest
            .iter()
            .map(|&v| Node {
                data: vec![v],
                deps: Vec::new(),
            })
            .collect();
        for i in 0..rest.len() {
            let Some(data) = ic.var_data(rest[i]) else {
                continue;
            };
            for (j, &vj) in rest.iter().enumerate() {
                if i == j {
                    continue;
                }
                let target = Type::Infer(vj);
                let depends = ALL_BOUNDS.iter().any(|&k| {
                    data.bounds(k)
                        .iter()
                        .any(|b| mentions(b, &mut |x| x == &target))
                });
                if depends && !nodes[i].deps.contains(&j) {
                    nodes[i].deps.push(j);
                }
            }
        }
        let sccs = tarjan(&nodes);
        let mut order = Vec::new();
        for scc in sccs {
            let root = scc[0];
            if scc.len() > 1 {
                for &n in &scc[1..] {
                    let data = nodes[n].data.clone();
                    nodes[root].data.extend(data);
                    let deps = nodes[n].deps.clone();
                    for d in deps {
                        if !nodes[root].deps.contains(&d) {
                            nodes[root].deps.push(d);
                        }
                    }
                }
                let mut deps2: Vec<usize> = Vec::new();
                let root_deps = nodes[root].deps.clone();
                for d in root_deps {
                    let first = nodes[d].data[0];
                    let mapped = if nodes[root].data.contains(&first) {
                        root
                    } else {
                        d
                    };
                    if !deps2.contains(&mapped) {
                        deps2.push(mapped);
                    }
                }
                nodes[root].deps = deps2;
                for &n in &scc {
                    for node in nodes.iter_mut() {
                        if let Some(p) = node.deps.iter().position(|&x| x == n) {
                            node.deps.remove(p);
                            if !node.deps.contains(&root) {
                                node.deps.push(root);
                            }
                        }
                    }
                }
            }
            order.push(root);
        }
        Graph { nodes, order }
    }

    fn find_node(&self, v: InferVar) -> Option<usize> {
        self.order
            .iter()
            .copied()
            .find(|&n| self.nodes[n].data.contains(&v))
    }

    fn closure(&self, n: usize) -> Vec<usize> {
        let mut seen = vec![n];
        let mut i = 0;
        while i < seen.len() {
            for &d in &self.nodes[seen[i]].deps {
                if !seen.contains(&d) {
                    seen.push(d);
                }
            }
            i += 1;
        }
        seen
    }

    fn can_influence(&self, outputs: &[InferVar], inputs: &[InferVar]) -> bool {
        inputs.iter().any(|&input| {
            self.find_node(input).is_some_and(|n| {
                let closure = self.closure(n);
                outputs
                    .iter()
                    .filter_map(|&o| self.find_node(o))
                    .any(|o| closure.contains(&o))
            })
        })
    }

    fn delete(&mut self, n: usize) {
        self.order.retain(|&x| x != n);
        for node in self.nodes.iter_mut() {
            node.deps.retain(|&x| x != n);
        }
    }

    fn is_leaf(&self, n: usize) -> bool {
        self.nodes[n].deps.iter().all(|&d| d == n)
    }

    fn tree_to_leafs(
        &self,
        n: usize,
        cache: &mut FxHashMap<usize, (Vec<usize>, usize)>,
        visiting: &mut Vec<usize>,
    ) -> (Vec<usize>, usize) {
        if let Some(c) = cache.get(&n) {
            return c.clone();
        }
        let path = if self.is_leaf(n) || visiting.contains(&n) {
            (vec![n], self.nodes[n].data.len())
        } else {
            visiting.push(n);
            let mut path = (vec![n], self.nodes[n].data.len());
            for &n2 in &self.nodes[n].deps {
                if n2 == n {
                    continue;
                }
                let sub = self.tree_to_leafs(n2, cache, visiting);
                let mut list = sub.0;
                list.extend(path.0);
                path = (list, path.1.saturating_add(sub.1));
            }
            visiting.pop();
            path
        };
        cache.insert(n, path.clone());
        path
    }

    fn pick(&self, targets: Option<&[InferVar]>) -> Option<usize> {
        match targets {
            None => self.order.first().copied(),
            Some(vars) => {
                let mut cache = FxHashMap::default();
                let mut best: Option<(Vec<usize>, usize)> = None;
                for &n in &self.order {
                    if self.nodes[n].data.iter().any(|v| vars.contains(v)) {
                        let path = self.tree_to_leafs(n, &mut cache, &mut Vec::new());
                        if best.as_ref().is_none_or(|b| path.1 < b.1) {
                            best = Some(path);
                        }
                    }
                }
                best.and_then(|b| b.0.first().copied())
            }
        }
    }
}

fn tarjan(nodes: &[Node]) -> Vec<Vec<usize>> {
    struct State {
        index: Vec<Option<usize>>,
        low: Vec<usize>,
        stack: Vec<usize>,
        on_stack: Vec<bool>,
        next: usize,
        sccs: Vec<Vec<usize>>,
    }
    fn visit(v: usize, nodes: &[Node], st: &mut State) {
        st.index[v] = Some(st.next);
        st.low[v] = st.next;
        st.next += 1;
        st.stack.push(v);
        st.on_stack[v] = true;
        for &w in &nodes[v].deps {
            match st.index[w] {
                None => {
                    visit(w, nodes, st);
                    st.low[v] = st.low[v].min(st.low[w]);
                }
                Some(wi) if st.on_stack[w] => {
                    st.low[v] = st.low[v].min(wi);
                }
                _ => {}
            }
        }
        if Some(st.low[v]) == st.index[v] {
            let mut scc = Vec::new();
            while let Some(n) = st.stack.pop() {
                st.on_stack[n] = false;
                scc.push(n);
                if n == v {
                    break;
                }
            }
            st.sccs.push(scc);
        }
    }
    let n = nodes.len();
    let mut st = State {
        index: vec![None; n],
        low: vec![0; n],
        stack: Vec::new(),
        on_stack: vec![false; n],
        next: 0,
        sccs: Vec::new(),
    };
    for v in 0..n {
        if st.index[v].is_none() {
            visit(v, nodes, &mut st);
        }
    }
    st.sccs
}

pub(super) fn pick_stuck(
    ic: &InferenceContext,
    types: &Types,
    warn: &mut Warner,
    stuck: &[(&[InferVar], &[InferVar])],
) -> Result<usize, InferenceError> {
    ic.do_incorporation(types, warn)?;
    let graph = Graph::new(ic);
    let nodes: Vec<Node> = stuck
        .iter()
        .enumerate()
        .map(|(i, (inputs, _))| Node {
            data: Vec::new(),
            deps: stuck
                .iter()
                .enumerate()
                .filter(|&(j, (_, outputs))| i != j && graph.can_influence(outputs, inputs))
                .map(|(j, _)| j)
                .collect(),
        })
        .collect();
    Ok(match tarjan(&nodes).first() {
        Some(scc) if scc.len() == 1 => scc[0],
        _ => 0,
    })
}

pub(super) fn solve(
    ic: &InferenceContext,
    types: &Types,
    warn: &mut Warner,
    targets: Option<&[InferVar]>,
) -> Result<(), InferenceError> {
    ic.do_incorporation(types, warn)?;
    let mut graph = Graph::new(ic);
    loop {
        let done = match targets {
            None => ic.restvars().is_empty(),
            Some(vars) => {
                let insts: Vec<Type> = vars
                    .iter()
                    .map(|v| ic.as_inst_type(types, &Type::Infer(*v)))
                    .collect();
                !ic.free_any(&insts)
            }
        };
        if done {
            return Ok(());
        }
        let Some(node) = graph.pick(targets) else {
            return Err(InferenceError::NoProgress);
        };
        let vars_to_solve = graph.nodes[node].data.clone();
        let saved = ic.save();
        let attempt = (|| -> Result<(), InferenceError> {
            'outer: loop {
                let rest = ic.restvars();
                if !vars_to_solve.iter().any(|v| rest.contains(v)) {
                    return Ok(());
                }
                for steps in STEP_SETS {
                    if !ic.solve_basic(types, &vars_to_solve, steps)?.is_empty() {
                        ic.do_incorporation(types, warn)?;
                        continue 'outer;
                    }
                }
                return Err(InferenceError::NoProgress);
            }
        })();
        if attempt.is_err() {
            ic.rollback(saved);
            ic.instantiate_as_uninferred(types, &vars_to_solve)?;
            ic.do_incorporation(types, warn)?;
        } else {
            ic.commit(saved);
        }
        graph.delete(node);
    }
}
