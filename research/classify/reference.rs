//! Identical source compiled with LLVM vectorisation disabled (scalar)
//! and with the compiler defaults (iterator).

#[expect(
    clippy::naive_bytecount,
    reason = "the simple iterator is the reference under measurement"
)]
#[inline(never)]
pub fn rank(bytes: &[u8]) -> usize {
    bytes.iter().filter(|&&b| b == b'\n').count()
}

pub fn bits(bytes: &[u8]) -> u64 {
    let mut mask = 0;
    for (i, &b) in bytes.iter().enumerate() {
        mask |= u64::from(matches!(b, b',' | b'"' | b'\r' | b'\n')) << i;
    }
    mask
}

#[inline(never)]
pub fn masks(bytes: &[u8], dst: &mut [u64]) {
    assert_eq!(dst.len(), bytes.len().div_ceil(64));
    for (block, result) in bytes.chunks(64).zip(dst) {
        *result = bits(block);
    }
}
