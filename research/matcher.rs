//! R19. Compare first literal hits in either direction over identical positive
//! byte budgets. Reject lost overlaps, wrong offsets, overreads, superlinear
//! work and gains that depend on ignoring seams or delaying early answers.
//!
//! work=$(mktemp -d)
//! git show 08fe966e2a3d:crates/qat-search/src/lib.rs > "$work/qat_search.rs"
//! rustc --edition 2024 -O -C target-cpu=native --crate-type=rlib "$work/qat_search.rs" --out-dir "$work"
//! rustc --edition 2024 -O -C target-cpu=native --crate-name qat_fast --crate-type=rlib lodestone/crates/lodestone-search/src/lib.rs --out-dir "$work"
//! rustc --edition 2024 -O -C target-cpu=native -C lto=fat -C codegen-units=1 --extern qat_search="$work/libqat_search.rlib" --extern qat_fast="$work/libqat_fast.rlib" research/matcher.rs -o "$work/matcher"
//! "$work/matcher"
//!
//! Add --test for the differential suite, --cfg portable_only to omit raw NEON,
//! or --cfg heap_probe to measure allocation requests separately from timing.

use qat_search::Direction::{Backward, Forward};
use qat_search::{Pattern, Scan};
use std::ops::Range;

#[cfg(all(heap_probe, not(test)))]
#[path = "matcher/heap.rs"]
mod heap;
#[cfg(test)]
#[path = "matcher/tests.rs"]
mod tests;

const WINDOW: usize = 16 * 1024;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Method {
    Kmp,
    TwoWay,
    Word,
    Lanes,
    Neon,
    Adaptive,
}

const METHODS: &[Method] = if cfg!(all(
    target_arch = "aarch64",
    target_feature = "neon",
    target_endian = "little",
    not(portable_only)
)) {
    &[
        Method::Kmp,
        Method::TwoWay,
        Method::Word,
        Method::Lanes,
        Method::Neon,
        Method::Adaptive,
    ]
} else {
    &[
        Method::Kmp,
        Method::TwoWay,
        Method::Word,
        Method::Lanes,
        Method::Adaptive,
    ]
};

fn at<const REV: bool>(s: &[u8], i: usize) -> u8 {
    s[if REV { s.len() - 1 - i } else { i }]
}

// Critical factorisation and search, figures 17 and 20 in
// https://www.cin.ufpe.br/~paguso/courses/if767/bib/Crochemore_1991.pdf
// Mirrored indexing makes the rightmost search independent of UTF-8.
#[derive(Clone, Copy)]
struct Factor {
    cut: usize,
    shift: usize,
    memory: usize,
    present: u64,
}

fn maximal_suffix<const REV: bool>(p: &[u8], inverted: bool) -> (usize, usize) {
    let (mut cut, mut j, mut k, mut period) = (0, 0, 1, 1);
    while j + k < p.len() {
        let a = at::<REV>(p, j + k);
        let b = at::<REV>(p, cut + k - 1);
        if a == b {
            if k == period {
                j += period;
                k = 1;
            } else {
                k += 1;
            }
        } else if (a < b) ^ inverted {
            j += k;
            k = 1;
            period = j + 1 - cut;
        } else {
            cut = j + 1;
            j = cut;
            k = 1;
            period = 1;
        }
    }
    (cut, period)
}

// Only a clear bit proves absence. Collisions cost extra comparisons.
fn byte_bit(byte: u8) -> u64 {
    1 << (byte & 63)
}

impl Factor {
    fn new<const REV: bool>(p: &[u8]) -> Self {
        let a = maximal_suffix::<REV>(p, false);
        let b = maximal_suffix::<REV>(p, true);
        let (cut, period) = if a.0 >= b.0 { a } else { b };
        let m = p.len();
        let present = p.iter().fold(0, |bits, &b| bits | byte_bit(b));
        if cut + period <= m && (0..cut).all(|i| at::<REV>(p, i) == at::<REV>(p, i + period)) {
            Self {
                cut,
                present,
                shift: period,
                memory: m - period,
            }
        } else {
            Self {
                cut,
                present,
                shift: cut.max(m - cut) + 1,
                memory: 0,
            }
        }
    }

