use std::cell::{Cell, OnceCell, RefCell};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use merapi_model::{ClassId, ClassInfo, Flags, MethodId, MethodInfo, Model, Type};
use merapi_span::{Symbol, TextSize};
use rustc_hash::{FxHashMap, FxHashSet, FxHasher};

use crate::generics::TypeOps;
use crate::ir::*;
use crate::types::Types;

#[derive(Clone, Debug)]
struct M {
    owner: ClassId,
    id: Option<MethodId>,
    name: Symbol,
    descriptor: Symbol,
    params: Vec<Type>,
    ret: Type,
    flags: Flags,
    throws: Vec<Type>,
    param_names: Vec<Option<Symbol>>,
    gparams: Vec<Type>,
    gret: Type,
    tvars: Vec<merapi_model::TypeVarId>,
}

type Shared<V> = merapi_model::ReadCache<ClassId, Arc<V>>;
type Reads = Option<merapi_model::Reads>;

type Computed = Arc<Vec<(M, M)>>;
type ComputedMap = FxHashMap<ClassId, Computed>;

type Graph = (Option<ClassId>, Vec<ClassId>);

type VerdictKey = (MethodId, MethodId, bool);
type VerdictMap = FxHashMap<VerdictKey, (u64, bool)>;

const VERDICT_SHARDS: usize = 16;
const VERDICTS_PER_SHARD: usize = 1 << 14;
const SCANNED_METHODS: usize = 16;

#[derive(Default)]
pub(crate) struct BridgeCache {
    declared: Shared<Members>,
    members: Shared<Members>,
    computed: Shared<Vec<(M, M)>>,
    graph: Shared<Graph>,
    saw_cycle: std::sync::atomic::AtomicBool,
    order: std::sync::OnceLock<FxHashMap<ClassId, u32>>,
    verdicts: [parking_lot::RwLock<VerdictMap>; VERDICT_SHARDS],
    indexes: parking_lot::RwLock<FxHashMap<ClassId, Arc<MethodIndex>>>,
    raw_superclasses: parking_lot::RwLock<FxHashMap<ClassId, Option<ClassId>>>,
    unrelated: parking_lot::RwLock<FxHashSet<(ClassId, ClassId)>>,
    symbols: std::sync::OnceLock<(Symbol, Symbol)>,
}

impl BridgeCache {
    pub(crate) fn overrides(
        &self,
        model: &Model,
        types: &merapi_types::Types<'_>,
        a: MethodId,
        b: MethodId,
        origin: ClassId,
        check_result: bool,
    ) -> bool {
        if model.completion_reads_tracked() {
            return types.overrides(a, b, origin, check_result);
        }
        let failures = merapi_model::transient_failures();
        let key = (a, b, check_result);
        let shard = &self.verdicts[(a.index ^ b.index) as usize % VERDICT_SHARDS];
        if let Some(&(epoch, value)) = shard.read().get(&key)
            && epoch == failures
        {
            return value;
        }
        let Some(value) = types.overrides_in_any_origin(a, b, check_result) else {
            return types.overrides(a, b, origin, check_result);
        };
        if !model.completion_reads_tracked() && merapi_model::transient_failures() == failures {
            let mut verdicts = shard.write();
            if verdicts.len() < VERDICTS_PER_SHARD || verdicts.contains_key(&key) {
                verdicts.insert(key, (failures, value));
            }
        }
        value
    }

    pub(crate) fn raw_superclass(
        &self,
        model: &Model,
        types: &merapi_types::Types<'_>,
        origin: ClassId,
    ) -> Option<ClassId> {
        let tracked = model.completion_reads_tracked();
        if !tracked && let Some(&known) = self.raw_superclasses.read().get(&origin) {
            return known;
        }
        let failures = merapi_model::transient_failures();
        let superclass = model
            .complete(origin)
            .ok()
            .filter(|info| !info.is_interface() && derived_raw(model, types, origin))
            .and_then(ClassInfo::superclass_id);
        if !model.completion_reads_tracked() && merapi_model::transient_failures() == failures {
            self.raw_superclasses.write().insert(origin, superclass);
        }
        superclass
    }

    pub(crate) fn unrelated(&self, a: ClassId, b: ClassId) -> bool {
        self.unrelated.read().contains(&(a, b))
    }

    pub(crate) fn note_unrelated(&self, a: ClassId, b: ClassId) {
        self.unrelated.write().insert((a, b));
    }

    pub(crate) fn index(&self, class: ClassId, info: &ClassInfo) -> Option<Arc<MethodIndex>> {
        if info.methods.len() <= SCANNED_METHODS {
            return None;
        }
        let known = self.indexes.read().get(&class).cloned();
        Some(known.unwrap_or_else(|| {
            let index = Arc::new(MethodIndex::new(info.methods.iter().map(signature)));
            self.indexes.write().insert(class, index.clone());
            index
        }))
    }

    pub(crate) fn candidates(
        &self,
        class: ClassId,
        info: &ClassInfo,
        query: &Query<'_>,
        out: &mut Vec<u32>,
    ) {
        candidates_in(info, self.index(class, info).as_deref(), query, out);
    }
}

pub(crate) fn derived_raw(model: &Model, types: &merapi_types::Types<'_>, origin: ClassId) -> bool {
    let mut seen = FxHashSet::default();
    let mut pending = vec![origin];
    while let Some(c) = pending.pop() {
        if !seen.insert(c) {
            continue;
        }
        let Ok(info) = model.complete(c) else {
            continue;
        };
        for t in info.superclass.iter().chain(info.interfaces.iter()) {
            if types.is_raw(t) {
                return true;
            }
            pending.extend(t.class_id());
        }
    }
    false
}

