//! Reject groups of starts by their endpoints. Verify every survivor in
//! search order. KMP retains the streaming state and limits verification work.

use super::{Machine, Pattern};

pub const WIDTH: usize = if cfg!(all(
    target_arch = "aarch64",
    target_feature = "neon",
    target_endian = "little"
)) {
    16
} else {
    8
};

// Exactly one high bit per matching byte. Adding the low seven bits cannot
// carry across lanes, even on neighbouring 00/01 differences.
fn word(h: &[u8], needle: &[u8]) -> u64 {
    const LOW: u64 = 0x7f7f_7f7f_7f7f_7f7f;
    let difference = |i: usize| {
        #[cfg(test)]
        tests::observe(1, 0);
        let lane = h[i..i + 8].try_into().expect("eight complete candidates");
        u64::from_le_bytes(lane) ^ u64::from_le_bytes([needle[i]; 8])
    };
    let mut diff = difference(0);
    if needle.len() > 1 {
        diff |= difference(needle.len() - 1);
    }
    !(((diff & LOW) + LOW) | diff | LOW)
}

#[cfg(all(
    target_arch = "aarch64",
    target_feature = "neon",
    target_endian = "little"
))]
#[expect(
    unsafe_code,
    reason = "NEON endpoint masks reduce scan time over safe lane reductions in R19"
)]
fn neon(h: &[u8], needle: &[u8]) -> u64 {
    use std::arch::aarch64::{
        vandq_u8, vceqq_u8, vdupq_n_u8, vget_lane_u64, vld1q_u8, vreinterpret_u64_u8,
        vreinterpretq_u16_u8, vshrn_n_u16,
    };
    // SAFETY: this module uses NEON only on compile-time NEON targets. Each
    // unaligned load reads exactly the checked 16-byte subslice below.
    unsafe {
        let matches = |i: usize| {
            #[cfg(test)]
            tests::observe(1, 0);
            let lane = &h[i..i + 16];
            vceqq_u8(vld1q_u8(lane.as_ptr()), vdupq_n_u8(needle[i]))
        };
        let mut lanes = matches(0);
        if needle.len() > 1 {
            lanes = vandq_u8(lanes, matches(needle.len() - 1));
        }
        // The low and high nibbles encode consecutive lanes on little endian.
        let packed = vshrn_n_u16::<4>(vreinterpretq_u16_u8(lanes));
        vget_lane_u64::<0>(vreinterpret_u64_u8(packed)) & 0x1111_1111_1111_1111
    }
}

fn mask<const LANES: usize>(h: &[u8], needle: &[u8]) -> u64 {
    #[cfg(all(
        target_arch = "aarch64",
        target_feature = "neon",
        target_endian = "little"
    ))]
    if LANES == 16 {
        return neon(h, needle);
    }
    word(h, needle)
}

fn kmp<const REV: bool>(machine: &Machine, matched: &mut usize, bytes: &[u8]) -> Option<usize> {
    #[cfg(test)]
    tests::observe(0, bytes.len());
    let accept = |&byte: &u8| machine.accepts(matched, byte);
    if REV {
        bytes.iter().rev().position(accept)
    } else {
        bytes.iter().position(accept)
    }
}

/// Spend one initial comparison, then one byte per passed start. After
/// a rejected candidate, hand the unchecked suffix to KMP if over budget.
struct Budget {
    cost: usize,
    spent: usize,
}

impl Budget {
    fn new(m: usize) -> Self {
        // A minimum charge covers strided false positives on short needles.
        Self {
            cost: m.max(8),
            spent: 0,
        }
    }

    const fn rejected(&mut self, offset: usize) -> Option<usize> {
        self.spent += self.cost;
        let next = offset + 1;
        if self.spent > self.cost + next {
            Some(next)
        } else {
            None
        }
    }
}

