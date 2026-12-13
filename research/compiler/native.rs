//! Single-owner handles. Neither entry point exposes the executable page.
use super::keys::Compare;
use lodestone_jq::Plan;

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

type Probe = unsafe extern "C" fn(*const u8, usize) -> u64;
unsafe extern "C" {
    fn patch_element(test: u64, project: u64, low: u64, high: u64) -> Option<Probe>;
    fn release_element(code: Probe);
    fn direct_element(data: *const u8, len: usize, words: *const u64) -> u64;
}
pub struct Element<'p>(Probe, &'p Plan<'p>);

// Only these operands are embedded in the element body. Root lookup,
// instruction positions and budgets always come from the active cursor.
pub fn agrees(bound: &Plan<'_>, plan: &Plan<'_>) -> bool {
    std::ptr::eq(bound, plan)
        || (bound.test == plan.test
            && bound.project == plan.project
            && bound.expected == plan.expected)
}

pub struct Direct<'p>([u64; 4], &'p Plan<'p>);
impl<'p> Direct<'p> {
    pub fn new(plan: &'p Plan<'p>) -> Option<Self> {
        // Identifiers and unescaped string literals from the compiler
        // cannot contain a leading zero byte. Reject over-wide constants.
        fn pack(s: &str) -> u128 {
            s.bytes().fold(0, |a, b| (a << 8) | u128::from(b))
        }
        if plan.test.len() > 8 || plan.project.len() > 8 || plan.expected.len() > 16 {
            return None;
        }
        let text = pack(plan.expected);
        Some(Self(
            [
                pack(plan.test) as u64,
                pack(plan.project) as u64,
                text as u64,
                (text >> 64) as u64,
            ],
            plan,
        ))
    }
}
impl super::keys::Keys for Direct<'_> {
    fn element(&self, bytes: &[u8], plan: &Plan<'_>) -> u64 {
        if !agrees(self.1, plan) {
            return 0;
        }
        // SAFETY: the static entry reads four aligned u64s then joins
        // the same checked window traversal as the installed copy.
        unsafe { direct_element(bytes.as_ptr(), bytes.len(), self.0.as_ptr()) }
    }
}
impl<'p> Element<'p> {
    pub fn new(plan: &'p Plan<'p>) -> Option<Self> {
        let Direct([test, project, lo, hi], _) = Direct::new(plan)?;
        // SAFETY: install copies into four dedicated data words only.
        unsafe { patch_element(test, project, lo, hi) }.map(|code| Self(code, plan))
    }

    pub fn probe(&self, bytes: &[u8]) -> u64 {
        // SAFETY: element.S checks the extent before each byte or vector load,
        // including the delimiter. No writes, calls or retained pointers.
        // The slice and immutable mapping both outlive this call.
        unsafe { (self.0)(bytes.as_ptr(), bytes.len()) }
    }
}
impl Drop for Element<'_> {
    fn drop(&mut self) {
        // SAFETY: the constructor acquired one page and this owner is unique.
        unsafe { release_element(self.0) }
    }
}

impl super::keys::Keys for Element<'_> {
    fn element(&self, bytes: &[u8], plan: &Plan<'_>) -> u64 {
        if !agrees(self.1, plan) {
            return 0;
        }
        self.probe(bytes)
    }
}

#[test]
fn reads_stop_at_an_inaccessible_page() {
    unsafe extern "C" {
        fn check_window(probe: Probe, words: *const u64, data: *const u8, len: usize);
    }
    let plan = lodestone_jq::Query::compile(super::FILTER)
        .unwrap()
        .lower()
        .unwrap();
    let words = Direct::new(&plan).unwrap();
    let compiled = Element::new(&plan).unwrap();
    let data =
        br#"{"role":"assistant","content":"abcdefghijklmnopqrstuvwxyz0123456789","other":false}]"#;
    // SAFETY: the mapping, four packed constants and complete slice live
    // across the call. The shim releases its two-page region before return.
    unsafe { check_window(compiled.0, words.0.as_ptr(), data.as_ptr(), data.len()) }
}