pub(crate) fn candidates_in(
    info: &ClassInfo,
    index: Option<&MethodIndex>,
    query: &Query<'_>,
    out: &mut Vec<u32>,
) {
    if let Some(index) = index {
        index.candidates(query, |i| signature(&info.methods[i]), out);
        return;
    }
    out.clear();
    out.extend(
        info.methods
            .iter()
            .enumerate()
            .filter(|(_, m)| query.admits(m.name, &m.params))
            .map(|(i, _)| i as u32),
    );
}

fn rigid_param(t: &Type) -> Option<u64> {
    let mut hasher = FxHasher::default();
    let mut t = t;
    let mut dims = 0u32;
    while let Type::Array(e) = t {
        dims += 1;
        t = e;
    }
    match t {
        Type::Primitive(p) => p.hash(&mut hasher),
        Type::Class(c) => c.class.hash(&mut hasher),
        _ => return None,
    }
    dims.hash(&mut hasher);
    Some(hasher.finish())
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Shape {
    arity: u32,
    rigid: u64,
    hash: u64,
}

impl Shape {
    fn new(params: &[Type]) -> Shape {
        let mut rigid = 0;
        let mut hasher = FxHasher::default();
        for (i, p) in params.iter().take(64).enumerate() {
            if let Some(hash) = rigid_param(p) {
                rigid |= 1 << i;
                hash.hash(&mut hasher);
            }
        }
        Shape {
            arity: params.len() as u32,
            rigid,
            hash: hasher.finish(),
        }
    }
}

pub(crate) struct Query<'m> {
    name: Symbol,
    params: &'m [Type],
    by_shape: bool,
}

impl<'m> Query<'m> {
    pub(crate) fn new(model: &Model, name: Symbol, params: &'m [Type], typed: bool) -> Query<'m> {
        Query {
            name,
            params,
            by_shape: typed && !model.completion_reads_tracked(),
        }
    }

    pub(crate) fn arity(&self) -> usize {
        self.params.len()
    }

    pub(crate) fn may_match(&self, params: &[Type]) -> bool {
        !self.by_shape
            || (params.len() == self.params.len()
                && params.iter().zip(self.params).all(|(a, b)| {
                    rigid_param(a)
                        .zip(rigid_param(b))
                        .is_none_or(|(a, b)| a == b)
                }))
    }

    fn admits(&self, name: Symbol, params: &[Type]) -> bool {
        name == self.name && self.may_match(params)
    }
}

pub(crate) fn signature(m: &MethodInfo) -> (Symbol, &[Type]) {
    (m.name, &m.params)
}

pub(crate) struct MethodIndex {
    entries: Vec<(Symbol, Shape, u32)>,
}

impl MethodIndex {
    pub(crate) fn new<'m>(methods: impl Iterator<Item = (Symbol, &'m [Type])>) -> MethodIndex {
        let mut entries: Vec<_> = methods
            .enumerate()
            .map(|(i, (name, params))| (name, Shape::new(params), i as u32))
            .collect();
        entries.sort_unstable();
        MethodIndex { entries }
    }

    pub(crate) fn candidates<'m>(
        &self,
        query: &Query<'_>,
        signature: impl Fn(usize) -> (Symbol, &'m [Type]),
        out: &mut Vec<u32>,
    ) {
        out.clear();
        let admits = |i: &u32| {
            let (name, params) = signature(*i as usize);
            query.admits(name, params)
        };
        let start = self.entries.partition_point(|e| e.0 < query.name);
        let named = &self.entries[start..];
        if named.first().is_none_or(|e| e.0 != query.name) {
            return;
        }
        if !query.by_shape || named.get(SCANNED_METHODS).is_none_or(|e| e.0 != query.name) {
            out.extend(
                named
                    .iter()
                    .take_while(|e| e.0 == query.name)
                    .map(|e| e.2)
                    .filter(admits),
            );
        } else {
            let named = &named[..named.partition_point(|e| e.0 == query.name)];
            let shape = Shape::new(query.params);
            let mut rest = named;
            while let Some(&(_, first, _)) = rest.first() {
                let group = (first.arity, first.rigid);
                let len = rest.partition_point(|e| (e.1.arity, e.1.rigid) <= group);
                let (members, next) = rest.split_at(len);
                rest = next;
                if first.arity != shape.arity {
                    continue;
                }
                let members = if first.rigid == shape.rigid {
                    let from = members.partition_point(|e| e.1.hash < shape.hash);
                    let to = members.partition_point(|e| e.1.hash <= shape.hash);
                    &members[from..to]
                } else {
                    members
                };
                out.extend(members.iter().map(|e| e.2).filter(admits));
            }
        }
        out.sort_unstable();
    }
}

struct Members {
    list: Vec<M>,
    by_descriptor: FxHashMap<(Symbol, Symbol), u32>,
    index: std::sync::OnceLock<MethodIndex>,
}

impl Members {
    fn new(list: Vec<M>) -> Members {
        let mut by_descriptor = FxHashMap::default();
        if list.len() > SCANNED_METHODS {
            by_descriptor.reserve(list.len());
            for (i, m) in list.iter().enumerate() {
                by_descriptor
                    .entry((m.name, m.descriptor))
                    .or_insert(i as u32);
            }
        }
        Members {
            list,
            by_descriptor,
            index: std::sync::OnceLock::new(),
        }
    }

