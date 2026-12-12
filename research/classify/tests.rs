use super::*;

/// Independent oracle. Require every output word to be overwritten, including
/// zero masks, and every unused tail bit to remain clear.
fn check(bytes: &[u8]) {
    let mut expected = vec![0_u64; bytes.len().div_ceil(64)];
    let mut line_feeds = 0;
    for (i, b) in bytes.iter().enumerate() {
        if b",\"\r\n".contains(b) {
            expected[i / 64] |= 1 << (i % 64);
        }
        line_feeds += usize::from(*b == 10);
    }
    let mut got = expected.clone();
    for &(name, rank, masks) in KERNELS {
        assert_eq!(rank(bytes), line_feeds, "LF {name} len {}", bytes.len());
        for (word, original) in got.iter_mut().zip(&expected) {
            *word = !original;
        }
        masks(bytes, &mut got);
        assert_eq!(got, expected, "mask {name} len {}", bytes.len());
    }
}

#[test]
fn every_byte_in_every_lane() {
    let mut block = [0; 64];
    for lane in 0..64 {
        for b in 0..=255 {
            block[lane] = b;
            check(&block);
        }
        block[lane] = 0;
    }
}

#[test]
fn all_alignments_and_tails() {
    let mut data = [0; 384];
    for pattern in ["dense", "csv", "binary", "absent"] {
        fill(&mut data, pattern);
        for offset in 0..64 {
            for len in 0..=257 {
                check(&data[offset..offset + len]);
            }
        }
    }
}

#[test]
fn full_lanes_and_repeated_batches() {
    let mut data = vec![0; 4 * 255 * 64 + 128];
    for pattern in ["dense", "csv", "binary", "absent"] {
        fill(&mut data, pattern);
        for blocks in [254, 255, 256, 510, 511, 1020] {
            for delta in [0, 1, 15, 16, 17, 31, 32, 33, 63, 64, 65] {
                check(&data[1..blocks * 64 + delta]);
            }
        }
    }
}

#[test]
fn neighbouring_controls_and_non_ascii_bytes() {
    let data = b"\0\x01\xff\xfe\t\n\x0b\r\x0c\x0e\x0c\x0d\x22\x23\x2c\x2d\x82\x8a\x8c\x8d\xff\x0a\x0b\x0a\x0b";
    for offset in 0..data.len() {
        check(&data.repeat(16)[offset..]);
    }
}

#[cfg(target_os = "macos")]
#[test]
fn protected_pages_on_both_sides() {
    use std::ffi::{c_int, c_void};
    use std::ptr::null_mut;

    unsafe extern "C" {
        fn getpagesize() -> c_int;
        fn mmap(
            address: *mut c_void,
            len: usize,
            prot: c_int,
            flags: c_int,
            fd: c_int,
            offset: i64,
        ) -> *mut c_void;
        fn mprotect(address: *mut c_void, len: usize, prot: c_int) -> c_int;
        fn munmap(address: *mut c_void, len: usize) -> c_int;
    }
    const MAP_PRIVATE: c_int = 2;
    const MAP_ANON: c_int = 0x1000;
    const READ: c_int = 1;
    const WRITE: c_int = 2;

    // SAFETY: getpagesize takes no arguments. The system page size is positive.
    let page = usize::try_from(unsafe { getpagesize() }).expect("page size");
    let span = 32768_usize.div_ceil(page) * page;
    let total = 2 * page + span;
    // SAFETY: anonymous private pages, no fixed address, initially inaccessible.
    let base = unsafe { mmap(null_mut(), total, 0, MAP_PRIVATE | MAP_ANON, -1, 0) };
    assert_ne!(base.addr(), usize::MAX, "mmap failed");
    assert!(!base.is_null());
    let middle = base.wrapping_byte_add(page);
    // SAFETY: only the page-aligned interior of our live mapping is writable.
    assert_eq!(unsafe { mprotect(middle, span, READ | WRITE) }, 0);
    // SAFETY: anonymous memory starts zeroed, exclusively owned by this test.
    let data = unsafe { std::slice::from_raw_parts_mut(middle.cast::<u8>(), span) };
    fill(data, "binary");
    // SAFETY: no remaining mutable references. Seal the interior against writes.
    assert_eq!(unsafe { mprotect(middle, span, READ) }, 0);
    // SAFETY: the interior is initialized and readable until munmap below.
    let data = unsafe { std::slice::from_raw_parts(middle.cast::<u8>(), span) };
    for n in (0..=257).chain(16_254..=16_450).chain(span - 65..=span) {
        check(&data[..n]);
        check(&data[span - n..]);
    }
    // SAFETY: base and size match one successful mapping. No later accesses.
    assert_eq!(unsafe { munmap(base, total) }, 0);
}
