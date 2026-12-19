use std::cell::{Cell, RefCell};
use std::sync::Arc;

use merapi_model::{ClassId, Flags, MethodId, Model, Type};
use merapi_span::{Symbol, TextSize};
use rustc_hash::{FxHashMap, FxHashSet};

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

type Shared<V> = parking_lot::RwLock<FxHashMap<ClassId, Arc<V>>>;

type Computed = Arc<Vec<(M, M)>>;
type ComputedMap = FxHashMap<ClassId, Computed>;

type Graph = (Option<ClassId>, Vec<ClassId>);

type VerdictKey = (MethodId, MethodId, ClassId, bool);
type VerdictMap = FxHashMap<VerdictKey, (u64, bool)>;

#[derive(Default)]
pub(crate) struct BridgeCache {
    declared: Shared<Vec<M>>,
    members: Shared<Vec<M>>,
    computed: Shared<Vec<(M, M)>>,
    graph: Shared<Graph>,
    saw_cycle: std::sync::atomic::AtomicBool,
    order: std::sync::OnceLock<FxHashMap<ClassId, u32>>,
    verdicts: parking_lot::RwLock<VerdictMap>,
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
        let key = (a, b, origin, check_result);
        if let Some(&(epoch, value)) = self.verdicts.read().get(&key)
            && epoch == failures
        {
            return value;
        }
        let value = types.overrides(a, b, origin, check_result);
        if !model.completion_reads_tracked() && merapi_model::transient_failures() == failures {
            let mut verdicts = self.verdicts.write();
            if verdicts.len() < (1 << 16) || verdicts.contains_key(&key) {
                verdicts.insert(key, (failures, value));
            }
        }
        value
    }
}

fn shared_get<V>(map: &Shared<V>, c: ClassId) -> Option<Arc<V>> {
    map.read().get(&c).map(Arc::clone)
}

fn shared_put<V>(map: &Shared<V>, c: ClassId, v: &Arc<V>) {
    map.write().entry(c).or_insert_with(|| Arc::clone(v));
}

struct MembersWithOwn<'o> {
    base: Arc<Vec<M>>,
    own: &'o [(M, M)],
}

impl MembersWithOwn<'_> {
    fn iter(&self) -> impl Iterator<Item = &M> {
        self.base.iter().chain(self.own.iter().map(|(b, _)| b))
    }
}

struct Bridges<'a> {
    model: &'a Model,
    types: &'a Types<'a>,
    sources: &'a crate::enter::Sources,
    init: Symbol,
    clinit: Symbol,
    declared: RefCell<FxHashMap<ClassId, Arc<Vec<M>>>>,
    members: RefCell<FxHashMap<ClassId, Arc<Vec<M>>>>,
    graph: RefCell<FxHashMap<ClassId, Arc<Graph>>>,
    computed_tainted: RefCell<FxHashMap<ClassId, bool>>,
    computed_local: RefCell<ComputedMap>,
    verdicts: RefCell<FxHashMap<(MethodId, MethodId, ClassId, bool), bool>>,
    tainted: Cell<u64>,
    active: RefCell<FxHashSet<ClassId>>,
    subclass: RefCell<FxHashMap<(ClassId, ClassId), bool>>,
    order: &'a FxHashMap<ClassId, u32>,
}

const ACCESS: u32 = Flags::PUBLIC.0 | Flags::PRIVATE.0 | Flags::PROTECTED.0;

struct Sites<'a> {
    bridges: &'a Bridges<'a>,
    origin: ClassId,
    chain: FxHashSet<ClassId>,
    cur: Option<ClassId>,
    cur_node: ClassId,
    cur_started: bool,
    in_chain: bool,
    origin_ifaces: Option<Vec<ClassId>>,
    origin_idx: usize,
    dfs_path: Vec<ClassId>,
    dfs_set: FxHashSet<ClassId>,
    dfs_frames: Vec<(Vec<ClassId>, usize)>,
    dfs_pending: Option<ClassId>,
    dfs_active: bool,
}

