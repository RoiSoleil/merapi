use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

const FIRST: u32 = 5;
const BUCKETS: usize = 28;

pub(crate) struct AppendVec<T> {
    len: AtomicU32,
    buckets: [OnceLock<Box<[OnceLock<T>]>>; BUCKETS],
}

fn locate(index: u32) -> (usize, usize) {
    let shifted = index as u64 + (1u64 << FIRST);
    let bucket = shifted.ilog2() - FIRST;
    let offset = shifted - (1u64 << (bucket + FIRST));
    (bucket as usize, offset as usize)
}

impl<T> AppendVec<T> {
    pub(crate) fn new() -> AppendVec<T> {
        AppendVec {
            len: AtomicU32::new(0),
            buckets: std::array::from_fn(|_| OnceLock::new()),
        }
    }

    pub(crate) fn push(&self, value: T) -> u32 {
        let index = self.len.fetch_add(1, Ordering::AcqRel);
        let (bucket, offset) = locate(index);
        assert!(bucket < BUCKETS, "arena overflow");
        let slots = self.buckets[bucket].get_or_init(|| {
            let size = 1usize << (bucket as u32 + FIRST);
            (0..size).map(|_| OnceLock::new()).collect()
        });
        if slots[offset].set(value).is_err() {
            unreachable!();
        }
        index
    }

    pub(crate) fn get(&self, index: u32) -> Option<&T> {
        let (bucket, offset) = locate(index);
        self.buckets.get(bucket)?.get()?.get(offset)?.get()
    }

    pub(crate) fn len(&self) -> u32 {
        self.len.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::{AppendVec, locate};

    #[test]
    fn buckets_are_contiguous() {
        assert_eq!(locate(0), (0, 0));
        assert_eq!(locate(31), (0, 31));
        assert_eq!(locate(32), (1, 0));
        assert_eq!(locate(95), (1, 63));
        assert_eq!(locate(96), (2, 0));
        assert_eq!(locate(u32::MAX).0, 27);
    }

    #[test]
    fn concurrent_pushes() {
        let v = AppendVec::new();
        std::thread::scope(|s| {
            for t in 0..8u32 {
                let v = &v;
                s.spawn(move || {
                    for i in 0..1000u32 {
                        let id = v.push(t * 1000 + i);
                        assert_eq!(*v.get(id).unwrap(), t * 1000 + i);
                    }
                });
            }
        });
        assert_eq!(v.len(), 8000);
    }
}
