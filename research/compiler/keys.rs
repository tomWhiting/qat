//! The two slots form a bit mask. A failed guard resolves just this key.
//! No upstream pull, output or logical charge can happen inside this block.
use lodestone_jq::Plan;
use lodestone_json::{Cancelled, Value};

pub trait Keys {
    const OFFER: Option<usize> = None;
    // R49 only classifies keys. R51 can recognise a complete element.
    fn element(&self, _bytes: &[u8], _plan: &Plan<'_>) -> u64 {
        0
    }

    fn lookup(
        &self,
        key: Value<'_>,
        plan: &Plan<'_>,
        stop: &mut impl FnMut() -> bool,
    ) -> Result<u32, Cancelled> {
        let a = key.equals_str_with(plan.test, &mut *stop)?;
        let b = key.equals_str_with(plan.project, stop)?;
        Ok(u32::from(a) | (u32::from(b) << 1))
    }
}

pub struct Decoded;
impl Keys for Decoded {}

// Neither an ASCII identifier nor a validated raw string contains a
// literal zero. A decoded NUL must pass through the escaped path.
fn word(bytes: &[u8]) -> Option<u64> {
    if bytes.len() > 8 || bytes.contains(&b'\\') {
        return None;
    }
    let mut buf = [0; 8];
    buf[..bytes.len()].copy_from_slice(bytes);
    Some(u64::from_le_bytes(buf))
}
pub fn constants(plan: &Plan<'_>) -> Option<[u64; 2]> {
    Some([word(plan.test.as_bytes())?, word(plan.project.as_bytes())?])
}

pub trait Compare {
    fn compare(&self, word: u64) -> u32;
}
impl Compare for [u64; 2] {
    fn compare(&self, word: u64) -> u32 {
        u32::from(word == self[0]) | (u32::from(word == self[1]) << 1)
    }
}
impl<T: Compare> Keys for T {
    fn lookup(
        &self,
        key: Value<'_>,
        plan: &Plan<'_>,
        stop: &mut impl FnMut() -> bool,
    ) -> Result<u32, Cancelled> {
        let raw = key.raw();
        match word(&raw[1..raw.len() - 1]) {
            Some(w) => Ok(self.compare(w)),
            None => Decoded.lookup(key, plan, stop),
        }
    }
}

// A failed probe leaves the same element for the general paired walk.
// WIDTH includes the delimiter needed to prove a complete object.
#[cfg(any(test, all(native, not(heap_peak))))]
pub struct Hybrid<'a, K, const WIDTH: usize, const SHARE: bool = false>(pub &'a K);
#[cfg(any(test, all(native, not(heap_peak))))]
impl<K: Keys, const WIDTH: usize, const SHARE: bool> Keys for Hybrid<'_, K, WIDTH, SHARE> {
    const OFFER: Option<usize> = Some(if SHARE {
        WIDTH
    } else {
        lodestone_json::CHECKPOINT_BYTES
    });

    fn element(&self, bytes: &[u8], plan: &Plan<'_>) -> u64 {
        self.0.element(&bytes[..bytes.len().min(WIDTH)], plan)
    }
}
