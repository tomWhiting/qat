//! Count heap requests on this test's thread only. Exercise real commands
//! and frame output without depending on scheduler or device timings.
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::io;

use super::super::{Depth, Inputs, Options, Size};
use super::{Keys, Pager, Screen, Work};

thread_local! {
    static CALLS: Cell<usize> = const { Cell::new(0) };
}

#[global_allocator]
static ALLOCATOR: Meter = Meter;
struct Meter;

// SAFETY: forward every allocation unchanged to System. The counter is
// const-initialized, needs no destructor and never allocates or panics.
unsafe impl GlobalAlloc for Meter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = CALLS.try_with(|n| n.set(n.get().wrapping_add(1)));
        // SAFETY: the caller provides a valid nonzero layout.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: same allocator, pointer and layout as the original request.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[test]
fn file_switches_reuse_the_first_page() -> io::Result<()> {
    let inputs = Inputs::fixture(&["tests/fixtures/first.txt", "tests/fixtures/last.txt"])?;
    let mut pager = Pager::new(
        inputs,
        &Options::default(),
        Size { rows: 5, cols: 100 },
        Depth::None,
    );
    let mut keys = Keys::new(pager.search.keys);
    let mut work = Work::default();
    let mut screen = Screen::default();
    let mut output = Vec::with_capacity(4096);
    let before = CALLS.get();
    pager.draw(&mut screen, &mut output, false)?;
    assert!(CALLS.get() > before, "missing startup allocation control");
    let before = CALLS.get();
    for _ in 0..16 {
        for (key, file, row) in [(b'G', 1, "last-06"), (b'g', 0, "first-01")] {
            output.clear();
            assert!(!pager.key(key, &mut keys, &mut work, None)?);
            pager.draw(&mut screen, &mut output, false)?;
            assert_eq!(pager.top.file, file);
            assert!(output.windows(row.len()).any(|w| w == row.as_bytes()));
            assert_eq!(pager.inputs.docs[1 - file].pages.resident_head(), 0);
        }
    }
    assert_eq!(
        CALLS.get() - before,
        0,
        "allocation during 32 file switches"
    );
    Ok(())
}
