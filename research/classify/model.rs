//! Single-byte lookup and scalar models of the SIMD arithmetic.

// Comma, quote, LF and CR have distinct low nibbles. Every unused slot
// must contain a value whose low nibble differs from that slot, even zero.
pub const TABLE: [u8; 16] = [
    255, 0, b'"', 0, 0, 0, 0, 0, 0, 0, b'\n', 0, b',', b'\r', 0, 0,
];

pub const WEIGHTS: [u8; 16] = [1, 2, 4, 8, 16, 32, 64, 128, 1, 2, 4, 8, 16, 32, 64, 128];

#[expect(
    clippy::needless_bitwise_bool,
    reason = "independent comparisons are the input to the vectorising compiler"
)]
pub const fn structural(b: u8) -> bool {
    (b == b',') | (b == b'"') | (b == b'\r') | (b == b'\n')
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn lookup() {
        let b: u8 = kani::any();
        assert_eq!(TABLE[usize::from(b & 15)] == b, structural(b));
        assert_eq!(structural(b), matches!(b, b',' | b'"' | b'\r' | b'\n'));
    }

    #[kani::proof]
    fn rank_step() {
        let b: u8 = kani::any();
        let previous: u8 = kani::any();
        kani::assume(previous < 255);
        let mask = if b == 10 { u8::MAX } else { 0 };
        assert_eq!(previous.wrapping_sub(mask), previous + u8::from(b == 10));
    }

    // Model ADDP on 16 byte lanes. Fixed indices avoid symbolic array
    // updates and expose each checked addition directly to the solver.
    fn addp(a: [u8; 16], b: [u8; 16]) -> [u8; 16] {
        [
            a[0] + a[1],
            a[2] + a[3],
            a[4] + a[5],
            a[6] + a[7],
            a[8] + a[9],
            a[10] + a[11],
            a[12] + a[13],
            a[14] + a[15],
            b[0] + b[1],
            b[2] + b[3],
            b[4] + b[5],
            b[6] + b[7],
            b[8] + b[9],
            b[10] + b[11],
            b[12] + b[13],
            b[14] + b[15],
        ]
    }

    fn lanes(bits: u16) -> [u8; 16] {
        let hit = |i: usize| if (bits >> i) & 1 != 0 { WEIGHTS[i] } else { 0 };
        [
            hit(0),
            hit(1),
            hit(2),
            hit(3),
            hit(4),
            hit(5),
            hit(6),
            hit(7),
            hit(8),
            hit(9),
            hit(10),
            hit(11),
            hit(12),
            hit(13),
            hit(14),
            hit(15),
        ]
    }

    #[kani::proof]
    fn packed_word() {
        let [a, b, c, d]: [u16; 4] = kani::any();
        let left = addp(lanes(a), lanes(b));
        let right = addp(lanes(c), lanes(d));
        let half = addp(left, right);
        let out = addp(half, half);
        let word = u64::from_le_bytes([
            out[0], out[1], out[2], out[3], out[4], out[5], out[6], out[7],
        ]);
        let expected =
            u64::from(a) | (u64::from(b) << 16) | (u64::from(c) << 32) | (u64::from(d) << 48);
        assert_eq!(word, expected);
    }

    // Eight pairs of four vectors, reduced into eight 16-bit lanes.
    #[kani::proof]
    #[kani::unwind(9)]
    fn rank_reduction() {
        let pair: [u8; 8] = kani::any();
        let mut value = 0_u16;
        for i in 0..4 {
            value += u16::from(pair[2 * i]) + u16::from(pair[2 * i + 1]);
        }
        assert!(value <= 8 * 255);
        let mut total = 0_u16;
        for _ in 0..8 {
            let contribution: u16 = kani::any();
            kani::assume(contribution <= 8 * 255);
            total += contribution;
        }
        assert!(total <= 64 * 255);
    }
}
