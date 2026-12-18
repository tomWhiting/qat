//! Shared line framing for optional out-of-process helpers.
#![forbid(unsafe_code)]
#[path = "../src/json.rs"]
pub mod json;
use std::io::{self, BufRead, Read};

#[expect(
    clippy::disallowed_types,
    reason = "one frame with a caller supplied byte bound"
)]
pub fn lines(
    mut input: impl BufRead,
    max: u64,
    mut accept: impl FnMut(String) -> io::Result<()>,
) -> io::Result<()> {
    loop {
        let mut line = String::new();
        if input.by_ref().take(max).read_line(&mut line)? == 0 {
            return Ok(());
        }
        if !line.ends_with('\n') {
            return Err(io::Error::other("incomplete or oversized worker frame"));
        }
        accept(line)?;
    }
}
