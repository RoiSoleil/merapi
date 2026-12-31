use std::fmt;
use std::hash::BuildHasher;
use std::num::NonZeroU32;
use std::ptr;
use std::sync::atomic::{AtomicPtr, AtomicU32, AtomicUsize, Ordering};

use parking_lot::Mutex;
use rustc_hash::FxBuildHasher;

const SHARDS: usize = 64;
const INITIAL_CAPACITY: usize = 32;
const PAGE_SHIFT: u32 = 10;
const PAGE_SIZE: usize = 1 << PAGE_SHIFT;
const PAGE_MASK: usize = PAGE_SIZE - 1;
const PAGE_COUNT: usize = 65536;
const MAX_SYMBOLS: usize = PAGE_SIZE * PAGE_COUNT;

struct TextSlot {
    ptr: AtomicPtr<u8>,
    len: AtomicUsize,
}

struct TextPage {
    slots: [TextSlot; PAGE_SIZE],
}

struct Entry {
    hash: u64,
    text: &'static str,
    symbol: Symbol,
}

struct Table {
    slots: Box<[AtomicPtr<Entry>]>,
}

impl Table {
    fn new(capacity: usize) -> *mut Table {
        let slots: Box<[AtomicPtr<Entry>]> = (0..capacity)
            .map(|_| AtomicPtr::new(ptr::null_mut()))
            .collect();
        Box::into_raw(Box::new(Table { slots }))
    }
}

struct Shard {
    table: AtomicPtr<Table>,
    count: Mutex<usize>,
}

struct Interner {
    shards: [Shard; SHARDS],
    pages: [AtomicPtr<TextPage>; PAGE_COUNT],
    next: AtomicU32,
    grow: Mutex<()>,
}

static INTERNER: Interner = Interner {
    shards: [const {
        Shard {
            table: AtomicPtr::new(ptr::null_mut()),
            count: Mutex::new(0),
        }
    }; SHARDS],
    pages: [const { AtomicPtr::new(ptr::null_mut()) }; PAGE_COUNT],
    next: AtomicU32::new(0),
    grow: Mutex::new(()),
};

#[inline]
fn text_eq(a: &str, b: &str) -> bool {
    let a = a.as_bytes();
    let b = b.as_bytes();
    let len = a.len();
    if len != b.len() {
        return false;
    }
    if len > 32 {
        return a == b;
    }
    if len >= 16 {
        let a0 = u128::from_ne_bytes(a[..16].try_into().unwrap());
        let b0 = u128::from_ne_bytes(b[..16].try_into().unwrap());
        let a1 = u128::from_ne_bytes(a[len - 16..].try_into().unwrap());
        let b1 = u128::from_ne_bytes(b[len - 16..].try_into().unwrap());
        return a0 == b0 && a1 == b1;
    }
    if len >= 8 {
        let a0 = u64::from_ne_bytes(a[..8].try_into().unwrap());
        let b0 = u64::from_ne_bytes(b[..8].try_into().unwrap());
        let a1 = u64::from_ne_bytes(a[len - 8..].try_into().unwrap());
        let b1 = u64::from_ne_bytes(b[len - 8..].try_into().unwrap());
        return a0 == b0 && a1 == b1;
    }
    if len >= 4 {
        let a0 = u32::from_ne_bytes(a[..4].try_into().unwrap());
        let b0 = u32::from_ne_bytes(b[..4].try_into().unwrap());
        let a1 = u32::from_ne_bytes(a[len - 4..].try_into().unwrap());
        let b1 = u32::from_ne_bytes(b[len - 4..].try_into().unwrap());
        return a0 == b0 && a1 == b1;
    }
    if len >= 2 {
        let a0 = u16::from_ne_bytes(a[..2].try_into().unwrap());
        let b0 = u16::from_ne_bytes(b[..2].try_into().unwrap());
        let a1 = u16::from_ne_bytes(a[len - 2..].try_into().unwrap());
        let b1 = u16::from_ne_bytes(b[len - 2..].try_into().unwrap());
        return a0 == b0 && a1 == b1;
    }
    len == 0 || a[0] == b[0]
}

