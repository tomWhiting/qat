//! Single-threaded process totals. Measure deltas outside the timing build.
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

struct Probe;
#[global_allocator]
static ALLOCATOR: Probe = Probe;
static CALLS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);
static LIVE: AtomicUsize = AtomicUsize::new(0);

#[cfg(heap_peak)]
static PEAK: AtomicUsize = AtomicUsize::new(0);

#[cfg(heap_peak)]
pub fn peak<T>(op: impl FnOnce() -> T) -> (T, usize, usize, usize) {
    let base = LIVE.load(Relaxed);
    PEAK.store(base, Relaxed);
    let (value, calls, bytes, retained) = measure(op);
    assert_eq!(retained, 0, "operation must release its scratch");
    (value, calls, bytes, PEAK.load(Relaxed) - base)
}

// SAFETY: all four operations forward the supplied layout and pointer to
// the same allocator. The counters neither allocate nor access the storage.
unsafe impl GlobalAlloc for Probe {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: caller supplies a valid nonzero layout.
        record(unsafe { System.alloc(layout) }, layout.size(), 0)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the zeroed allocation has the same layout.
        record(unsafe { System.alloc_zeroed(layout) }, layout.size(), 0)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Relaxed);
        // SAFETY: matching allocation and layout guaranteed by caller.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new: usize) -> *mut u8 {
        // SAFETY: valid old allocation and replacement size from caller.
        record(
            unsafe { System.realloc(ptr, layout, new) },
            new,
            layout.size(),
        )
    }
}

fn record(ptr: *mut u8, size: usize, old: usize) -> *mut u8 {
    if !ptr.is_null() {
        CALLS.fetch_add(1, Relaxed);
        BYTES.fetch_add(size, Relaxed);
        LIVE.fetch_add(size, Relaxed);
        LIVE.fetch_sub(old, Relaxed);
        #[cfg(heap_peak)]
        PEAK.fetch_max(LIVE.load(Relaxed), Relaxed);
    }
    ptr
}

pub(super) fn counters() -> (usize, usize, usize) {
    (CALLS.load(Relaxed), BYTES.load(Relaxed), LIVE.load(Relaxed))
}

pub fn measure<T>(op: impl FnOnce() -> T) -> (T, usize, usize, usize) {
    let (calls, bytes, live) = counters();
    let result = op();
    (
        result,
        CALLS.load(Relaxed) - calls,
        BYTES.load(Relaxed) - bytes,
        LIVE.load(Relaxed) - live,
    )
}