    fn candidates(&self, query: &Query<'_>, out: &mut Vec<u32>) {
        out.clear();
        if self.list.len() <= SCANNED_METHODS {
            out.extend(
                self.list
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| query.admits(m.name, &m.gparams))
                    .map(|(i, _)| i as u32),
            );
            return;
        }
        let signature = |m| -> (Symbol, &[Type]) {
            let m: &M = m;
            (m.name, &m.gparams)
        };
        self.index
            .get_or_init(|| MethodIndex::new(self.list.iter().map(signature)))
            .candidates(query, |i| signature(&self.list[i]), out);
    }

    fn matching(&self, meth: &M) -> impl Iterator<Item = &M> {
        let first = if self.list.len() > SCANNED_METHODS {
            self.by_descriptor
                .get(&(meth.name, meth.descriptor))
                .map_or(self.list.len(), |&i| i as usize)
        } else {
            0
        };
        let (name, descriptor) = (meth.name, meth.descriptor);
        self.list[first..]
            .iter()
            .filter(move |m| m.name == name && m.descriptor == descriptor)
    }
}

fn shared_get<V>(map: &Shared<V>, model: &Model, c: ClassId) -> Option<Arc<V>> {
    map.get(model, &c)
}

fn shared_put<V>(map: &Shared<V>, c: ClassId, v: &Arc<V>, reads: Reads) {
    map.insert(c, Arc::clone(v), reads);
}

struct Level {
    class: ClassId,
    source: bool,
    declared_only: bool,
    declared: OnceCell<Arc<Members>>,
    members: OnceCell<Arc<Members>>,
}

struct Bridges<'a> {
    model: &'a Model,
    types: &'a Types<'a>,
    sources: &'a crate::enter::Sources,
    init: Symbol,
    clinit: Symbol,
    declared: RefCell<FxHashMap<ClassId, Arc<Members>>>,
    members: RefCell<FxHashMap<ClassId, Arc<Members>>>,
    graph: RefCell<FxHashMap<ClassId, Arc<Graph>>>,
    computed_tainted: RefCell<FxHashMap<ClassId, bool>>,
    computed_local: RefCell<ComputedMap>,
    tainted: Cell<u64>,
    active: RefCell<FxHashSet<ClassId>>,
    subclass: RefCell<FxHashMap<(ClassId, ClassId), bool>>,
    order: &'a FxHashMap<ClassId, u32>,
}

const ACCESS: u32 = Flags::PUBLIC.0 | Flags::PRIVATE.0 | Flags::PROTECTED.0;

struct Sites<'a> {
    bridges: &'a Bridges<'a>,
    chain: FxHashSet<ClassId>,
    cur: Option<ClassId>,
    in_chain: bool,
    origin_ifaces: Vec<ClassId>,
    seen: FxHashSet<ClassId>,
    pending: Vec<ClassId>,
}

impl Iterator for Sites<'_> {
    type Item = ClassId;

    fn next(&mut self) -> Option<ClassId> {
        loop {
            if let Some(c) = self.pending.pop() {
                if !self.seen.insert(c) {
                    continue;
                }
                let graph = self.bridges.graph(c);
                self.pending.extend(graph.1.iter().rev());
                return Some(c);
            }
            if !self.in_chain {
                return None;
            }
            match self.cur {
                Some(s) if self.chain.insert(s) => {
                    self.cur = self.bridges.superclass(s);
                    self.pending.push(s);
                }
                _ => {
                    self.in_chain = false;
                    self.pending.extend(self.origin_ifaces.iter().rev());
                }
            }
        }
    }
}

