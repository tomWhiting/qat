//! Small façade over QAT's existing renderer. Keep all of the pager's
//! document syntax and palette here without depending on its binary.
#[expect(dead_code,reason="the shared pager modules also provide search restart and pretty-print entry points")]
#[rustfmt::skip]
#[path="../../src"]
pub mod syntax {
    pub mod highlight;
    pub mod lang;
    // The pager window uses Unix page limits. Wasm only requests the lexer.
    #[cfg(unix)]
    pub mod markdown;
    pub mod out;
    pub mod style;
}
#[cfg(unix)]
pub use syntax::markdown;
pub use syntax::{highlight, lang, out, style};
#[cfg(unix)]
mod reader {
    // Match the native reader’s physical window and tick index.
    pub const CHUNK: usize = 16 * 1024;
}
#[cfg(unix)]
use qat_source::stream::{Windows, read};
use std::io::{self, Write};
#[cfg(unix)]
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
#[cfg(unix)]
impl Default for markdown::Markdown {
    fn default() -> Self {
        Self::new()
    }
}

/// Keep editable bytes and search hits intact. Map only the requested range
/// through lexer styles, leaving Markdown delimiters and spacing in place.
pub fn source(
    text: &[u8],
    selection: std::ops::Range<usize>,
    dest: impl Write,
) -> io::Result<Option<std::ops::Range<usize>>> {
    use highlight::Highlighter;
    use style::Style;
    let mut out = out::Out::terminal(dest, style::Depth::Ansi256);
    out.track(text, selection);
    let head = text.trim_ascii_start();
    let lang = if matches!(head.first(), Some(b'{' | b'[')) {
        &lang::JSON
    } else {
        lang::detect(None, head)
    };
    let mut code = (lang.kind == lang::Kind::Code).then(|| Highlighter::new(lang));
    let mut fence = None;
    for line in text.split_inclusive(|b| *b == b'\n') {
        let trimmed = line.trim_ascii();
        if let Some(&marker @ (b'\x60' | b'~')) = trimmed.first() {
            let size = trimmed.iter().take_while(|b| **b == marker).count();
            if size >= 3 {
                let info = trimmed[size..].trim_ascii();
                if fence.is_none() {
                    fence = Some((marker, size));
                    code = lang::by_name(info).map(Highlighter::new);
                    out.paint(style::theme::FENCE, line)?;
                    continue;
                } else if fence.is_some_and(|(m, n)| marker == m && size >= n) && info.is_empty() {
                    fence = None;
                    code = None;
                    out.paint(style::theme::FENCE, line)?;
                    continue;
                }
            }
        }
        if let Some(highlighter) = code.as_mut() {
            highlighter.line(line, &mut out)?;
        } else {
            out.paint(Style::PLAIN, line)?;
        }
    }
    out.reset()?;
    out.flush()?;
    Ok(out.mapped())
}

#[test]
fn editable_syntax_tracks_original_bytes() {
    for input in [
        "\x60\x60\x60rust\nfn main() {}\n\x60\x60\x60",
        "{\"main\":42}",
        "#!/bin/sh\necho main",
    ] {
        let start = input.find("main").unwrap();
        let mut styled = Vec::new();
        let span = source(input.as_bytes(), start..start + 4, &mut styled)
            .unwrap()
            .unwrap();
        assert_eq!(&styled[span], b"main");
        assert!(styled.contains(&0x1b));
    }
}
