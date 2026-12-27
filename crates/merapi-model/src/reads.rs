use std::cell::{Cell, RefCell};
use std::hash::Hash;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use parking_lot::RwLock;
use rustc_hash::FxHashMap;

use crate::ids::ClassId;
use crate::model::{Model, ReadUnit};

const SCANNED_READS: usize = 24;

thread_local! {
    static LOGGING: Cell<u32> = const { Cell::new(0) };
    static OWN: Cell<Option<u32>> = const { Cell::new(None) };
    static PROBES: Cell<u32> = const { Cell::new(0) };
    static PEEKING: Cell<bool> = const { Cell::new(false) };
    static LOGS: RefCell<Vec<(u32, Vec<ClassId>)>> = const { RefCell::new(Vec::new()) };
}

#[derive(Clone)]
pub struct Reads(Option<Arc<ReadSet>>);

struct ReadSet {
    classes: Box<[ClassId]>,
    noted: AtomicU64,
}

struct Entries<K, V> {
    values: FxHashMap<K, V>,
    reads: FxHashMap<K, Reads>,
}

pub struct ReadCache<K, V>(RwLock<Entries<K, V>>);

impl<K, V> Default for ReadCache<K, V> {
    fn default() -> ReadCache<K, V> {
        ReadCache(RwLock::new(Entries {
            values: FxHashMap::default(),
            reads: FxHashMap::default(),
        }))
    }
}

#[must_use]
pub struct OwnReads {
    outer: Option<u32>,
    _read: ReadUnit,
}

impl OwnReads {
    pub fn enter(model: &Model, index: usize) -> Option<OwnReads> {
        if !model.completes_headers() {
            return None;
        }
        Some(OwnReads {
            outer: OWN.replace(Some(PROBES.with(Cell::get))),
            _read: ReadUnit::enter_phase(model, 4, index),
        })
    }
}

impl Drop for OwnReads {
    fn drop(&mut self) {
        OWN.set(self.outer);
    }
}

struct Probe;

impl Drop for Probe {
    fn drop(&mut self) {
        PROBES.with(|probes| probes.set(probes.get() - 1));
    }
}

pub(crate) fn noting(speculating: bool) -> bool {
    match OWN.get() {
        Some(probes) => PROBES.get() == probes,
        None => !speculating && PROBES.get() == 0,
    }
}

impl Model {
    pub fn probe<R>(&self, look: impl FnOnce() -> R) -> R {
        PROBES.with(|probes| probes.set(probes.get() + 1));
        let _probe = Probe;
        look()
    }
}

#[inline]
pub(crate) fn log_read(class: ClassId) {
    if LOGGING.with(Cell::get) != 0 {
        log_read_slow(class);
    }
}

#[cold]
#[inline(never)]
fn log_read_slow(class: ClassId) {
    LOGS.with(|logs| {
        if let Some((probes, log)) = logs.borrow_mut().last_mut()
            && PROBES.with(Cell::get) == *probes
            && log.last() != Some(&class)
        {
            log.push(class);
        }
    });
}

pub(crate) struct Log;

pub(crate) struct Peek(bool);

impl Peek {
    pub(crate) fn start() -> Peek {
        Peek(PEEKING.replace(true))
    }
}

impl Drop for Peek {
    fn drop(&mut self) {
        PEEKING.set(self.0);
    }
}

pub(crate) fn peeking() -> bool {
    PEEKING.get()
}

impl Log {
    pub(crate) fn start() -> Log {
        LOGS.with(|logs| logs.borrow_mut().push((PROBES.with(Cell::get), Vec::new())));
        LOGGING.with(|logging| logging.set(logging.get() + 1));
        Log
    }

    pub(crate) fn finish(self) -> Vec<ClassId> {
        let log = LOGS.with(|logs| {
            let mut logs = logs.borrow_mut();
            logs.last_mut().map(|(_, log)| std::mem::take(log))
        });
        drop(self);
        let mut read = log.unwrap_or_default();
        if read.len() <= SCANNED_READS {
            let mut kept = 0;
            for i in 0..read.len() {
                if !read[..kept].contains(&read[i]) {
                    read[kept] = read[i];
                    kept += 1;
                }
            }
            read.truncate(kept);
        } else {
            let mut seen = rustc_hash::FxHashSet::default();
            read.retain(|&class| seen.insert(class));
        }
        read
    }
}

impl Drop for Log {
    fn drop(&mut self) {
        LOGGING.with(|logging| logging.set(logging.get() - 1));
        LOGS.with(|logs| {
            let mut logs = logs.borrow_mut();
            logs.pop();
        });
    }
}

fn logged<R>(compute: impl FnOnce() -> R) -> (R, Vec<ClassId>) {
    let log = Log::start();
    let result = compute();
    (result, log.finish())
}

impl Model {
    #[inline(never)]
    fn replay(&self, reads: &ReadSet) {
        let at = self.noting_key();
        let noted = reads.noted.load(Ordering::Relaxed);
        match at.filter(|&at| at < noted) {
            Some(at) => {
                for &class in &reads.classes {
                    let _ = self.complete(class);
                }
                reads.noted.fetch_min(at, Ordering::Relaxed);
            }
            None => reads.classes.iter().for_each(|&class| log_read(class)),
        }
    }
}

impl<K: Clone + Eq + Hash, V: Clone> ReadCache<K, V> {
    #[inline]
    pub fn get(&self, model: &Model, key: &K) -> Option<V> {
        self.get_with(model, key, V::clone)
    }

    #[inline]
    pub fn get_with<R>(&self, model: &Model, key: &K, take: impl FnOnce(&V) -> R) -> Option<R> {
        let entries = self.0.read();
        let value = entries.values.get(key)?;
        if !model.completion_reads_tracked() {
            return Some(take(value));
        }
        let reads = &entries.reads.get(key)?.0;
        let value = take(value);
        let Some(reads) = reads else {
            return Some(value);
        };
        if reads.noted.load(Ordering::Relaxed) <= model.current_read_key()
            && LOGGING.with(Cell::get) == 0
        {
            return Some(value);
        }
        let reads = reads.clone();
        drop(entries);
        model.replay(&reads);
        Some(value)
    }

    #[inline]
    pub fn get_or_compute(&self, model: &Model, key: K, compute: impl FnOnce() -> V) -> V {
        if !model.completion_reads_tracked() {
            let value = compute();
            self.insert(key, value.clone(), None);
            return value;
        }
        let (value, classes) = logged(compute);
        self.insert(key, value.clone(), Some(model.cached_reads(classes)));
        value
    }

    pub fn insert(&self, key: K, value: V, reads: Option<Reads>) {
        let mut entries = self.0.write();
        if let Some(reads) = reads {
            entries.reads.insert(key.clone(), reads);
        }
        entries.values.insert(key, value);
    }
}

impl Model {
    pub fn logged_reads<R>(&self, compute: impl FnOnce() -> R) -> (R, Option<Reads>) {
        if !self.completion_reads_tracked() {
            return (compute(), None);
        }
        let (result, classes) = logged(compute);
        (result, Some(self.cached_reads(classes)))
    }

    fn cached_reads(&self, classes: Vec<ClassId>) -> Reads {
        if classes.is_empty() {
            return Reads(None);
        }
        for &class in &classes {
            log_read(class);
        }
        let classes = classes.into_boxed_slice();
        let noted = AtomicU64::new(self.noting_key().unwrap_or(u64::MAX));
        Reads(Some(Arc::new(ReadSet { classes, noted })))
    }
}
