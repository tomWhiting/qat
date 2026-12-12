//! Bit zero corresponds to the first byte. Only complete blocks reach
//! the mask kernels. Short suffixes use ordinary slice search.

use std::arch::aarch64::{
    vandq_u8, vceqq_u8, vdupq_n_u8, vget_high_u8, vget_lane_u64, vget_low_u8, vld1q_u8, vpadd_u8,
    vpaddq_u8, vqtbl1q_u8, vreinterpret_u64_u8,
};

pub const SCALAR: u8 = 1;
pub const BLOCKED: u8 = 2;
pub const NEON: u8 = 3;

#[expect(
    clippy::needless_bitwise_bool,
    reason = "preserve independent comparisons for auto-vectorisation as in R18"
)]
const fn structural(b: u8, separator: u8) -> bool {
    (b == separator) | (b == b'"') | (b == b'\r') | (b == b'\n')
}

fn scalar(block: &[u8; 64], separator: u8) -> u64 {
    let mut word = 0;
    for (i, &b) in block.iter().enumerate() {
        word |= u64::from(structural(b, separator)) << i;
    }
    word
}

fn blocked(block: &[u8; 64], separator: u8) -> u64 {
    let mut hits = [0_u8; 64];
    for i in 0..64 {
        hits[i] = u8::from(structural(block[i], separator)) << (i & 7);
    }
    let mut packed = [0; 8];
    for (row, byte) in hits.as_chunks::<8>().0.iter().zip(&mut packed) {
        *byte = row.iter().fold(0, |bits, &bit| bits | bit);
    }
    u64::from_le_bytes(packed)
}

// As in R18, every unused slot contains a byte with a different low
// nibble. Tab, comma, quote, LF and CR have distinct low nibbles.
const CSV: [u8; 16] = [
    255, 0, b'"', 0, 0, 0, 0, 0, 0, 0, b'\n', 0, b',', b'\r', 0, 0,
];
const TSV: [u8; 16] = [
    255, 0, b'"', 0, 0, 0, 0, 0, 0, b'\t', b'\n', 0, 0, b'\r', 0, 0,
];
const WEIGHTS: [u8; 16] = [1, 2, 4, 8, 16, 32, 64, 128, 1, 2, 4, 8, 16, 32, 64, 128];

#[inline]
fn neon(block: &[u8; 64], separator: u8) -> u64 {
    let lookup = if separator == b',' { &CSV } else { &TSV };
    // SAFETY: this experiment requires little-endian AArch64 with NEON
    // enabled. All six loads have 16 readable, byte-aligned input bytes.
    // Pairwise sums cover at most eight disjoint bit weights each.
    unsafe {
        let table = vld1q_u8(lookup.as_ptr());
        let weights = vld1q_u8(WEIGHTS.as_ptr());
        let mut lanes = [vdupq_n_u8(0); 4];
        for (lane, part) in lanes.iter_mut().zip(block.as_chunks::<16>().0) {
            let data = vld1q_u8(part.as_ptr());
            let candidate = vqtbl1q_u8(table, vandq_u8(data, vdupq_n_u8(15)));
            *lane = vandq_u8(weights, vceqq_u8(data, candidate));
        }
        let a = vpaddq_u8(lanes[0], lanes[1]);
        let b = vpaddq_u8(lanes[2], lanes[3]);
        let c = vpaddq_u8(a, b);
        let packed = vpadd_u8(vget_low_u8(c), vget_high_u8(c));
        vget_lane_u64::<0>(vreinterpret_u64_u8(packed))
    }
}

pub fn mask<const K: u8>(block: &[u8; 64], separator: u8) -> u64 {
    match K {
        SCALAR => scalar(block, separator),
        BLOCKED => blocked(block, separator),
        NEON => neon(block, separator),
        _ => unreachable!(),
    }
}

fn direct(bytes: &[u8], separator: u8, quoted: bool) -> Option<usize> {
    if quoted {
        bytes.iter().position(|&b| b == b'"')
    } else {
        bytes
            .iter()
            .position(|&b| b == separator || matches!(b, b'\r' | b'\n' | b'"'))
    }
}

/// Delay classification until a run crosses 16 bytes. Even with overlapping
/// reads each mask now follows 16 committed bytes. A quoted field containing
/// other punctuation falls back to direct quote search at the first such hit.
pub fn delayed<const K: u8>(bytes: &[u8], separator: u8, quoted: bool) -> Option<usize> {
    let prefix = bytes.len().min(16);
    if let Some(hit) = direct(&bytes[..prefix], separator, quoted) {
        return Some(hit);
    }
    let mut i = prefix;
    while let Some(block) = bytes[i..].first_chunk::<64>() {
        let word = mask::<K>(block, separator);
        if word != 0 {
            i += word.trailing_zeros() as usize;
            if !quoted || bytes[i] == b'"' {
                return Some(i);
            }
            break;
        }
        i += 64;
    }
    direct(&bytes[i..], separator, quoted).map(|n| i + n)
}

/// Valid for one borrowed read. Searches within that read always use
/// successively shorter suffixes with a common end. Never retain a mask
/// across calls that borrow new source bytes.
pub struct Cache {
    word: u64,
    after: usize,
}

impl Cache {
    pub const fn new() -> Self {
        Self {
            word: 0,
            after: usize::MAX,
        }
    }

    pub fn find<const K: u8>(
        &mut self,
        bytes: &[u8],
        separator: u8,
        quoted: bool,
    ) -> Option<usize> {
        let mut i = 0;
        loop {
            let remaining = bytes.len() - i;
            if remaining <= self.after {
                let Some(block) = bytes[i..].first_chunk::<64>() else {
                    return direct(&bytes[i..], separator, quoted).map(|n| i + n);
                };
                self.word = mask::<K>(block, separator);
                self.after = remaining - 64;
            }
            let width = remaining - self.after;
            let mut hits = self.word >> (64 - width);
            while hits != 0 {
                let at = i + hits.trailing_zeros() as usize;
                if !quoted || bytes[at] == b'"' {
                    return Some(at);
                }
                hits &= hits - 1;
            }
            i += width;
        }
    }
}