// Return the zero-based index of the completing byte in traversal order,
// exactly as a scalar feed would. Keep the longest border for the next call.
pub fn find<const REV: bool, const LANES: usize>(
    pattern: &Pattern,
    matched: &mut usize,
    bytes: &[u8],
) -> Option<usize> {
    let needle = pattern.bytes();
    let m = needle.len();
    let machine = if REV {
        &pattern.backward
    } else {
        &pattern.forward
    };
    if bytes.len() < 64 || m > bytes.len() / 16 {
        return kmp::<REV>(machine, matched, bytes);
    }
    // Only the first m-1 bytes can complete a hit begun in the previous
    // window. Any later hit is wholly within this slice.
    let tail = m - 1;
    if *matched != 0 {
        let head = if REV {
            &bytes[bytes.len() - tail..]
        } else {
            &bytes[..tail]
        };
        if let Some(hit) = kmp::<REV>(machine, matched, head) {
            return Some(hit);
        }
    }
    let count = bytes.len() - tail;
    let mut skipped = 0;
    let mut budget = Budget::new(m);
    'groups: for _ in 0..count / LANES {
        let base = if REV {
            count - skipped - LANES
        } else {
            skipped
        };
        let mut candidates = mask::<LANES>(&bytes[base..], needle);
        while candidates != 0 {
            let bit = if REV {
                candidates.ilog2()
            } else {
                candidates.trailing_zeros()
            };
            let pos = base + bit as usize / (64 / LANES);
            let offset = if REV { count - 1 - pos } else { pos };
            if m <= 2 || &bytes[pos..pos + m] == needle {
                *matched = machine.fallback[tail];
                return Some(offset + tail);
            }
            let remaining = candidates.count_ones();
            candidates &= !(1 << bit);
            debug_assert!(candidates.count_ones() < remaining);
            if let Some(next) = budget.rejected(offset) {
                skipped = next;
                break 'groups;
            }
        }
        skipped += LANES;
    }
    // Restart KMP at the first unchecked start. This includes at least the
    // trailing m-1 bytes, enough to recover every possible partial prefix.
    *matched = 0;
    let rest = if REV {
        &bytes[..bytes.len() - skipped]
    } else {
        &bytes[skipped..]
    };
    kmp::<REV>(machine, matched, rest).map(|hit| skipped + hit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    // Count full endpoint loads and bytes handed to the fallback separately.
    // A scanner that silently falls back for every start returns the same
    // offsets but loses the reason for retaining an architecture-specific path.
    std::thread_local! {
        static WORK: Cell<(usize,usize)> = const { Cell::new((0,0)) };
    }

    pub(super) fn observe(loads: usize, fallback: usize) {
        let (a, b) = WORK.get();
        WORK.set((a + loads, b + fallback));
    }

    fn miss<const LANES: usize>(n: usize, m: usize) -> (usize, usize) {
        let data = [b'a'; 256];
        let needle = [b'b'; 16];
        let pattern = Pattern::new(&needle[..m]).expect("test query");
        WORK.set((0, 0));
        assert_eq!(find::<false, LANES>(&pattern, &mut 0, &data[..n]), None);
        WORK.take()
    }

    #[test]
    fn sparse_scan_only_replays_the_tail_and_loads_a_single_endpoint_once() {
        // The small-window and long-needle thresholds are measured in R19.
        assert_eq!(miss::<8>(63, 1), (0, 63));
        assert_eq!(miss::<8>(64, 1), (8, 0));
        assert_eq!(miss::<8>(64, 4), (14, 8));
        assert_eq!(miss::<8>(64, 5), (0, 64));
        assert_eq!(miss::<WIDTH>(256, 1), (256 / WIDTH, 0));
        assert_eq!(miss::<WIDTH>(256, 2), (2 * (256 / WIDTH - 1), WIDTH));
    }

    #[test]
    fn failed_comparisons_bound_work_before_kmp_takes_over() {
        for m in [3, 8, 9, 512] {
            let mut dense = Budget::new(m);
            assert_eq!(dense.rejected(0), None);
            assert_eq!(dense.rejected(1), Some(2));
            let charge = m.max(8);
            let mut spaced = Budget::new(m);
            for i in 0..64 {
                assert_eq!(spaced.rejected(i * charge + 1), None);
            }
            // Exactly enough starts pay for another comparison. The very
            // next rejection must switch to KMP at the first untried start.
            assert_eq!(spaced.rejected(64 * charge - 1), None);
            assert_eq!(spaced.rejected(64 * charge), Some(64 * charge + 1));
        }
    }

    #[test]
    fn masks_are_exact_including_adjacent_zero_and_one_differences() {
        for b in 0..=255u8 {
            let h: [u8; 16] =
                std::array::from_fn(|i| b.wrapping_add(u8::try_from(i).expect("lane")));
            for (i, &byte) in h.iter().enumerate() {
                if i < 8 {
                    assert_eq!(word(&h, &[byte]), 0x80 << (8 * i));
                }
                #[cfg(all(
                    target_arch = "aarch64",
                    target_feature = "neon",
                    target_endian = "little"
                ))]
                assert_eq!(neon(&h, &[byte]), 1 << (4 * i));
            }
        }
        assert_eq!(word(&[255; 8], &[255]), 0x8080_8080_8080_8080);
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    // Quantify over all eight lanes and all neighbouring octets. A low
    // seven-bit sum must never propagate a carry into the next byte.
    #[kani::proof]
    #[kani::unwind(9)]
    fn word_selects_exactly_the_matching_endpoints() {
        let bytes: [u8; 10] = kani::any();
        let needle: [u8; 3] = kani::any();
        let len: usize = kani::any();
        kani::assume((1..=3).contains(&len));
        let mask = word(&bytes, &needle[..len]);
        let mut expected = 0;
        for i in 0..8 {
            if bytes[i] == needle[0] && bytes[i + len - 1] == needle[len - 1] {
                expected |= 0x80_u64 << (8 * i);
            }
        }
        assert_eq!(mask, expected);
    }

    // An induction step for strictly increasing candidate offsets. On
    // entry, all earlier failed comparisons fit under the last allowance.
    // Charge one new failure. Either the invariant still holds at the next
    // offset or KMP resumes immediately after the rejected start.
    #[kani::proof]
    fn verification_cost_is_linear() {
        let n: usize = kani::any();
        let m: usize = kani::any();
        let offset: usize = kani::any();
        kani::assume((64..=isize::MAX as usize).contains(&n));
        kani::assume(m != 0 && m <= n / 16 && offset <= n - m);
        let mut budget = Budget::new(m);
        let cost = m.max(8);
        budget.spent = kani::any();
        kani::assume(budget.spent <= cost + offset);
        let old = budget.spent;
        let resume = budget.rejected(offset);
        assert_eq!(budget.spent, old + cost);
        assert!(budget.spent <= n + 2 * cost);
        if let Some(start) = resume {
            assert_eq!(start, offset + 1);
        } else {
            assert!(budget.spent <= cost + offset + 1);
        }
    }
}
