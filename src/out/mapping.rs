//! Resolve one query while painting. Only document bytes participate in
//! source coverage. Terminal controls still contribute to output offsets.

use std::ops::Range;

pub(super) enum Query {
    Forward {
        selection: Range<usize>,
        styled: Range<usize>,
    },
    Reverse {
        offset: usize,
        source: Option<usize>,
    },
}

pub(super) struct Mapping {
    addresses: Range<usize>,
    next: usize,
    query: Query,
}

impl Mapping {
    pub(super) fn new(source: &[u8], query: Query) -> Self {
        // Only compare addresses. Never form a pointer from these numbers.
        let pointers = source.as_ptr_range();
        Self {
            addresses: pointers.start.addr()..pointers.end.addr(),
            next: 0,
            query,
        }
    }

    pub(super) fn mapped(&self) -> Option<Range<usize>> {
        match &self.query {
            Query::Forward { selection, styled } if self.next >= selection.end => {
                Some(styled.clone())
            }
            _ => None,
        }
    }

    pub(super) const fn source_offset(&self) -> Option<usize> {
        match self.query {
            Query::Reverse { source, .. } => source,
            Query::Forward { .. } => None,
        }
    }

    /// The encoder supplies either a literal byte run or one expanded
    /// control byte or collapsed JSON whitespace. Clipped replays preserve source order across allocations.
    /// Return false as soon as the mapping becomes ambiguous.
    pub(super) fn observe(
        &mut self,
        bytes: &[u8],
        position: usize,
        length: usize,
        clipped: bool,
    ) -> bool {
        if bytes.is_empty() {
            return true;
        }
        let Some(end) = position.checked_add(length) else {
            return false;
        };
        let at = if clipped {
            self.next
        } else {
            let ptr = bytes.as_ptr().addr();
            if !self.addresses.contains(&ptr) {
                // A generated glyph inside a partial match breaks coverage.
                return !matches!(&self.query, Query::Forward { selection, .. }
                    if selection.start < self.next && self.next < selection.end);
            }
            ptr - self.addresses.start
        };
        if at < self.next || bytes.len() > self.addresses.len() - at {
            return false;
        }
        let through = at + bytes.len();
        match &mut self.query {
            Query::Forward { selection, styled } => {
                // Hidden punctuation outside the selection is harmless.
                if self.next < selection.end && at > self.next.max(selection.start) {
                    return false;
                }
                if (at..through).contains(&selection.start) {
                    styled.start = position + (selection.start - at).min(length);
                }
                if at < selection.end && selection.end <= through {
                    styled.end = end - (through - selection.end).min(length);
                }
            }
            Query::Reverse { offset, source } => {
                if source.is_none() && *offset < end {
                    let local = offset.saturating_sub(position).min(bytes.len() - 1);
                    *source = Some(at + local);
                }
            }
        }
        self.next = through;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::highlight::Highlighter;
    use crate::lang;
    use crate::markdown::Markdown;
    use crate::out::{CAP, Out};
    use crate::style::{BOLD, Depth, Style};
    use qat_source::lines::{End, Fragment};
    use std::io;

    fn render(
        source: &[u8],
        selection: Range<usize>,
        depth: Depth,
        f: impl FnOnce(&mut Out<Vec<u8>>) -> io::Result<()>,
    ) -> (Vec<u8>, Option<Range<usize>>) {
        let mut out = Box::new(Out::terminal(Vec::new(), depth));
        out.track(source, selection);
        f(&mut out).expect("paint");
        out.reset().expect("reset");
        out.flush().expect("flush");
        let mapping = out.mapped();
        (out.into_inner(), mapping)
    }

    #[test]
    fn code_spans_exclude_surrounding_sgr_but_keep_internal_changes() {
        let source = b"fn x()";
        for depth in [Depth::None, Depth::TrueColor] {
            let (bytes, mapping) = render(source, 0..4, depth, |out| {
                Highlighter::new(&lang::RUST).line(source, out)
            });
            let selected = &bytes[mapping.expect("keyword, space and identifier")];
            if depth == Depth::None {
                assert_eq!(selected, b"fn x");
            } else {
                assert!(selected.starts_with(b"fn\x1b["));
                assert!(selected.ends_with(b"mx"));
            }
        }
    }

    #[test]
    fn markdown_requires_every_selected_byte_to_be_visible() {
        let source = b"a **needle** b";
        let paint = |out: &mut Out<Vec<u8>>| {
            Markdown::new()
                .fragment(
                    &Fragment {
                        bytes: source,
                        starts_line: true,
                        end: End::Eof,
                    },
                    80,
                    out,
                )
                .map(drop)
        };
        for depth in [Depth::None, Depth::Ansi256] {
            let (bytes, mapping) = render(source, 4..10, depth, paint);
            assert_eq!(&bytes[mapping.expect("word")], b"needle");
            for hidden in [2..4, 3..10, 4..11, 0..14] {
                assert_eq!(render(source, hidden, depth, paint).1, None);
            }
        }
    }

    #[test]
    fn offsets_survive_direct_writes_flushes_and_control_expansion() {
        let mut source = vec![b'x'; CAP + 1];
        source.extend_from_slice(b"\x1b\xff\n\x7f!");
        let (bytes, mapping) = render(&source, CAP..CAP + 5, Depth::None, |out| {
            out.paint(Style::PLAIN, &source[..=CAP])?;
            out.paint(Style::PLAIN, &source[CAP + 1..CAP + 3])?;
            out.flush()?;
            out.paint(Style::PLAIN, &source[CAP + 3..])
        });
        assert_eq!(&bytes[mapping.expect("across writes")], b"x^[\xff\n^?");
    }

    #[test]
    fn reordered_missing_and_synthetic_spans_fail_closed() {
        let source = b"abc";
        for parts in [
            [&source[1..], &source[..1]],
            [&source[..1], &source[2..]],
            [&source[..1], &source[1..2]],
            [&source[..2], &source[1..]],
        ] {
            assert_eq!(
                render(source, 0..3, Depth::None, |out| {
                    out.paint(Style::PLAIN, parts[0])?;
                    out.paint(Style::PLAIN, parts[1])
                })
                .1,
                None
            );
        }
        assert_eq!(
            render(source, 0..3, Depth::None, |out| {
                out.paint(Style::PLAIN, &source[..1])?;
                out.paint(Style::PLAIN, b"+")?;
                out.paint(Style::PLAIN, &source[1..])
            })
            .1,
            None
        );
    }

    #[test]
    fn replay_clips_across_allocations_before_encoding() {
        let source = [b'x', 0, 127, 255];
        let (bytes, mapping) = render(&source, 1..4, Depth::TrueColor, |out| {
            out.clip(3, 4);
            out.paint(Style::PLAIN.with(BOLD), b"ab")?;
            out.paint(Style::PLAIN, b"cx\0")?;
            out.paint(Style::PLAIN, b"\x7f\xffdiscard")?;
            out.paint(Style::PLAIN.with(BOLD), b"tail")
        });
        assert_eq!(bytes, b"x^@^?\xff");
        assert_eq!(mapping, Some(1..6));
    }

    #[test]
    fn reverse_lookup_skips_sgr_and_resolves_both_halves_of_a_control() {
        let source = b"a\0z";
        let prefix = b"\x1b[0;1m".len();
        for (offset, expected) in [
            (0, Some(0)),
            (prefix, Some(0)),
            (prefix + 1, Some(1)),
            (prefix + 2, Some(1)),
            (prefix + 3, Some(2)),
            (prefix + 4, None),
        ] {
            let mut out = Box::new(Out::terminal(Vec::new(), Depth::TrueColor));
            out.locate(source, offset);
            out.paint(Style::PLAIN.with(BOLD), source).expect("paint");
            out.reset().expect("reset");
            assert_eq!(out.source_offset(), expected);
            assert_eq!(out.into_inner(), b"\x1b[0;1ma^@z\x1b[0m");
        }
    }

    #[test]
    fn reverse_lookup_skips_generated_markdown_glyphs() {
        let source = b"[a](url)";
        let mut out = Box::new(Out::terminal(Vec::new(), Depth::None));
        out.locate(source, 2);
        Markdown::new()
            .fragment(
                &Fragment {
                    bytes: source,
                    starts_line: true,
                    end: End::Eof,
                },
                80,
                &mut out,
            )
            .expect("paint");
        assert_eq!(out.source_offset(), Some(4));
        assert_eq!(out.into_inner(), b"a <url>");
    }
}
