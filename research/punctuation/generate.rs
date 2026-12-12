//! Make a private experiment copy with a second entry point. Require
//! exactly the production search expressions measured by this experiment.
//! Refuse to emit an unused callback if the reference changes.

fn main() {
    let source = include_str!("../../crates/qat-table/src/lib.rs");
    let start = source.find("    pub fn next(").expect("scanner entry");
    let end = source.find("    /// Apply true EOF").expect("end of next");
    #[expect(
        clippy::disallowed_methods,
        reason = "rewrite only the fixed source method at generation time"
    )]
    let mut method = source[start..end].to_owned();
    for (needle, replacement) in [
        (
            "pub fn next(&mut self, bytes: &mut &[u8])",
            "pub fn next_with(&mut self, bytes: &mut &[u8], find: &mut impl FnMut(&[u8], u8, bool) -> Option<usize>)",
        ),
        (
            r#"input[i..limit].iter().position(|&b| b == b'"')"#,
            "find(&input[i..limit], self.separator, true)",
        ),
        (
            r#"input[i..limit]
                        .iter()
                        .position(|&b| b == self.separator || matches!(b, b'\r' | b'\n' | b'"'))"#,
            "find(&input[i..limit], self.separator, false)",
        ),
    ] {
        assert_eq!(method.matches(needle).count(), 1, "{needle}");
        method = method.replace(needle, replacement);
    }
    print!("{source}\nimpl Scanner {{\n{method}}}\n");
}
