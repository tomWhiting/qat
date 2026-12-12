//! Dispatch one source. Numbering follows physical input, before any
//! Markdown markers disappear or code spans acquire colour.

use std::io::{self, Read, Write};

use qat_source::lines::{End, Fragment, Lines};
use qat_source::stream::{Windows, read};
use qat_view::gutter::Gutter;

use crate::highlight::Highlighter;
use crate::lang::{self, Kind, Lang};
use crate::markdown::Markdown;
use crate::out::Out;
use crate::style::{Depth, Style, theme};
use crate::term;

pub const CHUNK: usize = 1 << 14;

/// A label always begins a new row, even after an unterminated operand.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Numbering {
    Off,
    Ready,
    Unterminated,
}

/// Presentation choices for a sequence of operands.
pub struct Show {
    pub lang: Option<&'static Lang>,
    pub tty: bool,
    pub headers: bool,
    pub numbering: Numbering,
}

impl Show {
    pub fn file<W: Write>(&mut self, name: &std::ffi::OsStr, out: &mut Out<W>) -> io::Result<()> {
        if name == "-" {
            self.stream(None, &mut io::stdin().lock(), out)
        } else {
            let path = std::path::Path::new(name);
            self.stream(Some(path), &mut std::fs::File::open(path)?, out)
        }
    }

    pub fn stream<W: Write>(
        &mut self,
        path: Option<&std::path::Path>,
        input: &mut impl Read,
        out: &mut Out<W>,
    ) -> io::Result<()> {
        let numbered = self.numbering != Numbering::Off;
        if !numbered && out.depth() == Depth::None {
            return out.copy(input);
        }

        let mut chunk = [0; CHUNK];
        let len = read(input, &mut chunk)?;
        let head = &chunk[..len];

        if self.numbering == Numbering::Unterminated && (self.headers || len > 0) {
            out.paint(Style::PLAIN, b"\n")?;
            self.numbering = Numbering::Ready;
        }
        if self.headers {
            let name = path.unwrap_or_else(|| std::path::Path::new("standard input"));
            out.paint(theme::NOTICE, name.as_os_str().as_encoded_bytes())?;
            out.paint(Style::PLAIN, b"\n")?;
        }
        if len == 0 {
            return Ok(());
        }
        let binary = head.contains(&0);
        if binary && self.tty {
            return out.paint(theme::NOTICE, b"binary data, not shown; qat -p shows it\n");
        }

        let mut gutter = numbered.then(Gutter::default);
        let mut prefix = |out: &mut Out<W>| -> io::Result<usize> {
            if let Some(ref mut labels) = gutter {
                let label = labels.advance().ok_or(io::ErrorKind::InvalidData)?;
                out.paint(Style::PLAIN, label)?;
                // The label ends with a tab. Assume the usual eight-column stops.
                return Ok(label.len().next_multiple_of(8));
            }
            Ok(0)
        };
        let language = if binary || out.depth() == Depth::None {
            &lang::PLAIN
        } else {
            self.lang.unwrap_or_else(|| lang::detect(path, head))
        };
        let mut render = match language.kind {
            Kind::Plain if !numbered => {
                out.paint(Style::PLAIN, head)?;
                return out.copy(input);
            }
            Kind::Plain => {
                let mut lines = Lines::default();
                let mut n = len;
                while n > 0 {
                    for part in lines.feed(&chunk[..n]) {
                        if part.starts_line {
                            prefix(out)?;
                        }
                        out.paint(Style::PLAIN, part.bytes)?;
                        self.numbering = if part.end == End::Open {
                            Numbering::Unterminated
                        } else {
                            Numbering::Ready
                        };
                    }
                    out.flush()?;
                    n = read(input, &mut chunk)?;
                }
                return Ok(());
            }
            Kind::Code => Render::Code(Highlighter::new(language)),
            Kind::Markdown => Render::Markdown(Markdown::new(), term::width()),
        };

        let mut windows = Windows::new(&mut chunk, len)?;
        while windows.visit(input, |part| {
            let margin = if part.starts_line { prefix(out)? } else { 0 };
            let consumed = render.fragment(part, margin, out)?;
            if numbered {
                self.numbering = if matches!(part.end, End::Eof | End::Open) {
                    Numbering::Unterminated
                } else {
                    Numbering::Ready
                };
            }
            Ok(consumed)
        })? {
            out.flush()?;
        }
        out.reset()
    }
}

enum Render {
    Code(Highlighter),
    Markdown(Markdown, usize),
}

impl Render {
    fn fragment<W: Write>(
        &mut self,
        part: &Fragment<'_>,
        margin: usize,
        out: &mut Out<W>,
    ) -> io::Result<usize> {
        match self {
            Self::Code(h) => h.fragment(part, out),
            Self::Markdown(m, columns) => m.fragment(part, columns.saturating_sub(margin), out),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    struct Limited<'a> {
        data: &'a [u8],
        max: usize,
    }

    impl Read for Limited<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.max.min(buf.len());
            self.data.read(&mut buf[..n])
        }
    }

    fn render(data: &[u8], max: usize, language: &'static Lang, depth: Depth) -> Vec<u8> {
        let mut show = Show {
            lang: Some(language),
            tty: false,
            headers: false,
            numbering: Numbering::Ready,
        };
        let mut out = Out::new(Vec::new(), depth);
        show.stream(None, &mut Limited { data, max }, &mut out)
            .expect("render");
        out.into_inner()
    }

    #[test]
    fn delivery_cuts_do_not_change_numbered_code_or_markdown() {
        let text = format!(
            "fn\nf() {{}}\r\n~~~rust\n{}/*{}*/\n~~~\n{}# Title\n# After\nlast\r",
            " ".repeat(CHUNK - 1),
            "λ".repeat(CHUNK * 2),
            "x".repeat(CHUNK),
        );
        for lang in [&lang::RUST, &lang::MARKDOWN] {
            let reference = render(text.as_bytes(), CHUNK, lang, Depth::TrueColor);
            for max in [1, 2, 3, 11, 1023, CHUNK - 1] {
                let output = render(text.as_bytes(), max, lang, Depth::TrueColor);
                assert!(
                    output == reference,
                    "language {} read size {max}",
                    lang.name
                );
            }
        }
    }

    proptest! {
        #[test]
        fn numbering_matches_physical_lines(
            text in prop::collection::vec(prop_oneof![Just(b'\n'), Just(b'\r'), any::<u8>()], 0..300),
            max in 1..300_usize,
        ) {
            let mut expected = Vec::new();
            for (i, line) in text.split_inclusive(|&b| b == b'\n').enumerate() {
                write!(expected, "{:6}\t", i + 1).expect("label");
                expected.extend_from_slice(line);
            }
            prop_assert_eq!(render(&text, max, &lang::PLAIN, Depth::None), expected);
        }
    }
}
