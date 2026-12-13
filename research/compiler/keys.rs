//! The two slots form a bit mask. A failed guard resolves just this key.
//! No upstream pull, output or logical charge can happen inside this block.
use lodestone_jq::Plan;
use lodestone_json::{Cancelled, Value};

pub trait Keys {
    fn lookup(
        &self,
        key: Value<'_>,
        plan: &Plan<'_>,
        stop: &mut impl FnMut() -> bool,
    ) -> Result<u32, Cancelled>;
}

pub struct Decoded;
impl Keys for Decoded {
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
