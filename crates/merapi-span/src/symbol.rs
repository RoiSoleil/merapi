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
    mask: usize,
}

impl Table {
    fn new(capacity: usize) -> *mut Table {
        let slots: Box<[AtomicPtr<Entry>]> = (0..capacity)
            .map(|_| AtomicPtr::new(ptr::null_mut()))
            .collect();
        Box::into_raw(Box::new(Table {
            slots,
            mask: capacity - 1,
        }))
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
unsafe fn text_eq_short(a: &str, b: &str) -> bool {
    let len = a.len();
    let pa = a.as_ptr();
    let pb = b.as_ptr();
    if len <= 16 {
        if len >= 8 {
            return unsafe {
                pa.cast::<u64>().read_unaligned() == pb.cast::<u64>().read_unaligned()
                    && pa.add(len - 8).cast::<u64>().read_unaligned()
                        == pb.add(len - 8).cast::<u64>().read_unaligned()
            };
        }
        if len >= 4 {
            return unsafe {
                pa.cast::<u32>().read_unaligned() == pb.cast::<u32>().read_unaligned()
                    && pa.add(len - 4).cast::<u32>().read_unaligned()
                        == pb.add(len - 4).cast::<u32>().read_unaligned()
            };
        }
        if len >= 2 {
            return unsafe {
                pa.cast::<u16>().read_unaligned() == pb.cast::<u16>().read_unaligned()
                    && pa.add(len - 2).cast::<u16>().read_unaligned()
                        == pb.add(len - 2).cast::<u16>().read_unaligned()
            };
        }
        return len == 0 || unsafe { *pa == *pb };
    }
    unsafe {
        pa.cast::<u128>().read_unaligned() == pb.cast::<u128>().read_unaligned()
            && pa.add(len - 16).cast::<u128>().read_unaligned()
                == pb.add(len - 16).cast::<u128>().read_unaligned()
    }
}

#[inline]
unsafe fn find_short<'a>(table: &'a Table, hash: u64, text: &str) -> Option<&'a Entry> {
    let mask = table.mask;
    let mut index = (hash as usize) & mask;
    loop {
        let slot = unsafe { table.slots.get_unchecked(index) }.load(Ordering::Acquire);
        if slot.is_null() {
            return None;
        }
        let entry = unsafe { &*slot };
        if entry.hash == hash
            && entry.text.len() == text.len()
            && (ptr::eq(entry.text.as_ptr(), text.as_ptr())
                || unsafe { text_eq_short(entry.text, text) })
        {
            return Some(entry);
        }
        index = (index + 1) & mask;
    }
}

#[inline]
unsafe fn find<'a>(table: &'a Table, hash: u64, text: &str) -> Option<&'a Entry> {
    let mask = table.mask;
    let mut index = (hash as usize) & mask;
    loop {
        let slot = unsafe { table.slots.get_unchecked(index) }.load(Ordering::Acquire);
        if slot.is_null() {
            return None;
        }
        let entry = unsafe { &*slot };
        if entry.hash == hash
            && entry.text.len() == text.len()
            && (ptr::eq(entry.text.as_ptr(), text.as_ptr())
                || entry.text.as_bytes() == text.as_bytes())
        {
            return Some(entry);
        }
        index = (index + 1) & mask;
    }
}

unsafe fn insert_into(table: &Table, entry: *mut Entry) {
    let mask = table.mask;
    let mut index = (unsafe { (*entry).hash } as usize) & mask;
    loop {
        let slot = unsafe { table.slots.get_unchecked(index) };
        if slot.load(Ordering::Relaxed).is_null() {
            slot.store(entry, Ordering::Release);
            return;
        }
        index = (index + 1) & mask;
    }
}

const SEED0: u64 = 0x243f_6a88_85a3_08d3;
const SEED1: u64 = 0x1319_8a2e_0370_7344;
const K: u64 = 0x9e37_79b9_7f4a_7c15;

#[inline]
fn multiply_mix(x: u64, y: u64) -> u64 {
    let full = (x as u128).wrapping_mul(y as u128);
    (full as u64) ^ ((full >> 64) as u64)
}

#[inline]
fn hash_text(text: &str) -> u64 {
    if text.len() > 16 {
        return FxBuildHasher.hash_one(text);
    }
    let bytes = text.as_bytes();
    let len = bytes.len();
    let pa = bytes.as_ptr();
    let (s0, s1) = if len >= 8 {
        (unsafe { pa.cast::<u64>().read_unaligned() }, unsafe {
            pa.add(len - 8).cast::<u64>().read_unaligned()
        })
    } else if len >= 4 {
        (
            unsafe { pa.cast::<u32>().read_unaligned() } as u64,
            unsafe { pa.add(len - 4).cast::<u32>().read_unaligned() } as u64,
        )
    } else if len >= 2 {
        (
            unsafe { pa.cast::<u16>().read_unaligned() } as u64,
            unsafe { pa.add(len - 2).cast::<u16>().read_unaligned() } as u64,
        )
    } else if len == 1 {
        (unsafe { *pa } as u64, 0)
    } else {
        (0, 0)
    };
    let h = multiply_mix(s0 ^ SEED0, s1 ^ SEED1) ^ (len as u64);
    h.wrapping_mul(K).rotate_left(26)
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
        if text.len() > 32 {
            return self.intern_long(shard, text, hash);
        }
        let table = shard.table.load(Ordering::Acquire);
        if !table.is_null()
            && let Some(entry) = unsafe { find_short(&*table, hash, text) }
        {
            return entry.symbol;
        }
        self.intern_slow(shard, text, hash)
    }

    #[inline(never)]
    fn intern_long(&self, shard: &Shard, text: &str, hash: u64) -> Symbol {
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