const HASH_SEED0: u64 = 0x243f_6a88_85a3_08d3;
const HASH_SEED1: u64 = 0x1319_8a2e_0370_7344;
const HASH_MUL: u64 = 0x9e37_79b9_7f4a_7c15;

#[inline]
fn hash_text(text: &str) -> u64 {
    let bytes = text.as_bytes();
    let len = bytes.len();
    if len > 32 {
        return FxBuildHasher.hash_one(text);
    }
    if len > 16 {
        let mut h = HASH_SEED0 ^ (len as u64).wrapping_mul(HASH_MUL);
        let mut i = 0;
        while i + 8 <= len {
            let word = u64::from_ne_bytes(bytes[i..i + 8].try_into().unwrap());
            h = (h.rotate_left(5) ^ word).wrapping_mul(HASH_MUL);
            i += 8;
        }
        let tail = u64::from_ne_bytes(bytes[len - 8..].try_into().unwrap());
        h = (h.rotate_left(5) ^ tail).wrapping_mul(HASH_MUL);
        return h ^ (h >> 32);
    }
    let (a, b) = if len >= 8 {
        (
            u64::from_ne_bytes(bytes[..8].try_into().unwrap()),
            u64::from_ne_bytes(bytes[len - 8..].try_into().unwrap()),
        )
    } else if len >= 4 {
        (
            u32::from_ne_bytes(bytes[..4].try_into().unwrap()) as u64,
            u32::from_ne_bytes(bytes[len - 4..].try_into().unwrap()) as u64,
        )
    } else if len >= 2 {
        (
            u16::from_ne_bytes(bytes[..2].try_into().unwrap()) as u64,
            u16::from_ne_bytes(bytes[len - 2..].try_into().unwrap()) as u64,
        )
    } else if len == 1 {
        (u64::from(bytes[0]), 0)
    } else {
        (0, 0)
    };
    let full = ((a ^ HASH_SEED0) as u128).wrapping_mul((b ^ HASH_SEED1) as u128);
    let mixed = (full as u64) ^ ((full >> 64) as u64) ^ (len as u64);
    mixed.wrapping_mul(HASH_MUL).rotate_left(26)
}

#[inline]
unsafe fn find<'a>(table: &'a Table, hash: u64, text: &str) -> Option<&'a Entry> {
    let mask = table.slots.len() - 1;
    let mut index = (hash as usize) & mask;
    loop {
        let slot = table.slots[index].load(Ordering::Acquire);
        if slot.is_null() {
            return None;
        }
        let entry = unsafe { &*slot };
        if entry.hash == hash
            && entry.text.len() == text.len()
            && (ptr::eq(entry.text.as_ptr(), text.as_ptr()) || text_eq(entry.text, text))
        {
            return Some(entry);
        }
        index = (index + 1) & mask;
    }
}

unsafe fn insert_into(table: &Table, entry: *mut Entry) {
    let mask = table.slots.len() - 1;
    let mut index = (unsafe { (*entry).hash } as usize) & mask;
    loop {
        let slot = &table.slots[index];
        if slot.load(Ordering::Relaxed).is_null() {
            slot.store(entry, Ordering::Release);
            return;
        }
        index = (index + 1) & mask;
    }
}

impl Interner {
    fn page(&self, page_index: usize) -> *mut TextPage {
        let page = self.pages[page_index].load(Ordering::Acquire);
        if !page.is_null() {
            return page;
        }
        self.alloc_page(page_index)
    }

    #[cold]
    #[inline(never)]
    fn alloc_page(&self, page_index: usize) -> *mut TextPage {
        let _guard = self.grow.lock();
        let page = self.pages[page_index].load(Ordering::Acquire);
        if !page.is_null() {
            return page;
        }
        let page = Box::into_raw(Box::new(TextPage {
            slots: std::array::from_fn(|_| TextSlot {
                ptr: AtomicPtr::new(ptr::null_mut()),
                len: AtomicUsize::new(0),
            }),
        }));
        self.pages[page_index].store(page, Ordering::Release);
        page
    }

