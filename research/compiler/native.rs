//! Single-owner handle. Only the register-only compare operation escapes.
use super::keys::Compare;

type Code = unsafe extern "C" fn(u64) -> u32;
unsafe extern "C" {
    fn patch(first: u64, second: u64) -> Option<Code>;
    fn release_code(code: Code);
}
pub struct Native(Code);

impl Native {
    pub fn new([a, b]: [u64; 2]) -> Option<Self> {
        // SAFETY: arbitrary u64 constants occupy data slots only. The
        // platform shim returns a live RX page or a null function pointer.
        unsafe { patch(a, b) }.map(Self)
    }
}
impl Compare for Native {
    fn compare(&self, word: u64) -> u32 {
        // SAFETY: stencil.S follows the C ABI, takes one integer and reads
        // only its own literals. Borrowing the owner keeps the page live.
        unsafe { (self.0)(word) }
    }
}
impl Drop for Native {
    fn drop(&mut self) {
        // SAFETY: sole owner of a successful mapping. No code pointer leaks.
        unsafe { release_code(self.0) }
    }
}
