//! A probe is pure. Zero declines at the current element. Otherwise four
//! 16-bit lanes hold object length, selection, projection start and end.
//! Input was validated by the host. A zero projection denotes absence.
use lodestone_jq::Plan;

// Any zero byte after XOR flags a quote or a backslash. Only use the
// test to skip whole clean words. Locate the delimiter bytewise.
fn ordinary(word: &[u8; 8]) -> bool {
    let x = u64::from_ne_bytes(*word);
    let zero = |v: u64| v.wrapping_sub(0x0101_0101_0101_0101) & !v & 0x8080_8080_8080_8080;
    zero(x ^ u64::from_ne_bytes([34; 8])) | zero(x ^ u64::from_ne_bytes([92; 8])) == 0
}

pub fn probe(bytes: &[u8], plan: &Plan<'_>) -> u64 {
    // Every slice and offset stays inside the caller's one scan interval.
    let mut pos = 1;
    let mut selected = false;
    let mut span = 0;
    if bytes.first() != Some(&b'{') {
        return 0;
    }
    loop {
        if bytes.get(pos) != Some(&b'"') {
            return 0;
        }
        pos += 1;
        let name = pos;
        loop {
            match bytes.get(pos) {
                Some(b'"') => break,
                None | Some(b'\\') => return 0,
                _ => pos += 1,
            }
        }
        let key = &bytes[name..pos];
        if bytes.get(pos + 1) != Some(&b':') {
            return 0;
        }
        pos += 2;
        let start = pos;
        let mut equal = false;
        match bytes.get(pos) {
            Some(b'"') => {
                pos += 1;
                if key != plan.test.as_bytes() {
                    while let Some(w) = bytes[pos..].first_chunk::<8>() {
                        if !ordinary(w) {
                            break;
                        }
                        pos += 8;
                    }
                }
                loop {
                    match bytes.get(pos) {
                        Some(b'"') => break,
                        None | Some(b'\\') => return 0,
                        _ => pos += 1,
                    }
                }
                equal = bytes[start + 1..pos] == *plan.expected.as_bytes();
                pos += 1;
            }
            None | Some(b'{' | b'[') => return 0,
            _ => loop {
                match bytes.get(pos) {
                    Some(b',' | b'}') => break,
                    None | Some(0..=32) => return 0,
                    _ => pos += 1,
                }
            },
        }
        if key == plan.test.as_bytes() {
            selected = equal
        }
        if key == plan.project.as_bytes() {
            span = ((start as u64) << 32) | ((pos as u64) << 48)
        }
        match bytes.get(pos) {
            Some(b',') => pos += 1,
            Some(b'}') if matches!(bytes.get(pos + 1), Some(b',' | b']')) => {
                return span | ((selected as u64) << 16) | (pos + 1) as u64;
            }
            _ => return 0,
        }
    }
}

pub struct Flat;
impl super::keys::Keys for Flat {
    fn element(&self, bytes: &[u8], plan: &Plan<'_>) -> u64 {
        probe(bytes, plan)
    }
}
