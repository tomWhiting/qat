//! Compiled only for little-endian `AArch64` with NEON enabled.

use std::arch::aarch64::{
    uint8x16_t, vaddvq_u16, vandq_u8, vceqq_u8, vdupq_n_u8, vget_high_u8, vget_lane_u64,
    vget_low_u8, vld1q_u8, vpadalq_u8, vpadd_u8, vpaddlq_u8, vpaddq_u8, vqtbl1q_u8,
    vreinterpret_u64_u8, vsubq_u8,
};
use std::arch::asm;

use super::{
    batched, classify,
    model::{TABLE, WEIGHTS},
};

fn load(bytes: &[u8; 16]) -> uint8x16_t {
    // SAFETY: NEON is enabled. The vector is readable. LD1 only requires
    // byte alignment in ordinary memory.
    unsafe { vld1q_u8(bytes.as_ptr()) }
}

#[inline(never)]
pub fn neon_rank(bytes: &[u8]) -> usize {
    // SAFETY: this module requires NEON at compile time.
    unsafe { rank_inner(bytes) }
}

#[inline]
#[target_feature(enable = "neon")]
fn rank_inner(bytes: &[u8]) -> usize {
    let lf = vdupq_n_u8(10);
    batched(bytes, |batch| {
        let mut sums = [vdupq_n_u8(0); 4];
        for block in batch {
            for (sum, part) in sums.iter_mut().zip(block.as_chunks::<16>().0) {
                // An equality mask is 0xff. Subtraction counts hits modulo 256.
                *sum = vsubq_u8(*sum, vceqq_u8(load(part), lf));
            }
        }
        let mut pairs = vpaddlq_u8(sums[0]);
        for &sum in &sums[1..] {
            pairs = vpadalq_u8(pairs, sum);
        }
        vaddvq_u16(pairs)
    })
}

#[inline(never)]
pub fn asm_rank(bytes: &[u8]) -> usize {
    batched(bytes, |batch| {
        let total: u16;
        // SAFETY: batched passes 1..=255 complete 64-byte blocks. The two
        // unaligned LDPs read exactly one such block per iteration. Only the
        // local pointer advances. All modified registers are outputs and
        // the flags are clobbered. The zero-extended result fits in 16 bits.
        unsafe {
            asm!(
                "movi v0.16b, #0",
                "movi v1.16b, #0",
                "movi v2.16b, #0",
                "movi v3.16b, #0",
                "movi v4.16b, #10",
                "2:",
                "ldp q16, q17, [{p}]",
                "ldp q18, q19, [{p}, #32]",
                "add {p}, {p}, #64",
                "cmeq v16.16b, v16.16b, v4.16b",
                "cmeq v17.16b, v17.16b, v4.16b",
                "cmeq v18.16b, v18.16b, v4.16b",
                "cmeq v19.16b, v19.16b, v4.16b",
                "sub v0.16b, v0.16b, v16.16b",
                "sub v1.16b, v1.16b, v17.16b",
                "sub v2.16b, v2.16b, v18.16b",
                "sub v3.16b, v3.16b, v19.16b",
                "subs {n}, {n}, #1",
                "b.ne 2b",
                "uaddlp v16.8h, v0.16b",
                "uadalp v16.8h, v1.16b",
                "uadalp v16.8h, v2.16b",
                "uadalp v16.8h, v3.16b",
                "addv h16, v16.8h",
                "umov {total:w}, v16.h[0]",
                p = inout(reg) batch.as_ptr() => _,
                n = inout(reg) batch.len() => _,
                total = lateout(reg) total,
                out("v0") _, out("v1") _, out("v2") _, out("v3") _, out("v4") _,
                out("v16") _, out("v17") _, out("v18") _, out("v19") _,
                options(readonly, nostack, pure)
            );
        }
        total
    })
}

#[inline(never)]
pub fn neon_masks(bytes: &[u8], dst: &mut [u64]) {
    // SAFETY: this module requires NEON at compile time.
    unsafe { masks_inner(bytes, dst) }
}

#[inline]
#[target_feature(enable = "neon")]
fn masks_inner(bytes: &[u8], dst: &mut [u64]) {
    let table = load(&TABLE);
    let weights = load(&WEIGHTS);
    classify(bytes, dst, |block| {
        let mut lanes = [vdupq_n_u8(0); 4];
        for (lane, part) in lanes.iter_mut().zip(block.as_chunks::<16>().0) {
            let data = load(part);
            let candidate = vqtbl1q_u8(table, vandq_u8(data, vdupq_n_u8(15)));
            *lane = vandq_u8(weights, vceqq_u8(data, candidate));
        }
        // The weights within each group of eight are disjoint bits.
        let a = vpaddq_u8(lanes[0], lanes[1]);
        let b = vpaddq_u8(lanes[2], lanes[3]);
        let c = vpaddq_u8(a, b);
        let packed = vpadd_u8(vget_low_u8(c), vget_high_u8(c));
        vget_lane_u64::<0>(vreinterpret_u64_u8(packed))
    });
}

#[inline(never)]
pub fn asm_masks(bytes: &[u8], dst: &mut [u64]) {
    let table = load(&TABLE);
    let weights = load(&WEIGHTS);
    // SAFETY: this module requires NEON at compile time.
    let low = unsafe { vdupq_n_u8(15) };
    classify(bytes, dst, |block| {
        let mask: u64;
        // SAFETY: block is a complete [u8; 64]. Both LDPs are in bounds.
        // Every scratch register is declared. No stores, stack or flag changes.
        unsafe {
            asm!(
                "ldp q16, q17, [{p}]",
                "ldp q18, q19, [{p}, #32]",
                "and v20.16b, v16.16b, {low:v}.16b",
                "and v21.16b, v17.16b, {low:v}.16b",
                "and v22.16b, v18.16b, {low:v}.16b",
                "and v23.16b, v19.16b, {low:v}.16b",
                "tbl v20.16b, {{{table:v}.16b}}, v20.16b",
                "tbl v21.16b, {{{table:v}.16b}}, v21.16b",
                "tbl v22.16b, {{{table:v}.16b}}, v22.16b",
                "tbl v23.16b, {{{table:v}.16b}}, v23.16b",
                "cmeq v16.16b, v16.16b, v20.16b",
                "cmeq v17.16b, v17.16b, v21.16b",
                "cmeq v18.16b, v18.16b, v22.16b",
                "cmeq v19.16b, v19.16b, v23.16b",
                "and v16.16b, v16.16b, {weights:v}.16b",
                "and v17.16b, v17.16b, {weights:v}.16b",
                "and v18.16b, v18.16b, {weights:v}.16b",
                "and v19.16b, v19.16b, {weights:v}.16b",
                "addp v16.16b, v16.16b, v17.16b",
                "addp v18.16b, v18.16b, v19.16b",
                "addp v16.16b, v16.16b, v18.16b",
                "addp v16.16b, v16.16b, v16.16b",
                "fmov {mask}, d16",
                p = in(reg) block.as_ptr(), low = in(vreg) low,
                table = in(vreg) table, weights = in(vreg) weights,
                mask = lateout(reg) mask,
                out("v16") _, out("v17") _, out("v18") _, out("v19") _,
                out("v20") _, out("v21") _, out("v22") _, out("v23") _,
                options(readonly, nostack, pure, preserves_flags)
            );
        }
        mask
    });
}
