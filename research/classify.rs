//! R18. LF rank and raw CSV punctuation over the same resident byte windows.
//! Reject any rank mismatch, misplaced or stray tail bit, or out-of-bounds
//! access. Each kernel reads a bounded window. Rank returns one count and
//! mask output uses one caller-owned u64 per started 64 bytes.
//! Masks expose positions of comma, double quote, CR or LF. Bit zero is the
//! first byte. A CSV reader must still resolve quoting, CRLF and errors.
//!
//! Run from the repository root on little-endian `AArch64` with NEON.
//!
//! ```sh
//! d=$(mktemp -d)
//! rustc --edition 2024 -O -Ctarget-cpu=native -Cno-vectorize-loops -Cno-vectorize-slp --crate-type rlib --crate-name scalar --emit link,asm --out-dir "$d" research/classify/reference.rs
//! rustc --edition 2024 -O -Ctarget-cpu=native --extern scalar="$d/libscalar.rlib" --test --out-dir "$d" research/classify.rs
//! "$d/classify" --test-threads=1
//! rustc --edition 2024 -O -Ctarget-cpu=native --extern scalar="$d/libscalar.rlib" -Ccodegen-units=1 --emit link,asm --out-dir "$d" research/classify.rs
//! "$d/classify" > "$d/samples.csv"
//! cp research/classify/model.rs "$d"
//! (cd "$d" && kani model.rs --output-format terse --target-dir "$d/proof")
//! ```
//!
//! The scalar rlib is linked without cross-crate LTO to retain scalar code.
//! Inspect both .s files before interpreting the results. No allocator calls
//! occur in any kernel. Inputs and output buffers are prepared by the driver.
//! Divide each duration by repeats for the time per call. An optional kernel
//! name runs its trials alone for process-level memory sampling.

use std::hint::black_box;
use std::time::Instant;

#[cfg(all(
    target_arch = "aarch64",
    target_endian = "little",
    target_feature = "neon"
))]
#[path = "classify/arm.rs"]
mod arm;

#[path = "classify/model.rs"]
mod model;

#[path = "classify/reference.rs"]
mod iterator;

#[cfg(test)]
#[path = "classify/tests.rs"]
mod tests;

/// Each lane gains at most one hit per block. The maximum batch sum is
/// 64 * 255 = 16,320. Combining these disjoint counts cannot exceed len.
fn batched(bytes: &[u8], batch: impl Fn(&[[u8; 64]]) -> u16) -> usize {
    let (blocks, tail) = bytes.as_chunks::<64>();
    let mut count = 0;
    for run in blocks.chunks(255) {
        count += usize::from(batch(run));
    }
    count + iterator::rank(tail)
}

#[inline(never)]
fn safe_rank(bytes: &[u8]) -> usize {
    batched(bytes, |batch| {
        let mut lanes = [0_u8; 64];
        for block in batch {
            for i in 0..64 {
                lanes[i] += u8::from(block[i] == b'\n');
            }
        }
        lanes.into_iter().map(u16::from).sum()
    })
}

/// Only complete blocks can reach an architecture-specific load.
fn classify(bytes: &[u8], dst: &mut [u64], mask: impl Fn(&[u8; 64]) -> u64) {
    assert_eq!(dst.len(), bytes.len().div_ceil(64));
    let (blocks, tail) = bytes.as_chunks::<64>();
    for (block, word) in blocks.iter().zip(&mut *dst) {
        *word = mask(block);
    }
    if !tail.is_empty() {
        dst[blocks.len()] = iterator::bits(tail);
    }
}

#[inline(never)]
fn safe_masks(bytes: &[u8], dst: &mut [u64]) {
    classify(bytes, dst, |block| {
        // Keep comparisons independent of packing so LLVM can vectorise them.
        let mut hits = [0_u8; 64];
        for i in 0..64 {
            hits[i] = u8::from(model::structural(block[i])) << (i & 7);
        }
        let mut packed = [0_u8; 8];
        for (row, byte) in hits.as_chunks::<8>().0.iter().zip(&mut packed) {
            *byte = row.iter().fold(0, |bits, &bit| bits | bit);
        }
        u64::from_le_bytes(packed)
    });
}

