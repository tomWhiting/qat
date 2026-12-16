//! Small façade over QAT's existing renderer. Keep all of the pager's
//! document syntax and palette here without depending on its binary.
#[expect(dead_code,reason="the shared pager modules also provide search restart and pretty-print entry points")]
#[rustfmt::skip]
#[path="../../src"]
pub mod syntax {
    pub mod highlight;
    pub mod lang;
    pub mod markdown;
    pub mod out;
    pub mod style;
}
pub use syntax::{highlight, lang, markdown, out, style};
mod reader {
    // Match the native reader’s physical window and tick index.
    pub const CHUNK: usize = 16 * 1024;
}
use qat_source::stream::{Windows, read};
use std::io::{self, Write};
pub fn paint(text: &str, columns: usize, dest: impl Write) -> io::Result<()> {
    let mut input = text.as_bytes();
    let mut chunk = [0; reader::CHUNK];
    let n = read(&mut input, &mut chunk)?;
    let mut windows = Windows::new(&mut chunk, n)?;
    let mut out = out::Out::terminal(dest, style::Depth::Ansi256);
    let mut md = markdown::Markdown::new();
    while windows.visit(&mut input, |part| md.fragment(part, columns, &mut out))? {}
    out.reset()?;
    out.flush()
}
impl Default for markdown::Markdown {
    fn default() -> Self {
        Self::new()
    }
}