    fn find<const REV: bool>(self, h: &[u8], p: &[u8]) -> Option<usize> {
        let last = h.len() - p.len();
        let (mut start, mut known) = (0, 0);
        while start <= last {
            if self.present & byte_bit(at::<REV>(h, start + p.len() - 1)) == 0 {
                start += p.len();
                known = 0;
                continue;
            }
            let mut i = self.cut.max(known);
            while i < p.len() && at::<REV>(h, start + i) == at::<REV>(p, i) {
                i += 1;
            }
            if i < p.len() {
                start += i - self.cut + 1;
                known = 0;
                continue;
            }
            i = self.cut;
            while i > known && at::<REV>(h, start + i - 1) == at::<REV>(p, i - 1) {
                i -= 1;
            }
            if i <= known {
                return Some(if REV { last - start } else { start });
            }
            start += self.shift;
            known = self.memory;
        }
        None
    }
}

// Set exactly the high bit of each matching byte. The low seven bits cannot
// carry past a byte, including on invalid UTF-8 or adjacent 00/01 lanes.
fn word(h: &[u8], p: &[u8]) -> u64 {
    const LOW: u64 = 0x7f7f_7f7f_7f7f_7f7f;
    let diff = |offset: usize| {
        u64::from_le_bytes(h[offset..offset + 8].try_into().unwrap())
            ^ u64::from_le_bytes([p[offset]; 8])
    };
    let mut x = diff(0);
    if p.len() > 1 {
        x |= diff(p.len() - 1);
    }
    !(((x & LOW) + LOW) | x | LOW)
}

// Portable per-lane equality. Check whether LLVM generates equivalent code.
fn lanes(h: &[u8], p: &[u8]) -> u128 {
    let end = p.len() - 1;
    let first: &[u8; 16] = h[..16].try_into().unwrap();
    let last: &[u8; 16] = h[end..end + 16].try_into().unwrap();
    if (0..16).fold(false, |any, i| {
        any | ((first[i] == p[0]) & (last[i] == p[end]))
    }) {
        u128::from(word(h, p)) | u128::from(word(&h[8..], p)) << 64
    } else {
        0
    }
}

#[cfg(all(
    target_arch = "aarch64",
    target_feature = "neon",
    target_endian = "little",
    not(portable_only)
))]
fn neon(h: &[u8], p: &[u8]) -> u64 {
    use std::arch::aarch64::*;
    assert!(!p.is_empty());
    let end = p.len() - 1;
    assert!(h.len() >= end + 16);
    // SAFETY: NEON enabled at compile time. Each unaligned load covers 16
    // candidate lanes wholly inside h, including the last endpoint.
    unsafe {
        let mask = |i: usize| vceqq_u8(vld1q_u8(h.as_ptr().add(i)), vdupq_n_u8(p[i]));
        let mut lanes = mask(0);
        if end != 0 {
            lanes = vandq_u8(lanes, mask(end));
        }
        // Pack two adjacent byte comparisons into one byte, one nibble each.
        let halves = vshrn_n_u16::<4>(vreinterpretq_u16_u8(lanes));
        vget_lane_u64::<0>(vreinterpret_u64_u8(halves)) & 0x1111_1111_1111_1111
    }
}

#[cfg(not(all(
    target_arch = "aarch64",
    target_feature = "neon",
    target_endian = "little",
    not(portable_only)
)))]
fn neon(_: &[u8], _: &[u8]) -> u64 {
    unreachable!()
}

// Raw filters deliberately omit a work bound as negative controls. Adaptive
// drives the production guarded scanner, including its actual streaming state.
fn filter<const REV: bool, const WIDTH: usize, const SAFE: bool>(
    h: &[u8],
    pattern: &Pattern,
) -> Option<usize> {
    let p = pattern.bytes();
    let m = p.len();
    let count = h.len() + 1 - m;
    let mut remaining = count;
    while remaining >= WIDTH {
        let base = if REV {
            remaining - WIDTH
        } else {
            count - remaining
        };
        let mut mask = if WIDTH == 8 {
            u128::from(word(&h[base..], p))
        } else if SAFE {
            lanes(&h[base..], p)
        } else {
            u128::from(neon(&h[base..], p))
        };
        while mask != 0 {
            let bit = if REV {
                127 - mask.leading_zeros()
            } else {
                mask.trailing_zeros()
            };
            let pos = base + (bit as usize) / (if SAFE { 8 } else { 64 / WIDTH });
            if m <= 2 || &h[pos..pos + m] == p {
                return Some(pos);
            }
            mask &= !(1 << bit);
        }
        remaining -= WIDTH;
    }
    for i in 0..remaining {
        let pos = if REV {
            remaining - i - 1
        } else {
            count - remaining + i
        };
        if &h[pos..pos + m] == p {
            return Some(pos);
        }
    }
    None
}