    #[inline]
    fn intern(&self, text: &str) -> Symbol {
        let hash = hash_text(text);
        let shard = &self.shards[((hash >> 58) as usize) & (SHARDS - 1)];
        let table = shard.table.load(Ordering::Acquire);
        if !table.is_null()
            && let Some(entry) = unsafe { find(&*table, hash, text) }
        {
            return entry.symbol;
        }
        self.intern_slow(shard, text, hash)
    }

    #[cold]
    #[inline(never)]
    fn intern_slow(&self, shard: &Shard, text: &str, hash: u64) -> Symbol {
        let mut count = shard.count.lock();
        let mut table = shard.table.load(Ordering::Acquire);
        if table.is_null() {
            table = Table::new(INITIAL_CAPACITY);
            shard.table.store(table, Ordering::Release);
        } else if let Some(entry) = unsafe { find(&*table, hash, text) } {
            return entry.symbol;
        }
        let current = unsafe { &*table };
        if (*count + 1) * 2 > current.slots.len() {
            let capacity = current.slots.len() * 2;
            let new = Table::new(capacity);
            for slot in &current.slots {
                let entry = slot.load(Ordering::Relaxed);
                if !entry.is_null() {
                    unsafe { insert_into(&*new, entry) };
                }
            }
            shard.table.store(new, Ordering::Release);
            table = new;
        }
        let index = self.next.fetch_add(1, Ordering::Relaxed);
        let index_usize = index as usize;
        if index_usize >= MAX_SYMBOLS {
            panic!("symbol table overflow");
        }
        let text: &'static str = Box::leak(text.to_owned().into_boxed_str());
        let symbol = Symbol(NonZeroU32::new(index + 1).expect("symbol table overflow"));
        let entry = Box::into_raw(Box::new(Entry { hash, text, symbol }));
        let page = self.page(index_usize >> PAGE_SHIFT);
        let slot = unsafe { &(*page).slots[index_usize & PAGE_MASK] };
        slot.len.store(text.len(), Ordering::Relaxed);
        slot.ptr.store(text.as_ptr() as *mut u8, Ordering::Release);
        unsafe { insert_into(&*table, entry) };
        *count += 1;
        symbol
    }

    #[cold]
    #[inline(never)]
    fn intern_unique(&self, text: &str) -> Symbol {
        let index = self.next.fetch_add(1, Ordering::Relaxed) as usize;
        if index >= MAX_SYMBOLS {
            panic!("symbol table overflow");
        }
        let text: &'static str = Box::leak(text.to_owned().into_boxed_str());
        let symbol = Symbol(NonZeroU32::new((index + 1) as u32).expect("symbol table overflow"));
        let page = self.page(index >> PAGE_SHIFT);
        let slot = unsafe { &(*page).slots[index & PAGE_MASK] };
        slot.len.store(text.len(), Ordering::Relaxed);
        slot.ptr.store(text.as_ptr() as *mut u8, Ordering::Release);
        symbol
    }

    #[inline]
    fn resolve(&self, symbol: Symbol) -> &'static str {
        let index = (symbol.0.get() - 1) as usize;
        let page = self.pages[(index >> PAGE_SHIFT) & (PAGE_COUNT - 1)].load(Ordering::Acquire);
        let slot = unsafe { &(*page).slots[index & PAGE_MASK] };
        let ptr = slot.ptr.load(Ordering::Acquire);
        let len = slot.len.load(Ordering::Relaxed);
        unsafe { std::str::from_utf8_unchecked(std::slice::from_raw_parts(ptr, len)) }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Symbol(NonZeroU32);

impl Symbol {
    #[inline]
    pub fn intern(text: &str) -> Symbol {
        INTERNER.intern(text)
    }

    #[inline]
    pub fn intern_unique(text: &str) -> Symbol {
        INTERNER.intern_unique(text)
    }

    #[inline]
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
    use super::Symbol;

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
}
