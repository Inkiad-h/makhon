//! A fixed-size single-producer / single-consumer queue with no locks and no allocation.
//! The mouse hook pushes, the engine thread pops. If the engine ever falls behind by a full
//! queue, `push` fails and the hook passes the wheel event through untouched instead of
//! waiting.

use std::cell::UnsafeCell;
use std::mem::MaybeUninit;
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct Ring<T: Copy, const N: usize> {
    buf: [UnsafeCell<MaybeUninit<T>>; N],
    /// Next slot to read (owned by the consumer).
    head: AtomicUsize,
    /// Next slot to write (owned by the producer).
    tail: AtomicUsize,
}

// One producer thread and one consumer thread; slots are handed over via acquire/release.
unsafe impl<T: Copy + Send, const N: usize> Sync for Ring<T, N> {}
unsafe impl<T: Copy + Send, const N: usize> Send for Ring<T, N> {}

impl<T: Copy, const N: usize> Ring<T, N> {
    pub const fn new() -> Self {
        assert!(N.is_power_of_two());
        Self {
            buf: [const { UnsafeCell::new(MaybeUninit::uninit()) }; N],
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
        }
    }

    /// Producer side. Returns false when full.
    pub fn push(&self, value: T) -> bool {
        let tail = self.tail.load(Ordering::Relaxed);
        let head = self.head.load(Ordering::Acquire);
        if tail.wrapping_sub(head) >= N {
            return false;
        }
        unsafe { (*self.buf[tail & (N - 1)].get()).write(value) };
        self.tail.store(tail.wrapping_add(1), Ordering::Release);
        true
    }

    /// Consumer side.
    pub fn pop(&self) -> Option<T> {
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        if head == tail {
            return None;
        }
        let value = unsafe { (*self.buf[head & (N - 1)].get()).assume_init() };
        self.head.store(head.wrapping_add(1), Ordering::Release);
        Some(value)
    }
}

impl<T: Copy, const N: usize> Default for Ring<T, N> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn fifo_and_full() {
        let r: Ring<u32, 4> = Ring::new();
        for i in 0..4 {
            assert!(r.push(i));
        }
        assert!(!r.push(99));
        for i in 0..4 {
            assert_eq!(r.pop(), Some(i));
        }
        assert_eq!(r.pop(), None);
    }

    #[test]
    fn across_threads_in_order() {
        let r: Arc<Ring<u64, 64>> = Arc::new(Ring::new());
        let p = r.clone();
        let producer = std::thread::spawn(move || {
            let mut i = 0u64;
            while i < 200_000 {
                if p.push(i) {
                    i += 1;
                }
            }
        });
        let mut expect = 0u64;
        while expect < 200_000 {
            if let Some(v) = r.pop() {
                assert_eq!(v, expect);
                expect += 1;
            }
        }
        producer.join().unwrap();
    }
}
