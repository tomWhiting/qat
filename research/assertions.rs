//! R27. One fixed ASCII expression, (?<=id=)[0-9]{4}(?=;).
//! Reject any wrong span or overread. Compare assembly to intrinsics and
//! a direct scalar walk with the same verification and output accounting.
//! rustc --edition 2024 -O -C target-cpu=native research/assertions.rs -o /tmp/assertions
use std::{hint::black_box, time::Instant};
type Scan = fn(&[u8], &mut dyn FnMut(usize));

fn accepts(s: &[u8]) -> bool {
    s.starts_with(b"id=") && s[7] == b';' && s[3..7].iter().all(u8::is_ascii_digit)
}

fn scalar(data: &[u8], emit: &mut dyn FnMut(usize)) {
    for (i, w) in data.windows(8).enumerate() {
        if accepts(w) {
            emit(i + 3);
        }
    }
}

#[cfg(all(
    target_arch = "aarch64",
    target_feature = "neon",
    target_endian = "little"
))]
mod arm {
    use super::accepts;
    use std::arch::{aarch64::*, asm};

    // Each packed nibble represents one possible assertion start. A
    // 23-byte window covers 16 starts with 7 bytes of right context.
    fn mask<const ASM: bool>(block: &[u8; 23]) -> u64 {
        let p = block.as_ptr();
        // SAFETY: both unaligned reads are enclosed by block[2..23].
        // NEON is required by cfg. Both scratch registers are outputs.
        // No stores, stack use, flag changes or access outside the block.
        unsafe {
            let eq = vdupq_n_u8(b'=');
            let semi = vdupq_n_u8(b';');
            if ASM {
                let result;
                asm!(
                    "ldur q16, [{p}, #2]",
                    "ldur q17, [{p}, #7]",
                    "cmeq v16.16b, v16.16b, {eq:v}.16b",
                    "cmeq v17.16b, v17.16b, {semi:v}.16b",
                    "and v16.16b, v16.16b, v17.16b",
                    "shrn v16.8b, v16.8h, #4",
                    "fmov {result}, d16",
                    p=in(reg)p, eq=in(vreg)eq, semi=in(vreg)semi,
                    out("v16")_,out("v17")_, result=lateout(reg)result,
                    options(pure,readonly,nostack,preserves_flags)
                );
                result
            } else {
                let a = vceqq_u8(vld1q_u8(p.add(2)), eq);
                let b = vceqq_u8(vld1q_u8(p.add(7)), semi);
                let packed = vshrn_n_u16::<4>(vreinterpretq_u16_u8(vandq_u8(a, b)));
                vget_lane_u64::<0>(vreinterpret_u64_u8(packed))
            }
        }
    }

    pub fn scan<const ASM: bool>(data: &[u8], emit: &mut dyn FnMut(usize)) {
        let mut pos = 0;
        while let Some(w) = data[pos..].first_chunk::<23>() {
            let mut bits = mask::<ASM>(w) & 0x1111_1111_1111_1111;
            while bits != 0 {
                let lane = (bits.trailing_zeros() / 4) as usize;
                if accepts(&w[lane..]) {
                    emit(pos + lane + 3);
                }
                bits &= bits - 1;
            }
            pos += 16;
        }
        super::scalar(&data[pos..], &mut |i| emit(pos + i));
    }
}

fn positions(data: &[u8], method: Scan) -> Vec<usize> {
    let mut hits = Vec::new();
    method(data, &mut |i| hits.push(i));
    hits
}

fn main() {
    let methods: &[(&str, Scan)] = &[
        ("scalar", scalar),
        #[cfg(all(
            target_arch = "aarch64",
            target_feature = "neon",
            target_endian = "little"
        ))]
        ("intrinsics", arm::scan::<false>),
        #[cfg(all(
            target_arch = "aarch64",
            target_feature = "neon",
            target_endian = "little"
        ))]
        ("assembly", arm::scan::<true>),
    ];
    for start in 0..48 {
        let mut input = [0xff; 64];
        input[start..start + 8].copy_from_slice(b"id=9021;");
        for n in 0..=64 {
            let expected = if n >= start + 8 {
                vec![start + 3]
            } else {
                vec![]
            };
            for &(_, method) in methods {
                assert_eq!(positions(&input[..n], method), expected);
            }
        }
    }
    for (kind, unit) in [
        ("sparse", &b"id=9021;"[..]),
        ("dense", b"id=9021;"),
        ("false", b"xx=abcd;"),
    ] {
        let mut input = vec![b'x'; 1 << 20];
        for part in input.chunks_exact_mut(if kind == "sparse" { 1009 } else { 8 }) {
            part[..8].copy_from_slice(unit);
        }
        let expected = positions(&input, scalar);
        for &(_, method) in methods {
            assert_eq!(positions(&input, method), expected);
        }
        for run in 0..7 {
            for i in 0..methods.len() {
                let (label, scan) = methods[(i + run) % methods.len()];
                let mut sum = 0usize;
                let stamp = Instant::now();
                for _ in 0..32 {
                    scan(black_box(&input), &mut |p| sum = sum.wrapping_add(p));
                }
                let ns = stamp.elapsed().as_nanos() / 32;
                assert_eq!(black_box(sum), 32 * expected.iter().sum::<usize>());
                println!("{kind} {label} {ns}");
            }
        }
    }
}
