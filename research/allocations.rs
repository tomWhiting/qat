//! R23. Sample before forwarding a key or delivering it to the renderer.
//! Only compiled into disposable copies by residency.py.

#[path = "matcher/heap.rs"]
mod heap;

use std::fs::File;
use std::io::Write;
use std::sync::OnceLock;

pub(super) fn sample(role: &str, key: u8) {
    // The first sample is after fork. Each process opens one private log.
    static LOG: OnceLock<File> = OnceLock::new();
    let mut log = LOG.get_or_init(|| {
        File::options()
            .append(true)
            .create_new(true)
            .open(role)
            .expect("fresh probe directory")
    });
    let (calls, bytes, live) = heap::counters();
    let mut row = [key; 25];
    for (chunk, value) in row[1..].chunks_exact_mut(8).zip([calls, bytes, live]) {
        chunk.copy_from_slice(&(value as u64).to_le_bytes());
    }
    let (result, calls, bytes, _) = heap::measure(|| log.write_all(&row));
    result.expect("write allocation trace");
    assert_eq!((calls, bytes), (0, 0));
}