impl Bridges<'_> {
    fn shared(&self) -> Option<&BridgeCache> {
        self.types.mt.is_some().then_some(&self.sources.bridges)
    }

    fn declared(&self, c: ClassId) -> Arc<Members> {
        if let Some(v) = self.declared.borrow().get(&c) {
            return Arc::clone(v);
        }
        let v = match self
            .shared()
            .and_then(|s| shared_get(&s.declared, self.model, c))
        {
            Some(v) => v,
            None => {
                let ((completed, members), reads) =
                    self.model.logged_reads(|| self.declared_uncached(c));
                let v = Arc::new(Members::new(members));
                if completed && let Some(s) = self.shared() {
                    shared_put(&s.declared, c, &v, reads);
                }
                v
            }
        };
        self.declared.borrow_mut().insert(c, Arc::clone(&v));
        v
    }

    fn computed(&self, c: ClassId) -> Arc<Vec<(M, M)>> {
        if let Some(v) = self.computed_local.borrow().get(&c) {
            return Arc::clone(v);
        }
        if let Some(s) = self.shared()
            && let Some(v) = shared_get(&s.computed, self.model, c)
        {
            self.computed_tainted.borrow_mut().insert(c, false);
            self.computed_local.borrow_mut().insert(c, Arc::clone(&v));
            return v;
        }
        let before = self.tainted.get();
        self.active.borrow_mut().insert(c);
        let (v, reads) = self.model.logged_reads(|| Arc::new(self.compute(c)));
        self.active.borrow_mut().remove(&c);
        let tainted = self.tainted.get() != before;
        self.computed_tainted.borrow_mut().insert(c, tainted);
        if !tainted {
            if let Some(s) = self.shared() {
                shared_put(&s.computed, c, &v, reads);
            }
            self.computed_local.borrow_mut().insert(c, Arc::clone(&v));
        }
        v
    }

    fn declared_uncached(&self, c: ClassId) -> (bool, Vec<M>) {
        let Ok(info) = self.model.complete(c) else {
            return (false, Vec::new());
        };
        let members = info
            .methods
            .iter()
            .enumerate()
            .map(|(index, m)| M {
                owner: c,
                id: Some(MethodId {
                    class: c,
                    index: index as u32,
                }),
                name: m.name,
                descriptor: m.descriptor,
                params: m.params.iter().map(|p| p.erasure(self.model)).collect(),
                ret: m.ret.erasure(self.model),
                flags: m.flags,
                throws: m.throws.iter().map(|t| t.erasure(self.model)).collect(),
                param_names: m.parameters.iter().map(|p| p.name).collect(),
                gparams: m.params.to_vec(),
                gret: m.ret.clone(),
                tvars: m.type_params.to_vec(),
            })
            .collect();
        (true, members)
    }

    fn members(&self, c: ClassId) -> Arc<Members> {
        if let Some(v) = self.members.borrow().get(&c) {
            return Arc::clone(v);
        }
        if self.sources.class_index(c).is_none() {
            return self.declared(c);
        }
        if self.active.borrow().contains(&c) {
            self.sources
                .bridges
                .saw_cycle
                .store(true, std::sync::atomic::Ordering::Relaxed);
            return self.declared(c);
        }
        let v = match self
            .shared()
            .and_then(|s| shared_get(&s.members, self.model, c))
        {
            Some(v) => v,
            None => {
                let before = self.tainted.get();
                let look = || (self.declared(c), self.computed(c));
                let ((declared, computed), reads) = self.model.logged_reads(look);
                let v = if computed.is_empty() {
                    declared
                } else {
                    let mut out = declared.list.clone();
                    out.extend(computed.iter().map(|(b, _)| b.clone()));
                    Arc::new(Members::new(out))
                };
                if self.tainted.get() == before
                    && let Some(s) = self.shared()
                {
                    shared_put(&s.members, c, &v, reads);
                }
                v
            }
        };
        self.members.borrow_mut().insert(c, Arc::clone(&v));
        v
    }

    fn graph(&self, c: ClassId) -> Arc<Graph> {
        if let Some(v) = self.graph.borrow().get(&c) {
            return Arc::clone(v);
        }
        if let Some(v) = shared_get(&self.sources.bridges.graph, self.model, c) {
            self.graph.borrow_mut().insert(c, Arc::clone(&v));
            return v;
        }
        let (info, reads) = self.model.logged_reads(|| self.model.complete(c));
        let Ok(info) = info else {
            return Arc::new((None, Vec::new()));
        };
        let v = Arc::new((
            info.superclass_id(),
            info.interfaces.iter().filter_map(Type::class_id).collect(),
        ));
        shared_put(&self.sources.bridges.graph, c, &v, reads);
        self.graph.borrow_mut().insert(c, Arc::clone(&v));
        v
    }

    fn superclass(&self, c: ClassId) -> Option<ClassId> {
        self.graph(c).0
    }

    fn is_interface(&self, c: ClassId) -> bool {
        self.types.is_interface(c)
    }

    fn same_package(&self, a: ClassId, b: ClassId) -> bool {
        self.model.class_package(a) == self.model.class_package(b)
    }

    fn overridable_in(&self, other: &M, origin: ClassId) -> bool {
        let f = other.flags;
        if f.contains(Flags::PRIVATE) {
            false
        } else if f.contains(Flags::PUBLIC) {
            !self.is_interface(other.owner) || !f.contains(Flags::STATIC)
        } else if f.contains(Flags::PROTECTED) {
            !self.is_interface(origin)
        } else {
            !self.is_interface(origin) && self.same_package(other.owner, origin)
        }
    }

    #[inline]
    fn inherited_in(&self, m: &M, c: ClassId) -> bool {
        let f = m.flags;
        if f.contains(Flags::PUBLIC) {
            !f.contains(Flags::STATIC) || m.owner == c || !self.is_interface(m.owner)
        } else if f.contains(Flags::PRIVATE) {
            m.owner == c
        } else if f.contains(Flags::PROTECTED) {
            !self.is_interface(c)
        } else {
            !self.is_interface(c)
                && if self.sources.options.ecj.active {
                    self.same_package(m.owner, c)
                } else {
                    self.same_package_up_to(m.owner, c)
                }
        }
    }

    fn same_package_up_to(&self, owner: ClassId, c: ClassId) -> bool {
        let package = self.model.class_package(owner);
        let mut seen = 0;
        let mut sup = Some(c);
        while let Some(s) = sup
            && s != owner
            && seen < 256
        {
            if self.model.class_package(s) != package {
                return false;
            }
            sup = self.superclass(s);
            seen += 1;
        }
        true
    }

    fn is_subclass(&self, c: ClassId, base: ClassId) -> bool {
        if c == base {
            return true;
        }
        if let Some(&v) = self.subclass.borrow().get(&(c, base)) {
            return v;
        }
        let v = self.types.is_subclass(c, base);
        self.subclass.borrow_mut().insert((c, base), v);
        v
    }

    fn is_member_of(&self, m: &M, c: ClassId) -> bool {
        m.owner == c
            || (self.is_subclass(c, m.owner) && self.inherited_in(m, c) && !self.hidden_in(m, c))
    }

    fn hidden_in(&self, m: &M, c: ClassId) -> bool {
        if self.sources.options.ecj.active {
            return false;
        }
        let hides = |s: ClassId| {
            self.declared(s).list.iter().any(|h| {
                h.name == m.name && h.flags.contains(Flags::STATIC) && self.sub_signature(h, m)
            })
        };
        if !self.is_interface(m.owner) {
            let mut sup = Some(c);
            while let Some(s) = sup
                && !hides(s)
            {
                sup = self.superclass(s);
                if sup == Some(m.owner) {
                    return false;
                }
            }
        }
        let mut seen = FxHashSet::default();
        let mut pending = vec![c];
        let mut hidden = false;
        while let Some(s) = pending.pop() {
            if s == m.owner {
                return false;
            }
            if !seen.insert(s) {
                continue;
            }
            if hides(s) {
                hidden = true;
                continue;
            }
            let graph = self.graph(s);
            pending.extend(graph.1.iter().rev());
            pending.extend(graph.0);
        }
        hidden
    }

    fn sub_signature(&self, m: &M, other: &M) -> bool {
        if m.params.len() != other.params.len() {
            return false;
        }
        if let (Some(mt), Some(a), Some(b)) = (self.types.mt, m.id, other.id)
            && let Some(a) = mt.declared_method_type(a)
            && let Some(b) = mt.declared_method_type(b)
        {
            return mt.is_sub_signature(&a, &b);
        }
        m.params == other.params
    }

    fn overrides(&self, m: &M, other: &M, origin: ClassId) -> bool {
        if m.name != other.name || m.name == self.init {
            return false;
        }
        if m.owner == other.owner && m.descriptor == other.descriptor {
            return true;
        }
        if m.params.len() != other.params.len() {
            return false;
        }
        if self.overridable_in(other, m.owner)
            && self.is_subclass(m.owner, other.owner)
            && self.params_in(m, m.owner) == self.params_in(other, m.owner)
        {
            return true;
        }
        !m.flags.contains(Flags::ABSTRACT)
            && other
                .flags
                .intersects(Flags(Flags::ABSTRACT.0 | Flags::DEFAULT.0))
            && self.overridable_in(other, origin)
            && self.is_member_of(m, origin)
            && self.params_in(m, origin) == self.params_in(other, origin)
    }

    fn params_in(&self, m: &M, site: ClassId) -> Vec<Type> {
        if m.owner == site || self.types.type_params(m.owner).is_empty() {
            return m.params.clone();
        }
        let params: Vec<&Type> = m.gparams.iter().collect();
        self.types
            .method_member_erasures(site, m.owner, &m.tvars, &params)
    }

    fn ret_in(&self, m: &M, site: ClassId) -> Type {
        if m.owner == site || self.types.type_params(m.owner).is_empty() {
            return m.ret.clone();
        }
        self.types
            .method_member_erasures(site, m.owner, &m.tvars, &[&m.gret])
            .remove(0)
    }

    fn desc_in(&self, m: &M, site: ClassId) -> Symbol {
        if m.owner == site || self.types.type_params(m.owner).is_empty() {
            return m.descriptor;
        }
        Symbol::intern(&merapi_model::types::method_descriptor(
            &self.params_in(m, site),
            &self.ret_in(m, site),
            self.model,
        ))
    }

    fn bridge_needed(&self, meth: &M, imp: &M, origin: ClassId) -> bool {
        self.desc_in(meth, origin) != meth.descriptor
            || self.desc_in(imp, origin) != imp.descriptor
            || imp.descriptor != meth.descriptor
    }

    fn overrides_checked(&self, m: &M, other: &M, origin: ClassId) -> bool {
        if m.name != other.name || m.name == self.init {
            return false;
        }
        if m.params.len() != other.params.len() {
            return false;
        }
        if let (Some(mt), Some(a), Some(b)) = (self.types.mt, m.id, other.id) {
            return a == b
                || self
                    .sources
                    .bridges
                    .overrides(self.model, mt, a, b, origin, true);
        }
        self.overrides(m, other, origin) && self.return_ok(m, other, origin)
    }

    fn return_ok(&self, m: &M, other: &M, origin: ClassId) -> bool {
        let a = self.ret_in(m, origin);
        let b = self.ret_in(other, origin);
        a == b || (a.is_reference() && b.is_reference() && self.types.is_subtype(&a, &b))
    }

    fn level_declared<'l>(&self, level: &'l Level) -> &'l Members {
        level.declared.get_or_init(|| self.declared(level.class))
    }

    fn level_members<'l>(&self, level: &'l Level) -> &'l Members {
        if level.declared_only {
            return self.level_declared(level);
        }
        level.members.get_or_init(|| self.members(level.class))
    }

    fn implementation<'l>(
        &self,
        meth: &M,
        origin: ClassId,
        levels: &'l [Level],
        found: &mut Vec<u32>,
    ) -> Option<&'l M> {
        let query = Query::new(
            self.model,
            meth.name,
            &meth.gparams,
            self.types.mt.is_some(),
        );
        let ecj = self.sources.options.ecj.active;
        let not_concrete = Flags(Flags::ABSTRACT.0 | if ecj { 0 } else { Flags::DEFAULT.0 });
        for level in levels {
            self.level_members(level);
            let declared = self.level_declared(level);
            declared.candidates(&query, found);
            if !ecj && found.len() > 1 {
                found.reverse();
            }
            let mut best = None;
            for &i in found.iter() {
                let cand = &declared.list[i as usize];
                if !cand.flags.contains(Flags::SYNTHETIC)
                    && self.overrides_checked(cand, meth, origin)
                {
                    best = Some(cand);
                    if !cand.flags.intersects(not_concrete) {
                        break;
                    }
                }
            }
            if best.is_some() {
                return best;
            }
        }
        None
    }

    fn raw_superclass(&self, origin: ClassId) -> Option<ClassId> {
        self.types
            .mt
            .filter(|_| !self.sources.options.ecj.active)
            .and_then(|mt| self.sources.bridges.raw_superclass(self.model, mt, origin))
    }

    fn levels(&self, origin: ClassId) -> Vec<Level> {
        let mut levels: Vec<Level> = Vec::new();
        let mut c = Some(origin);
        while let Some(id) = c {
            if levels.iter().any(|level| level.class == id) {
                break;
            }
            levels.push(Level {
                class: id,
                source: self.sources.class_index(id).is_some(),
                declared_only: id == origin || self.translated_later(id, origin),
                declared: OnceCell::new(),
                members: OnceCell::new(),
            });
            c = self.superclass(id);
        }
        levels
    }

    fn translated_later(&self, class: ClassId, origin: ClassId) -> bool {
        match (self.order.get(&class), self.order.get(&origin)) {
            (Some(c), Some(o)) => c > o,
            _ => false,
        }
    }

    fn note_taint(&self, level: &Level, origin: ClassId) {
        if level.declared_only || !level.source {
            return;
        }
        let id = level.class;
        if self.active.borrow().contains(&id)
            || self
                .computed_tainted
                .borrow()
                .get(&id)
                .copied()
                .unwrap_or(false)
            || (self
                .sources
                .bridges
                .saw_cycle
                .load(std::sync::atomic::Ordering::Relaxed)
                && self.is_subclass(id, origin))
        {
            self.tainted.set(self.tainted.get() + 1);
        }
    }

    fn binary_implementation(
        &self,
        meth: &M,
        origin: ClassId,
        levels: &[Level],
        own: &[(M, M)],
    ) -> Option<(ClassId, Symbol)> {
        let accepted = |cand: &M| {
            cand.owner == meth.owner
                || (self.overridable_in(meth, cand.owner)
                    && self.is_subclass(cand.owner, meth.owner))
                || (!cand.flags.contains(Flags::ABSTRACT)
                    && self.overridable_in(meth, origin)
                    && self.is_member_of(cand, origin))
        };
        for (depth, level) in levels.iter().enumerate() {
            self.note_taint(level, origin);
            let own = if depth == 0 { own } else { &[] };
            let found = self
                .level_members(level)
                .matching(meth)
                .chain(
                    own.iter()
                        .map(|(b, _)| b)
                        .filter(|m| m.name == meth.name && m.descriptor == meth.descriptor),
                )
                .find(|cand| accepted(cand));
            if let Some(cand) = found {
                return Some((cand.owner, cand.descriptor));
            }
        }
        None
    }

    fn sites(&self, origin: ClassId) -> Sites<'_> {
        let graph = self.graph(origin);
        Sites {
            bridges: self,
            chain: FxHashSet::from_iter([origin]),
            cur: graph.0,
            in_chain: true,
            origin_ifaces: graph.1.clone(),
            seen: FxHashSet::from_iter([origin]),
            pending: Vec::new(),
        }
    }

    fn compute(&self, origin: ClassId) -> Vec<(M, M)> {
        let mut own: Vec<(M, M)> = Vec::new();
        let origin_public = self
            .model
            .complete(origin)
            .is_ok_and(|i| i.flags.contains(Flags::PUBLIC));
        let origin_interface = self.is_interface(origin);
        let levels = self.levels(origin);
        let mut found = Vec::new();
        for site in self.sites(origin) {
            let members = self.members(site);
            let inherits = self.is_subclass(origin, site);
            for meth in members.list.iter().rev() {
                if meth.flags.intersects(Flags(
                    Flags::PRIVATE.0 | Flags::STATIC.0 | Flags::SYNTHETIC.0,
                )) || meth.name == self.init
                    || meth.name == self.clinit
                    || !(inherits && self.inherited_in(meth, origin))
                {
                    continue;
                }
                let mut from = 0;
                let imp = loop {
                    let class = levels[from].class;
                    let imp = self.implementation(meth, class, &levels[from..], &mut found);
                    if imp.is_some()
                        || self.raw_superclass(class).is_none()
                        || from + 1 == levels.len()
                    {
                        break imp;
                    }
                    from += 1;
                };
                let Some(imp) = imp else {
                    continue;
                };
                let bridge = self.binary_implementation(meth, origin, &levels, &own);
                let fresh = bridge.is_none_or(|(owner, descriptor)| {
                    (owner == meth.owner && descriptor == meth.descriptor)
                        || !self.is_subclass(owner, imp.owner)
                });
                if !fresh {
                    continue;
                }
                let needed = if imp.owner == meth.owner && imp.descriptor == meth.descriptor {
                    imp.owner != origin
                        && !imp.flags.contains(Flags::FINAL)
                        && meth.flags.contains(Flags::PUBLIC)
                        && !meth.flags.contains(Flags::ABSTRACT)
                        && origin_public
                        && !self
                            .model
                            .complete(imp.owner)
                            .is_ok_and(|x| x.flags.contains(Flags::PUBLIC))
                } else {
                    bridge != Some((imp.owner, imp.descriptor))
                        && self.bridge_needed(meth, imp, origin)
                };
                if needed && !self.hidden_in(meth, origin) {
                    own.push((
                        self.make_bridge(meth, imp, origin_interface, origin),
                        imp.clone(),
                    ));
                }
            }
        }
        own
    }

    fn make_bridge(&self, meth: &M, imp: &M, origin_interface: bool, origin: ClassId) -> M {
        let mut flags = (imp.flags.0 & ACCESS) | Flags::SYNTHETIC.0 | Flags::BRIDGE.0;
        if origin_interface {
            flags |= Flags::DEFAULT.0;
        }
        M {
            owner: origin,
            id: None,
            name: meth.name,
            descriptor: meth.descriptor,
            params: meth.params.clone(),
            ret: meth.ret.clone(),
            flags: Flags(flags),
            throws: meth.throws.clone(),
            param_names: imp.param_names.clone(),
            gparams: meth.params.clone(),
            gret: meth.ret.clone(),
            tvars: Vec::new(),
        }
    }
}

