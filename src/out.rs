//! Buffered, style-aware output.

use std::io::{self, Write};
use std::ops::Range;

mod mapping;
mod pretty;
use mapping::{Mapping, Query};
pub use pretty::Layout;

use crate::style::{Depth, SGR_MAX, Style, sgr};

/// Bytes gathered before each write to the underlying stream.
const CAP: usize = 1 << 14;

struct Clip {
    skip: usize,
    take: usize,
}

impl Clip {
    fn part(&mut self, n: usize) -> Range<usize> {
        let skip = self.skip.min(n);
        let take = self.take.min(n - skip);
        self.skip -= skip;
        self.take -= take;
        skip..skip + take
    }
}

/// A buffered writer that tracks the terminal's current style, so an escape
/// sequence is written only when the style actually changes. Every line ends
/// in the plain style, so no colour bleeds into the next one, into a pager,
/// or into the prompt.
pub struct Out<W: Write> {
    inner: W,
    buf: [u8; CAP],
    len: usize,
    current: Style,
    depth: Depth,
    safe: bool,
    sent: usize,
    clip: Option<Clip>,
    mapping: Option<Mapping>,
    pub(crate) layout: Option<Layout>,
    layout_range: Option<Clip>,
}

impl<W: Write> Out<W> {
    pub const fn new(inner: W, depth: Depth) -> Self {
        Self {
            inner,
            buf: [0; CAP],
            len: 0,
            current: Style::PLAIN,
            depth,
            safe: false,
            sent: 0,
            clip: None,
            mapping: None,
            layout: None,
            layout_range: None,
        }
    }

    pub const fn terminal(inner: W, depth: Depth) -> Self {
        let mut out = Self::new(inner, depth);
        out.safe = true;
        out
    }

    pub const fn depth(&self) -> Depth {
        self.depth
    }

    /// Retain only these unencoded bytes across subsequent paint calls.
    /// Clipped renderers must deliver source bytes verbatim in source order.
    pub const fn clip(&mut self, skip: usize, take: usize) {
        self.clip = Some(Clip { skip, take });
    }

    /// Apply JSON layout only within this range of the retained source
    /// piece. Lexer lookbehind is clipped before any layout is applied.
    pub(crate) fn expand(&mut self, range: Range<usize>, layout: Layout) {
        self.layout = Some(layout);
        self.layout_range = Some(Clip {
            skip: range.start,
            take: range.len(),
        });
    }

    pub(crate) const fn expanding(&self) -> bool {
        self.layout_range.is_some()
    }

    /// Track a nonempty range in a live, stationary source slice.
    /// In a clipped replay, offsets refer to the retained piece and its
    /// bytes may come from a different input window.
    pub fn track(&mut self, source: &[u8], selection: Range<usize>) {
        self.mapping = (!selection.is_empty() && selection.end <= source.len()).then(|| {
            Mapping::new(
                source,
                Query::Forward {
                    selection,
                    styled: 0..0,
                },
            )
        });
    }

    /// A contiguous styled range, including only interior style changes.
    pub fn mapped(&self) -> Option<Range<usize>> {
        self.mapping.as_ref()?.mapped()
    }

    /// Locate a styled offset instead of tracking a source selection.
    /// The same source lifetime and clipping rules apply as for `track`.
    pub fn locate(&mut self, source: &[u8], styled_offset: usize) {
        self.mapping = Some(Mapping::new(
            source,
            Query::Reverse {
                offset: styled_offset,
                source: None,
            },
        ));
    }

    /// The source byte at the requested offset, or the first following one.
    pub const fn source_offset(&self) -> Option<usize> {
        match &self.mapping {
            Some(mapping) => mapping.source_offset(),
            None => None,
        }
    }

    fn emit(&mut self, input: &[u8], encoded: &[u8]) -> io::Result<()> {
        if let Some(mapping) = &mut self.mapping
            && !mapping.observe(
                input,
                self.sent.saturating_add(self.len),
                encoded.len(),
                self.clip.is_some(),
            )
        {
            self.mapping = None;
        }
        self.raw(encoded)
    }

