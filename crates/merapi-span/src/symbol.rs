use std::fmt;
use std::hash::BuildHasher;
use std::num::NonZeroU32;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};

use parking_lot::{Mutex, RwLock};
use rustc_hash::{FxBuildHasher, FxHashMap};

const SHARDS: usize = 64;
const FIRST_BUCKET: u32 = 5;
const BUCKETS: usize = 28;

struct Interner {
    shards: Box<[RwLock<FxHashMap<&'static str, Symbol>>]>,
    buckets: [AtomicPtr<AtomicPtr<&'static str>>; BUCKETS],
    next: AtomicU32,
    grow: Mutex<()>,
}

static INTERNER: LazyLock<Interner> = LazyLock::new(|| Interner {
    shards: (0..SHARDS)
        .map(|_| RwLock::new(FxHashMap::default()))
        .collect(),
    buckets: std::array::from_fn(|_| AtomicPtr::new(std::ptr::null_mut())),
    next: AtomicU32::new(0),
    grow: Mutex::new(()),
});

fn locate(index: u32) -> (usize, usize) {
    let shifted = u64::from(index) + (1 << FIRST_BUCKET);
    let bucket = 63 - shifted.leading_zeros() - FIRST_BUCKET;
    let offset = shifted - (1u64 << (bucket + FIRST_BUCKET));
    (bucket as usize, offset as usize)
}

fn bucket_len(bucket: usize) -> usize {
    1usize << (bucket as u32 + FIRST_BUCKET)
}

impl Interner {
    fn bucket(&self, bucket: usize) -> *mut AtomicPtr<&'static str> {
        let ptr = self.buckets[bucket].load(Ordering::Acquire);
        if !ptr.is_null() {
            return ptr;
        }
        let _guard = self.grow.lock();
        let ptr = self.buckets[bucket].load(Ordering::Acquire);
        if !ptr.is_null() {
            return ptr;
        }
        let slots: Box<[AtomicPtr<&'static str>]> = (0..bucket_len(bucket))
            .map(|_| AtomicPtr::new(std::ptr::null_mut()))
            .collect();
        let ptr = Box::leak(slots).as_mut_ptr();
        self.buckets[bucket].store(ptr, Ordering::Release);
        ptr
    }

    fn intern(&self, text: &str) -> Symbol {
        let hash = FxBuildHasher.hash_one(text);
        let shard = &self.shards[(hash >> 58) as usize % SHARDS];
        if let Some(&symbol) = shard.read().get(text) {
            return symbol;
        }
        let mut map = shard.write();
        if let Some(&symbol) = map.get(text) {
            return symbol;
        }
        let index = self.next.fetch_add(1, Ordering::Relaxed);
        let text: &'static str = Box::leak(text.to_owned().into_boxed_str());
        let (bucket, offset) = locate(index);
        let slots = self.bucket(bucket);
        let entry: *mut &'static str = Box::leak(Box::new(text));
        unsafe { (*slots.add(offset)).store(entry, Ordering::Release) };
        let symbol = Symbol(NonZeroU32::new(index + 1).expect("symbol table overflow"));
        map.insert(text, symbol);
        symbol
    }

    fn resolve(&self, symbol: Symbol) -> &'static str {
        let (bucket, offset) = locate(symbol.0.get() - 1);
        let slots = self.buckets[bucket].load(Ordering::Acquire);
        unsafe { *(*slots.add(offset)).load(Ordering::Acquire) }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Symbol(NonZeroU32);

impl Symbol {
    pub fn intern(text: &str) -> Symbol {
        INTERNER.intern(text)
    }

    pub fn as_str(self) -> &'static str {
        INTERNER.resolve(self)
    }
}

impl fmt::Debug for Symbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.as_str())
    }
}

impl fmt::Display for Symbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<&str> for Symbol {
    fn from(text: &str) -> Symbol {
        Symbol::intern(text)
    }
}

#[cfg(test)]
mod tests {
    use super::{Symbol, locate};

    #[test]
    fn interning_is_stable() {
        let a = Symbol::intern("java.lang.Object");
        let b = Symbol::intern("java.lang.Object");
        let c = Symbol::intern("java.lang.String");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.as_str(), "java.lang.Object");
    }

    #[test]
    fn interning_from_threads() {
        let symbols: Vec<Symbol> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..8)
                .map(|_| scope.spawn(|| Symbol::intern("shared")))
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        assert!(symbols.windows(2).all(|w| w[0] == w[1]));
    }

    #[test]
    fn many_symbols_resolve() {
        let symbols: Vec<(String, Symbol)> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..4)
                .map(|t| {
                    scope.spawn(move || {
                        (0..5000)
                            .map(|i| {
                                let s = format!("many_{t}_{i}");
                                let sym = Symbol::intern(&s);
                                (s, sym)
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            handles
                .into_iter()
                .flat_map(|h| h.join().unwrap())
                .collect()
        });
        for (s, sym) in &symbols {
            assert_eq!(sym.as_str(), s);
            assert_eq!(Symbol::intern(s), *sym);
        }
    }

    #[test]
    fn locate_covers_buckets() {
        assert_eq!(locate(0), (0, 0));
        assert_eq!(locate(31), (0, 31));
        assert_eq!(locate(32), (1, 0));
        assert_eq!(locate(95), (1, 63));
        assert_eq!(locate(96), (2, 0));
    }
}