fn block<const REV: bool>(
    method: Method,
    h: &[u8],
    pattern: &Pattern,
    factor: Factor,
) -> Option<usize> {
    match method {
        Method::Kmp => unreachable!(),
        Method::TwoWay => factor.find::<REV>(h, pattern.bytes()),
        Method::Lanes => filter::<REV, 16, true>(h, pattern),
        Method::Word => filter::<REV, 8, false>(h, pattern),
        Method::Neon => filter::<REV, 16, false>(h, pattern),
        Method::Adaptive => unreachable!(),
    }
}

// Identical requests to the source, no saved bytes. The first m-1 bytes of a
// new window settle every hit crossing the seam before a local hit can win.
// On a local miss, replay only the trailing m-1 bytes into a fresh cursor.
// No longer proper prefix is possible. This pays for both passes in timing.
fn search<const REV: bool>(
    method: Method,
    h: &[u8],
    pattern: &Pattern,
    factor: Factor,
    starts: Range<usize>,
    current: &qat_fast::Pattern,
    mut budget: impl FnMut() -> usize,
) -> Option<usize> {
    let direction = if REV { Backward } else { Forward };
    let m = pattern.bytes().len();
    let tail = m - 1;
    let starts = starts.start as u64..starts.end as u64;
    if method == Method::Adaptive {
        let dir = if REV {
            qat_fast::Direction::Backward
        } else {
            qat_fast::Direction::Forward
        };
        let mut scan = qat_fast::Scan::new(dir, starts, m);
        while let Some(r) = scan.next_window(budget()) {
            let bytes = &h[r.start as usize..r.end as usize];
            if let Some(hit) = scan.feed(current, bytes) {
                return Some(hit as usize);
            }
        }
        return None;
    }
    let mut scan = Scan::new(direction, starts.clone(), m);
    let mut first = true;
    while let Some(r) = scan.next_window(budget()) {
        let bytes = &h[r.start as usize..r.end as usize];
        if method == Method::Kmp || bytes.len() < m {
            if let Some(hit) = scan.feed(pattern, bytes) {
                return Some(hit as usize);
            }
        } else {
            if !first && tail != 0 {
                let head = if REV {
                    &bytes[bytes.len() - tail..]
                } else {
                    &bytes[..tail]
                };
                if let Some(hit) = scan.feed(pattern, head) {
                    return Some(hit as usize);
                }
            }
            if let Some(hit) = block::<REV>(method, bytes, pattern, factor) {
                return Some(r.start as usize + hit);
            }
            let rest = if REV {
                starts.start..r.start
            } else {
                r.end - tail as u64..starts.end
            };
            if rest.is_empty() {
                return None;
            }
            scan = Scan::new(direction, rest, m);
            if tail != 0 {
                let end = if REV {
                    &bytes[..tail]
                } else {
                    &bytes[bytes.len() - tail..]
                };
                let hit = scan.feed(pattern, end);
                debug_assert!(hit.is_none());
            }
        }
        first = false;
    }
    None
}

fn random(state: &mut u64) -> u8 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    (*state >> 56) as u8
}

fn reference<const REV: bool>(h: &[u8], p: &[u8], starts: Range<usize>) -> Option<usize> {
    let mut starts = starts;
    let hit = |&i: &usize| &h[i..i + p.len()] == p;
    if REV {
        starts.rfind(hit)
    } else {
        starts.find(hit)
    }
}

#[cfg(not(test))]
#[path = "matcher/bench.rs"]
mod bench;

#[cfg(not(test))]
fn main() {
    bench::run();
}