pub fn bridges(
    model: &Model,
    types: &Types<'_>,
    sources: &crate::enter::Sources,
    class: ClassId,
    pos: TextSize,
) -> Vec<(MethodUnit, MemberRef)> {
    let (init, clinit) = *sources
        .bridges
        .symbols
        .get_or_init(|| (Symbol::intern("<init>"), Symbol::intern("<clinit>")));
    let b = Bridges {
        model,
        types,
        sources,
        init,
        clinit,
        declared: RefCell::new(FxHashMap::default()),
        members: RefCell::new(FxHashMap::default()),
        graph: RefCell::new(FxHashMap::default()),
        computed_tainted: RefCell::new(FxHashMap::default()),
        computed_local: RefCell::new(FxHashMap::default()),
        tainted: Cell::new(0),
        active: RefCell::new(FxHashSet::default()),
        subclass: RefCell::new(FxHashMap::default()),
        order: sources
            .bridges
            .order
            .get_or_init(|| translation_order(model, sources)),
    };
    let own = b.computed(class);
    let superclass = b.superclass(class);
    own.iter()
        .map(|(m, imp)| {
            let impl_desc = imp.descriptor;
            let impl_owner = imp.owner;
            let impl_params = impl_parameters(model, sources, imp);
            let mut locals = Vec::new();
            let mut params = Vec::new();
            for (i, p) in m.params.iter().enumerate() {
                params.push(LocalId(locals.len() as u32));
                let name = impl_params
                    .get(i)
                    .and_then(|p| p.0)
                    .or_else(|| m.param_names.get(i).copied().flatten())
                    .unwrap_or_else(|| Symbol::intern(&format!("x{i}")));
                locals.push(LocalVar {
                    name,
                    ty: p.clone(),
                    pos,
                    synthetic: true,
                    is_final: false,
                    constant: false,
                    kind: VarKind::Param,
                    annos: Vec::new(),
                    decl_annos: Vec::new(),
                });
            }
            let via_super = impl_owner != class;
            let owner = if via_super {
                superclass.unwrap_or(class)
            } else {
                class
            };
            let args = m
                .params
                .iter()
                .enumerate()
                .map(|(i, t)| Expr::new(ExprKind::Local(LocalId(i as u32)), t.clone(), pos))
                .collect();
            let call_ty = imp.ret.clone();
            let call = Expr::new(
                ExprKind::Invoke {
                    kind: if via_super {
                        InvokeKind::Special
                    } else if types.is_interface(owner) {
                        InvokeKind::Interface
                    } else {
                        InvokeKind::Virtual
                    },
                    receiver: Some(Box::new(Expr::new(ExprKind::This, Type::class(class), pos))),
                    method: MemberRef {
                        owner,
                        name: m.name,
                        descriptor: impl_desc,
                        owner_is_interface: types.is_interface(owner),
                    },
                    args,
                    thrown: Box::new([]),
                    param_types: imp.params.clone().into(),
                },
                call_ty,
                pos,
            );
            let stmt = if matches!(m.ret, Type::Void) {
                Stmt {
                    kind: StmtKind::Expr(call),
                    pos,
                }
            } else {
                Stmt {
                    kind: StmtKind::Return(Some(call)),
                    pos,
                }
            };
            let param_count = params.len();
            let target = MemberRef {
                owner: impl_owner,
                name: m.name,
                descriptor: impl_desc,
                owner_is_interface: types.is_interface(impl_owner),
            };
            let unit = MethodUnit {
                name: m.name,
                descriptor: m.descriptor,
                flags: m.flags,
                kind: MethodKind::Method,
                ret: m.ret.clone(),
                params,
                locals,
                body: Some(Block {
                    stmts: vec![stmt],
                    end: pos,
                }),
                pos,
                header_end: pos,
                body_pos: pos,
                throws: m.throws.clone(),
                signature: None,
                frame: 0,
                param_flags: (0..param_count)
                    .map(|i| {
                        let fin = impl_params.get(i).is_some_and(|p| p.1);
                        (merapi_model::Flags::SYNTHETIC.0 | if fin { Flags::FINAL.0 } else { 0 })
                            as u16
                    })
                    .collect(),
                param_names: Vec::new(),
                param_annos: Vec::new(),
            };
            (unit, target)
        })
        .collect()
}