    /// Document text and generated terminal controls never share an encoder.
    fn text(&mut self, mut bytes: &[u8]) -> io::Result<()> {
        if self.safe {
            while let Some(i) = bytes
                .iter()
                .position(|&b| (b < 32 && !matches!(b, b'\t' | b'\n')) || b == 127)
            {
                self.emit(&bytes[..i], &bytes[..i])?;
                self.emit(&bytes[i..=i], &[b'^', bytes[i] ^ 64])?;
                bytes = &bytes[i + 1..];
            }
        }
        self.emit(bytes, bytes)
    }

    /// Writes `bytes` exactly as given.
    ///
    /// # Errors
    /// Fails if the underlying stream does.
    pub fn raw(&mut self, bytes: &[u8]) -> io::Result<()> {
        if self.len + bytes.len() > CAP {
            self.flush()?;
            if bytes.len() > CAP {
                self.inner.write_all(bytes)?;
                self.sent = self.sent.saturating_add(bytes.len());
                return Ok(());
            }
        }
        self.buf[self.len..self.len + bytes.len()].copy_from_slice(bytes);
        self.len += bytes.len();
        Ok(())
    }

    /// Writes `bytes` in `style`.
    ///
    /// # Errors
    /// Fails if the underlying stream does.
    pub fn paint(&mut self, style: Style, mut bytes: &[u8]) -> io::Result<()> {
        if let Some(clip) = &mut self.clip {
            bytes = &bytes[clip.part(bytes.len())];
            if bytes.is_empty() {
                return Ok(());
            }
        }
        if let Some(mut layout) = self.layout {
            if let Some(range) = &mut self.layout_range {
                let part = range.part(bytes.len());
                self.styled(style, &bytes[..part.start])?;
                layout.paint(self, style, &bytes[part.clone()])?;
                self.styled(style, &bytes[part.end..])?;
            } else {
                layout.paint(self, style, bytes)?;
            }
            self.layout = Some(layout);
            return Ok(());
        }
        self.styled(style, bytes)
    }

    fn styled(&mut self, style: Style, bytes: &[u8]) -> io::Result<()> {
        if self.depth == Depth::None {
            return self.text(bytes);
        }
        let mut rest = bytes;
        while !rest.is_empty() {
            let run = rest.iter().position(|&b| b == b'\n').unwrap_or(rest.len());
            if run > 0 {
                self.set(style)?;
                self.text(&rest[..run])?;
            }
            if run < rest.len() {
                self.set(Style::PLAIN)?;
                self.emit(&rest[run..=run], b"\n")?;
                rest = &rest[run + 1..];
            } else {
                rest = &[];
            }
        }
        Ok(())
    }

    /// Writes the same byte sequence `count` times in `style`.
    ///
    /// # Errors
    /// Fails if the underlying stream does.
    pub fn repeat(&mut self, style: Style, bytes: &[u8], count: usize) -> io::Result<()> {
        for _ in 0..count {
            self.paint(style, bytes)?;
        }
        Ok(())
    }

    /// Returns the terminal to its own default look.
    ///
    /// # Errors
    /// Fails if the underlying stream does.
    pub fn reset(&mut self) -> io::Result<()> {
        if self.depth == Depth::None {
            Ok(())
        } else {
            self.set(Style::PLAIN)
        }
    }

    fn set(&mut self, style: Style) -> io::Result<()> {
        if style == self.current {
            return Ok(());
        }
        self.current = style;
        let mut seq = [0; SGR_MAX];
        let len = sgr(style, self.depth, &mut seq);
        self.raw(&seq[..len])
    }

    /// Writes everything buffered.
    ///
    /// # Errors
    /// Fails if the underlying stream does.
    pub fn flush(&mut self) -> io::Result<()> {
        let len = self.len;
        self.len = 0;
        self.inner.write_all(&self.buf[..len])?;
        self.sent = self.sent.saturating_add(len);
        self.inner.flush()
    }