impl Sites<'_> {
    fn start_dfs(&mut self, top: ClassId) {
        self.dfs_path.clear();
        self.dfs_path.push(self.origin);
        self.dfs_set.clear();
        self.dfs_set.insert(self.origin);
        self.dfs_frames.clear();
        self.dfs_pending = Some(top);
        self.dfs_active = true;
    }

    fn next_dfs(&mut self) -> Option<ClassId> {
        loop {
            if let Some(c) = self.dfs_pending.take() {
                if self.dfs_set.contains(&c) {
                    continue;
                }
                self.dfs_path.push(c);
                self.dfs_set.insert(c);
                let ifaces = self.bridges.interfaces(c);
                self.dfs_frames.push((ifaces, 0));
                return Some(c);
            }
            let (ifaces, idx) = self.dfs_frames.last_mut()?;
            if *idx < ifaces.len() {
                let c = ifaces[*idx];
                *idx += 1;
                self.dfs_pending = Some(c);
            } else {
                self.dfs_frames.pop();
                if let Some(popped) = self.dfs_path.pop() {
                    self.dfs_set.remove(&popped);
                }
            }
        }
    }
}

impl Iterator for Sites<'_> {
    type Item = ClassId;

    fn next(&mut self) -> Option<ClassId> {
        loop {
            if self.dfs_active {
                if let Some(c) = self.next_dfs() {
                    return Some(c);
                }
                self.dfs_active = false;
                if self.cur_started {
                    self.cur_started = false;
                    self.cur = self.bridges.superclass(self.cur_node);
                }
                continue;
            }
            if self.in_chain {
                let Some(s) = self.cur else {
                    self.in_chain = false;
                    continue;
                };
                if self.chain.contains(&s) {
                    self.in_chain = false;
                    continue;
                }
                self.chain.insert(s);
                self.cur_node = s;
                self.cur_started = true;
                self.start_dfs(s);
                continue;
            }
            let ifaces = self
                .origin_ifaces
                .get_or_insert_with(|| self.bridges.interfaces(self.origin));
            if self.origin_idx >= ifaces.len() {
                return None;
            }
            let i = ifaces[self.origin_idx];
            self.origin_idx += 1;
            self.start_dfs(i);
        }
    }
}