struct Translation<'a> {
    sources: &'a crate::enter::Sources,
    children: Vec<Vec<usize>>,
    superclass: Vec<Option<usize>>,
    top: Vec<usize>,
    marked: Vec<bool>,
    flowed: Vec<bool>,
    desugared: Vec<bool>,
    order: FxHashMap<ClassId, u32>,
}

fn impl_parameters(
    model: &Model,
    sources: &crate::enter::Sources,
    imp: &M,
) -> Vec<(Option<Symbol>, bool)> {
    let Ok(info) = model.complete(imp.owner) else {
        return Vec::new();
    };
    let Some(minfo) = info
        .methods
        .iter()
        .find(|m| m.name == imp.name && m.descriptor == imp.descriptor)
    else {
        return Vec::new();
    };
    if matches!(
        model.source(imp.owner),
        merapi_model::ClassSource::Source(_)
    ) {
        minfo
            .parameters
            .iter()
            .map(|p| (p.name, p.flags.contains(Flags::FINAL)))
            .collect()
    } else if sources.options.save_parameter_names {
        model
            .class_file_parameter_names(imp.owner, minfo)
            .into_iter()
            .map(|(n, f)| (Some(n), f))
            .collect()
    } else {
        Vec::new()
    }
}

fn translation_order(model: &Model, sources: &crate::enter::Sources) -> FxHashMap<ClassId, u32> {
    use crate::enter::NestKind;
    let classes = sources.classes();
    let n = classes.len();
    let mut children = vec![Vec::new(); n];
    let mut top = vec![0; n];
    for (i, c) in classes.iter().enumerate() {
        match c.outer {
            Some(o) => {
                children[o].push(i);
                top[i] = top[o];
            }
            None => top[i] = i,
        }
    }
    let mut superclass: Vec<Option<usize>> = classes
        .iter()
        .enumerate()
        .map(|(index, c)| {
            if !c.supported {
                return None;
            }
            match c.kind {
                NestKind::Anonymous => sources.anon_super(index),
                NestKind::Local | NestKind::Member if sources.inside_anonymous(index) => {
                    sources.superclass_before_attribution(model, index)
                }
                NestKind::Local => sources
                    .supers(model, index)
                    .superclass
                    .clone()
                    .and_then(|t| t.class_id()),
                NestKind::Top | NestKind::Member => model.complete(c.id).ok()?.superclass_id(),
            }
            .and_then(|s| nearest_source(model, sources, s))
        })
        .collect();
    cut_cycles(&mut superclass);
    let mut t = Translation {
        sources,
        children,
        superclass,
        top,
        marked: vec![false; n],
        flowed: vec![false; n],
        desugared: vec![false; n],
        order: FxHashMap::default(),
    };
    for (i, c) in classes.iter().enumerate() {
        if c.outer.is_none() && c.supported {
            t.flowed[i] = true;
            t.desugar(i);
        }
    }
    t.order
}

