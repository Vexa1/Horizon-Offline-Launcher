//! Counting the heap's allocations, for `HORIZON_PROFILE=1`.
//!
//! The profiler reports how many allocations a frame makes; nothing else
//! reads these counters. Counting is off until the profiler turns it on, and
//! then every allocation and free pays one relaxed load of a static before
//! mimalloc's own work, which is a millionth of an allocation's cost. With the
//! profile off the load is the only difference from using mimalloc directly:
//! a predictable, L1-resident read.
use std::{
    alloc::{GlobalAlloc, Layout},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};

static ON: AtomicBool = AtomicBool::new(false);
static ALLOCATIONS: AtomicU64 = AtomicU64::new(0);
static FREES: AtomicU64 = AtomicU64::new(0);

/// Count allocations, or stop.
pub fn set_counting(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

/// Whether allocations are being counted.
#[inline]
pub fn counting() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Allocations since the process started.
#[inline]
pub fn allocations() -> u64 {
    ALLOCATIONS.load(Ordering::Relaxed)
}

/// Frees since the process started.
#[inline]
pub fn frees() -> u64 {
    FREES.load(Ordering::Relaxed)
}

/// The game's global allocator: mimalloc, counting while [`counting`].
pub struct CountingAlloc;

// SAFETY: every method forwards the same call, with the same layout, to
// mimalloc, which is a valid `GlobalAlloc`; the counters are the only other
// work.
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if counting() {
            ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: the caller upholds `alloc`'s contract, passed through.
        unsafe { mimalloc::MiMalloc.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if counting() {
            ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: as `alloc`.
        unsafe { mimalloc::MiMalloc.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if counting() {
            FREES.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: `ptr` came from this allocator with `layout`.
        unsafe { mimalloc::MiMalloc.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // A realloc that returns a new block allocated one; one that grows in
        // place did not. mimalloc decides, so the count is of calls, as the
        // frame's heap work is what matters, not the exact block count.
        if counting() {
            ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: as `dealloc` and `alloc`, with the new size.
        unsafe { mimalloc::MiMalloc.realloc(ptr, layout, new_size) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Counter tests share the process's counters and the `ON` switch, so they
    /// run one at a time.
    static ONE: Mutex<()> = Mutex::new(());

    fn block() -> Layout {
        Layout::from_size_align(64, 8).unwrap()
    }

    /// Off, a forwarding call counts nothing; on, it counts the allocation
    /// and the free.
    #[test]
    fn counting_is_off_until_it_is_asked_for() {
        let _one = ONE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        set_counting(false);
        let before = (allocations(), frees());
        // SAFETY: 64 bytes with alignment 8 round-trip through the allocator.
        unsafe {
            let ptr = CountingAlloc.alloc(block());
            assert!(!ptr.is_null());
            CountingAlloc.dealloc(ptr, block());
        }
        assert_eq!((allocations(), frees()), before, "off, nothing is counted");

        set_counting(true);
        // SAFETY: as above.
        unsafe {
            let ptr = CountingAlloc.alloc(block());
            assert!(!ptr.is_null());
            CountingAlloc.dealloc(ptr, block());
        }
        set_counting(false);
        assert!(allocations() > before.0, "the allocation was counted");
        assert!(frees() > before.1, "the free was counted");
    }
}