impl Bridges<'_> {
    fn shared(&self) -> Option<&BridgeCache> {
        self.types.mt.is_some().then_some(&self.sources.bridges)
    }

    fn declared(&self, c: ClassId) -> Arc<Vec<M>> {
        if let Some(v) = self.declared.borrow().get(&c) {
            return Arc::clone(v);
        }
        let v = match self.shared().and_then(|s| shared_get(&s.declared, c)) {
            Some(v) => v,
            None => {
                let (completed, members) = self.declared_uncached(c);
                let v = Arc::new(members);
                if completed && let Some(s) = self.shared() {
                    shared_put(&s.declared, c, &v);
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
            && let Some(v) = shared_get(&s.computed, c)
        {
            self.computed_tainted.borrow_mut().insert(c, false);
            self.computed_local.borrow_mut().insert(c, Arc::clone(&v));
            return v;
        }
        let before = self.tainted.get();
        self.active.borrow_mut().insert(c);
        let v = Arc::new(self.compute(c));
        self.active.borrow_mut().remove(&c);
        let tainted = self.tainted.get() != before;
        self.computed_tainted.borrow_mut().insert(c, tainted);
        if !tainted {
            if let Some(s) = self.shared() {
                shared_put(&s.computed, c, &v);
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

    fn members(&self, c: ClassId) -> Arc<Vec<M>> {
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
        let v = match self.shared().and_then(|s| shared_get(&s.members, c)) {
            Some(v) => v,
            None => {
                let before = self.tainted.get();
                let mut out = (*self.declared(c)).clone();
                out.extend(self.computed(c).iter().map(|(b, _)| b.clone()));
                let v = Arc::new(out);
                if self.tainted.get() == before
                    && let Some(s) = self.shared()
                {
                    shared_put(&s.members, c, &v);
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
        if let Some(v) = shared_get(&self.sources.bridges.graph, c) {
            self.graph.borrow_mut().insert(c, Arc::clone(&v));
            return v;
        }
        let Ok(info) = self.model.complete(c) else {
            return Arc::new((None, Vec::new()));
        };
        let v = Arc::new((
            info.superclass_id(),
            info.interfaces.iter().filter_map(Type::class_id).collect(),
        ));
        shared_put(&self.sources.bridges.graph, c, &v);
        self.graph.borrow_mut().insert(c, Arc::clone(&v));
        v
    }

    fn superclass(&self, c: ClassId) -> Option<ClassId> {
        self.graph(c).0
    }

    fn interfaces(&self, c: ClassId) -> Vec<ClassId> {
        self.graph(c).1.clone()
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

    fn inherited_in(&self, m: &M, c: ClassId) -> bool {
        let f = m.flags;
        if f.contains(Flags::PUBLIC) {
            true
        } else if f.contains(Flags::PRIVATE) {
            m.owner == c
        } else if f.contains(Flags::PROTECTED) {
            !self.is_interface(c)
        } else {
            self.same_package(m.owner, c) && !self.is_interface(c)
        }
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
        m.owner == c || (self.is_subclass(c, m.owner) && self.inherited_in(m, c))
    }

    fn overrides_at(
        &self,
        mt: &merapi_types::Types<'_>,
        a: MethodId,
        b: MethodId,
        origin: ClassId,
        check_result: bool,
    ) -> bool {
        if self.model.completion_reads_tracked() {
            return mt.overrides(a, b, origin, check_result);
        }
        let key = (a, b, origin, check_result);
        if let Some(&found) = self.verdicts.borrow().get(&key) {
            return found;
        }
        let failures = merapi_model::transient_failures();
        let v = self
            .sources
            .bridges
            .overrides(self.model, mt, a, b, origin, check_result);
        if merapi_model::transient_failures() == failures {
            self.verdicts.borrow_mut().insert(key, v);
        }
        v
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
        if let (Some(mt), Some(a), Some(b)) = (self.types.mt, m.id, other.id) {
            return self.overrides_at(mt, a, b, origin, false);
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
            return a == b || self.overrides_at(mt, a, b, origin, true);
        }
        self.overrides(m, other, origin) && self.return_ok(m, other, origin)
    }

    fn return_ok(&self, m: &M, other: &M, origin: ClassId) -> bool {
        let a = self.ret_in(m, origin);
        let b = self.ret_in(other, origin);
        a == b || (a.is_reference() && b.is_reference() && self.types.is_subtype(&a, &b))
    }

    fn implementation(&self, meth: &M, origin: ClassId) -> Option<M> {
        let mut c = Some(origin);
        while let Some(id) = c {
            let members = if id == origin || self.translated_later(id, origin) {
                self.declared(id)
            } else {
                self.members(id)
            };
            let mut best = None;
            for cand in members.iter().filter(|m| {
                m.name == meth.name
                    && m.params.len() == meth.params.len()
                    && !m.flags.intersects(Flags(Flags::SYNTHETIC.0))
            }) {
                if self.overrides_checked(cand, meth, origin) {
                    best = Some(cand.clone());
                    if !cand.flags.contains(Flags::ABSTRACT) {
                        break;
                    }
                }
            }
            if best.is_some() {
                return best;
            }
            c = self.superclass(id);
        }
        None
    }

    fn translated_later(&self, class: ClassId, origin: ClassId) -> bool {
        match (self.order.get(&class), self.order.get(&origin)) {
            (Some(c), Some(o)) => c > o,
            _ => false,
        }
    }

    fn binary_implementation(&self, meth: &M, origin: ClassId, own: &[(M, M)]) -> Option<M> {
        let mut c = Some(origin);
        while let Some(id) = c {
            let members = if id == origin {
                MembersWithOwn {
                    base: self.declared(id),
                    own,
                }
            } else if self.translated_later(id, origin) {
                MembersWithOwn {
                    base: self.declared(id),
                    own: &[],
                }
            } else {
                if self.sources.class_index(id).is_some()
                    && (self.active.borrow().contains(&id)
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
                            && self.is_subclass(id, origin)))
                {
                    self.tainted.set(self.tainted.get() + 1);
                }
                MembersWithOwn {
                    base: self.members(id),
                    own: &[],
                }
            };
            for cand in members
                .iter()
                .filter(|m| m.name == meth.name && m.descriptor == meth.descriptor)
            {
                if cand.owner == meth.owner {
                    return Some(cand.clone());
                }
                let direct = self.overridable_in(meth, cand.owner)
                    && self.is_subclass(cand.owner, meth.owner);
                let inherited = !cand.flags.contains(Flags::ABSTRACT)
                    && self.overridable_in(meth, origin)
                    && self.is_member_of(cand, origin);
                if direct || inherited {
                    return Some(cand.clone());
                }
            }
            c = self.superclass(id);
        }
        None
    }

    fn sites(&self, origin: ClassId) -> Sites<'_> {
        Sites {
            bridges: self,
            origin,
            chain: FxHashSet::from_iter([origin]),
            cur: self.superclass(origin),
            cur_node: origin,
            cur_started: false,
            in_chain: true,
            origin_ifaces: None,
            origin_idx: 0,
            dfs_path: Vec::new(),
            dfs_set: FxHashSet::default(),
            dfs_frames: Vec::new(),
            dfs_pending: None,
            dfs_active: false,
        }
    }

    fn compute(&self, origin: ClassId) -> Vec<(M, M)> {
        let mut own: Vec<(M, M)> = Vec::new();
        let origin_public = self
            .model
            .complete(origin)
            .is_ok_and(|i| i.flags.contains(Flags::PUBLIC));
        let origin_interface = self.is_interface(origin);
        for site in self.sites(origin) {
            let members = self.members(site);
            for meth in members.iter().rev() {
                if meth.flags.intersects(Flags(
                    Flags::PRIVATE.0 | Flags::STATIC.0 | Flags::SYNTHETIC.0,
                )) || meth.name == self.init
                    || meth.name == self.clinit
                    || !self.is_member_of(meth, origin)
                {
                    continue;
                }
                let imp = self.implementation(meth, origin);
                if imp.is_none() {
                    continue;
                }
                let bridge = self.binary_implementation(meth, origin, &own);
                let fresh = match (&bridge, &imp) {
                    (None, _) => true,
                    (Some(b), _) if b.owner == meth.owner && b.descriptor == meth.descriptor => {
                        true
                    }
                    (Some(b), Some(i)) => !self.is_subclass(b.owner, i.owner),
                    _ => false,
                };
                if !fresh {
                    continue;
                }
                let same = |a: &M, b: &M| a.owner == b.owner && a.descriptor == b.descriptor;
                match &imp {
                    Some(i)
                        if !bridge.as_ref().is_some_and(|b| same(b, i))
                            && !same(i, meth)
                            && self.bridge_needed(meth, i, origin) =>
                    {
                        own.push((
                            self.make_bridge(meth, i, origin_interface, origin),
                            i.clone(),
                        ));
                    }
                    Some(i)
                        if same(i, meth)
                            && i.owner != origin
                            && !i.flags.contains(Flags::FINAL)
                            && meth.flags.contains(Flags::PUBLIC)
                            && !meth.flags.contains(Flags::ABSTRACT)
                            && origin_public
                            && !self
                                .model
                                .complete(i.owner)
                                .is_ok_and(|x| x.flags.contains(Flags::PUBLIC)) =>
                    {
                        own.push((
                            self.make_bridge(meth, i, origin_interface, origin),
                            i.clone(),
                        ));
                    }
                    _ => {}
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
        verdicts: RefCell::new(FxHashMap::default()),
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
    let superclass = classes
        .iter()
        .enumerate()
        .map(|(index, c)| {
            if !c.supported {
                return None;
            }
            match c.kind {
                NestKind::Anonymous => sources
                    .anon_super(index)
                    .and_then(|s| sources.class_index(s)),
                NestKind::Local => sources
                    .supers(model, index)
                    .superclass
                    .clone()
                    .and_then(|t| t.class_id())
                    .and_then(|s| sources.class_index(s)),
                NestKind::Top | NestKind::Member => {
                    let s = model.complete(c.id).ok()?.superclass_id()?;
                    sources.class_index(s)
                }
            }
        })
        .collect();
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