fn nearest_source(model: &Model, sources: &crate::enter::Sources, class: ClassId) -> Option<usize> {
    let mut seen = FxHashSet::default();
    let mut class = class;
    loop {
        if let Some(index) = sources.class_index(class) {
            return Some(index);
        }
        if !seen.insert(class) {
            return None;
        }
        class = model.complete(class).ok()?.superclass_id()?;
    }
}

fn cut_cycles(superclass: &mut [Option<usize>]) {
    let mut walk = vec![usize::MAX; superclass.len()];
    for start in 0..superclass.len() {
        let mut at = start;
        while walk[at] == usize::MAX {
            walk[at] = start;
            match superclass[at] {
                Some(next) => at = next,
                None => break,
            }
        }
        while walk[at] == start
            && let Some(next) = superclass[at].take()
        {
            at = next;
        }
    }
}

impl Translation<'_> {
    fn desugar(&mut self, env: usize) {
        if self.desugared[env] {
            return;
        }
        let mut deps = Vec::new();
        self.scan(env, env, &mut deps);
        for d in deps {
            if !self.flowed[d] {
                self.flowed[d] = true;
                self.desugar(d);
            }
        }
        if self.desugared[env] {
            return;
        }
        self.desugared[env] = true;
        self.translate(env);
    }

    fn scan(&self, env: usize, class: usize, deps: &mut Vec<usize>) {
        let mut st = self.superclass[class];
        while let Some(s) = st {
            let outermost = self.top[s];
            if outermost != env {
                if !deps.contains(&outermost) {
                    deps.push(outermost);
                    self.scan(env, outermost, deps);
                }
                break;
            }
            st = self.superclass[s];
        }
        for &c in &self.children[class] {
            self.scan(env, c, deps);
        }
    }

    fn translate(&mut self, class: usize) {
        if let Some(s) = self.superclass[class] {
            self.translate(s);
        }
        if self.marked[class] {
            return;
        }
        self.marked[class] = true;
        for i in 0..self.children[class].len() {
            let c = self.children[class][i];
            self.translate(c);
        }
        let next = self.order.len() as u32;
        self.order.insert(self.sources.classes()[class].id, next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexed_candidates_match_linear_scan_at_overload_threshold() {
        let name = Symbol::intern("pick");
        let other = Symbol::intern("other");
        let missing = Symbol::intern("absent");
        for count in [0, 1, SCANNED_METHODS, SCANNED_METHODS + 1] {
            let methods: Vec<_> = (0..count)
                .flat_map(|i| [(other, vec![]), (name, vec![Type::Null; i % 3])])
                .collect();
            let signature = |i: usize| (methods[i].0, methods[i].1.as_slice());
            let index = MethodIndex::new((0..methods.len()).map(signature));
            let mut found = vec![u32::MAX];
            for name in [name, other, missing] {
                for by_shape in [false, true] {
                    let query = Query {
                        name,
                        params: &[Type::Null],
                        by_shape,
                    };
                    index.candidates(&query, signature, &mut found);
                    let expected: Vec<_> = methods
                        .iter()
                        .enumerate()
                        .filter(|(_, (n, params))| query.admits(*n, params))
                        .map(|(i, _)| i as u32)
                        .collect();
                    assert_eq!(found, expected);
                }
            }
        }
    }
}