    /// Copies `reader` to the output untouched, after anything already buffered.
    ///
    /// # Errors
    /// Fails if reading or writing does.
    pub fn copy(&mut self, reader: &mut impl io::Read) -> io::Result<()> {
        self.reset()?;
        self.flush()?;
        if !self.safe {
            return io::copy(reader, &mut self.inner).map(drop);
        }
        let mut buffer = [0; CAP];
        loop {
            let n = qat_source::stream::read(reader, &mut buffer)?;
            if n == 0 {
                return Ok(());
            }
            self.text(&buffer[..n])?;
            self.flush()?;
        }
    }

    #[cfg(test)]
    pub fn into_inner(mut self) -> W {
        self.flush().expect("flush to memory");
        self.inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::{BOLD, Rgb};

    fn render(depth: Depth, f: impl FnOnce(&mut Out<Vec<u8>>) -> io::Result<()>) -> String {
        let mut out = Box::new(Out::new(Vec::new(), depth));
        f(&mut out).expect("write to memory");
        String::from_utf8(out.into_inner()).expect("UTF-8")
    }

    const RED: Style = Style {
        fg: Some(Rgb(255, 0, 0)),
        bg: None,
        attrs: 0,
    };

    #[test]
    fn no_colour_writes_bytes_only() {
        let s = render(Depth::None, |o| {
            o.paint(RED, b"a\nb")?;
            o.reset()
        });
        assert_eq!(s, "a\nb");
    }

    #[test]
    fn style_written_once_and_reset_before_newline() {
        let s = render(Depth::TrueColor, |o| {
            o.paint(RED, b"ab")?;
            o.paint(RED, b"c\n\nd")?;
            o.reset()
        });
        assert_eq!(
            s,
            "\x1b[0;38;2;255;0;0mabc\x1b[0m\n\n\x1b[0;38;2;255;0;0md\x1b[0m"
        );
    }

    #[test]
    fn plain_text_needs_no_escapes() {
        let s = render(Depth::Ansi256, |o| o.paint(Style::PLAIN, b"x\ny"));
        assert_eq!(s, "x\ny");
    }

    #[test]
    fn style_change_mid_line() {
        let s = render(Depth::Ansi256, |o| {
            o.paint(RED, b"a")?;
            o.paint(Style::PLAIN.with(BOLD), b"b")?;
            o.reset()
        });
        assert_eq!(s, "\x1b[0;38;5;196ma\x1b[0;1mb\x1b[0m");
    }

    #[test]
    fn large_writes_survive_buffering() {
        let big = vec![b'x'; CAP * 2 + 7];
        let s = render(Depth::None, |o| {
            o.raw(b"head")?;
            o.raw(&big)?;
            o.raw(b"tail")
        });
        assert_eq!(s.len(), CAP * 2 + 15);
        assert!(s.starts_with("headxxx") && s.ends_with("xxxtail"));
    }

    #[test]
    fn buffer_boundary_is_exact() {
        let fill = vec![b'y'; CAP];
        let s = render(Depth::None, |o| {
            o.raw(&fill[..CAP - 1])?;
            o.raw(b"z")?;
            o.raw(b"w")
        });
        assert_eq!(s.len(), CAP + 1);
        assert!(s.ends_with("yzw"));
    }

    #[test]
    fn repeat_repeats() {
        let s = render(Depth::None, |o| o.repeat(Style::PLAIN, b"ab", 3));
        assert_eq!(s, "ababab");
    }

    #[test]
    fn copy_passes_bytes_through() {
        let s = render(Depth::TrueColor, |o| {
            o.paint(RED, b"a")?;
            o.copy(&mut &b"\x1b raw"[..])
        });
        assert_eq!(s, "\x1b[0;38;2;255;0;0ma\x1b[0m\x1b raw");
    }
}