type Kernel = (&'static str, fn(&[u8]) -> usize, fn(&[u8], &mut [u64]));

const KERNELS: &[Kernel] = &[
    ("scalar", scalar::rank, scalar::masks),
    ("iterator", iterator::rank, iterator::masks),
    ("blocked", safe_rank, safe_masks),
    #[cfg(all(
        target_arch = "aarch64",
        target_endian = "little",
        target_feature = "neon"
    ))]
    ("neon", arm::neon_rank, arm::neon_masks),
    #[cfg(all(
        target_arch = "aarch64",
        target_endian = "little",
        target_feature = "neon"
    ))]
    ("asm", arm::asm_rank, arm::asm_masks),
];

fn fill(bytes: &mut [u8], pattern: &str) {
    let row = b"12,\"alpha,beta\",\"ab\"\"cd\",xyz,1\r\n7,\"x\ny\",b,left,5\n";
    let mut state = 0xa0c2_938b_u32;
    for (i, b) in bytes.iter_mut().enumerate() {
        *b = match pattern {
            "csv" => row[i % row.len()],
            "binary" => {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state.to_le_bytes()[0]
            }
            "dense" => b'\n',
            "absent" => b'x',
            _ => panic!("unknown pattern"),
        };
    }
}

#[cfg_attr(
    not(test),
    expect(
        clippy::disallowed_macros,
        reason = "two caller-owned mask buffers per fixture, allocated before timing"
    )
)]
fn trial(bytes: &[u8], pattern: &str, filter: Option<&str>) {
    let n = bytes.len();
    let offset = bytes.as_ptr().addr() % 64;
    let repeats = (8_usize << 20).div_ceil(n);
    let expected = scalar::rank(bytes);
    let mut reference = vec![0; n.div_ceil(64)];
    let mut dst = vec![0; reference.len()];
    scalar::masks(bytes, &mut reference);
    // Equal calls, same input and destination. Rotate the starting kernel
    // in both directions. Emit raw durations outside the timer.
    for round in 0..2 * KERNELS.len() {
        for slot in 0..KERNELS.len() {
            let index = if round < KERNELS.len() {
                (round + slot) % KERNELS.len()
            } else {
                (round - slot) % KERNELS.len()
            };
            let (name, rank, masks) = KERNELS[index];
            if filter.is_some_and(|f| name != f) {
                continue;
            }
            assert_eq!(rank(bytes), expected);
            let started = Instant::now();
            let mut count = 0;
            for _ in 0..repeats {
                count += black_box(rank(black_box(bytes)));
            }
            let rank_ns = started.elapsed().as_nanos();
            assert_eq!(count, repeats * expected);
            for (word, expected) in dst.iter_mut().zip(&reference) {
                *word = !expected;
            }
            masks(bytes, &mut dst);
            assert_eq!(dst, reference);
            let started = Instant::now();
            for _ in 0..repeats {
                masks(black_box(bytes), black_box(&mut dst));
            }
            let masks_ns = started.elapsed().as_nanos();
            assert_eq!(dst, reference);
            println!(
                "{pattern},{n},{offset},{expected},{round},{name},{repeats},{rank_ns},{masks_ns}"
            );
        }
    }
}

#[cfg_attr(
    not(test),
    expect(
        clippy::disallowed_macros,
        reason = "one resident fixture up to 2 MiB plus alignment padding and a tail byte"
    )
)]
fn main() {
    let filter = std::env::args().nth(1);
    if let Some(name) = &filter {
        assert!(KERNELS.iter().any(|k| k.0 == name), "unavailable kernel");
    }
    println!("pattern,bytes,mod64,lf,round,kernel,repeats,rank_ns,masks_ns");
    for (size, offset, pattern) in [
        (31, 1, "csv"),
        (64, 0, "csv"),
        (255, 63, "binary"),
        (4096, 0, "csv"),
        (16_384, 1, "dense"),
        (32_768, 0, "csv"),
        (32_768, 1, "csv"),
        (65_535, 15, "absent"),
        (2_097_153, 31, "binary"),
    ] {
        let mut storage = vec![0; size + 63];
        let start = (offset + 64 - storage.as_ptr().addr() % 64) % 64;
        let bytes = &mut storage[start..start + size];
        fill(bytes, pattern);
        trial(bytes, pattern, filter.as_deref());
    }
}
