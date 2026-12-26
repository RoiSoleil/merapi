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
        if rest.len() > 1 {
            let mut index: Vec<(InferVar, usize)> =
                rest.iter().enumerate().map(|(i, &v)| (v, i)).collect();
            index.sort_unstable();
            let vars = ic.vars.borrow();
            let data = vars.iter().filter(|d| d.inst.is_none());
            for (i, (node, data)) in nodes.iter_mut().zip(data).enumerate() {
                for bound in ALL_BOUNDS.iter().flat_map(|&k| data.bounds(k)) {
                    mentions(bound, &mut |x| {
                        if let Type::Infer(v) = x
                            && let Ok(at) = index.binary_search_by_key(v, |&(v, _)| v)
                            && index[at].1 != i
                        {
                            node.deps.push(index[at].1);
                        }
                        false
                    });
                }
                node.deps.sort_unstable();
                node.deps.dedup();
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
        cache: &mut FxHashMap<usize, (usize, usize)>,
        visiting: &mut Vec<usize>,
    ) -> (usize, usize) {
        if let Some(&path) = cache.get(&n) {
            return path;
        }
        let path = if self.is_leaf(n) || visiting.contains(&n) {
            (n, self.nodes[n].data.len())
        } else {
            visiting.push(n);
            let mut path = (n, self.nodes[n].data.len());
            for &n2 in &self.nodes[n].deps {
                if n2 == n {
                    continue;
                }
                let (leaf, cost) = self.tree_to_leafs(n2, cache, visiting);
                path = (leaf, path.1.saturating_add(cost));
            }
            visiting.pop();
            path
        };
        cache.insert(n, path);
        path
    }

    fn pick(&self, targets: Option<&[InferVar]>) -> Option<usize> {
        match targets {
            None => self.order.first().copied(),
            Some(vars) => {
                let mut cache = FxHashMap::default();
                let mut best: Option<(usize, usize)> = None;
                for &n in &self.order {
                    if self.nodes[n].data.iter().any(|v| vars.contains(v)) {
                        let path = self.tree_to_leafs(n, &mut cache, &mut Vec::new());
                        if best.is_none_or(|b| path.1 < b.1) {
                            best = Some(path);
                        }
                    }
                }
                best.map(|b| b.0)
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

fn solve_node(
    ic: &InferenceContext,
    types: &Types,
    warn: &mut Warner,
    vars: &[InferVar],
    unchecked_exceptions: &mut bool,
) -> Result<(), InferenceError> {
    let may_throw = types.ecj && vars.len() > 1 && !*unchecked_exceptions;
    'outer: while vars.iter().any(|&v| ic.is_rest(v)) {
        for steps in STEP_SETS {
            if may_throw
                && steps.contains(&Step::Throws)
                && ic.ecj_next_exception(types, vars)?.is_some()
            {
                *unchecked_exceptions = true;
                ic.do_incorporation(types, warn)?;
                continue 'outer;
            }
            if !ic.solve_basic(types, vars, steps)?.is_empty() {
                ic.do_incorporation(types, warn)?;
                continue 'outer;
            }
        }
        return Err(InferenceError::NoProgress);
    }
    Ok(())
}

fn solve_uninferred(
    ic: &InferenceContext,
    types: &Types,
    warn: &mut Warner,
    vars: &[InferVar],
) -> Result<(), InferenceError> {
    ic.instantiate_as_uninferred(types, vars)?;
    ic.do_incorporation(types, warn)
}

fn solve_partly(
    ic: &InferenceContext,
    types: &Types,
    warn: &mut Warner,
    vars: &[InferVar],
) -> Vec<InferVar> {
    loop {
        let left: Vec<InferVar> = vars.iter().copied().filter(|&v| ic.is_rest(v)).collect();
        let saved = ic.save();
        let solved = STEP_SETS
            .iter()
            .find_map(|steps| match ic.solve_basic(types, &left, steps) {
                Ok(solved) if solved.is_empty() => None,
                Ok(_) => Some(ic.do_incorporation(types, warn).is_ok()),
                Err(_) => Some(false),
            })
            .unwrap_or(false);
        if !solved {
            ic.rollback(saved);
            return left;
        }
        ic.commit(saved);
    }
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
            None => !ic.vars.borrow().iter().any(|d| d.inst.is_none()),
            Some(vars) => !vars.iter().any(|&v| ic.is_unresolved(v)),
        };
        if done {
            return Ok(());
        }
        let Some(node) = graph.pick(targets) else {
            return Err(InferenceError::NoProgress);
        };
        let vars_to_solve = std::mem::take(&mut graph.nodes[node].data);
        let mut saved = ic.save();
        let mut unchecked_exceptions = false;
        let mut attempt = solve_node(ic, types, warn, &vars_to_solve, &mut unchecked_exceptions);
        if attempt.is_err() && std::mem::take(&mut unchecked_exceptions) {
            ic.rollback(saved);
            saved = ic.save();
            attempt = solve_node(ic, types, warn, &vars_to_solve, &mut true);
        }
        if attempt.is_err() {
            ic.rollback(saved);
            let saved = (types.ecj && vars_to_solve.len() > 1).then(|| ic.save());
            let uninferred = solve_uninferred(ic, types, warn, &vars_to_solve);
            match saved {
                Some(saved) if uninferred.is_err() => {
                    ic.rollback(saved);
                    let left = solve_partly(ic, types, warn, &vars_to_solve);
                    if left.len() == vars_to_solve.len() {
                        return uninferred;
                    }
                    solve_uninferred(ic, types, warn, &left)?;
                }
                saved => {
                    if let Some(saved) = saved {
                        ic.commit(saved);
                    }
                    uninferred?;
                }
            }
        } else {
            ic.commit(saved);
        }
        graph.delete(node);
    }
}
