//! One bounded, full-width preview. Reserve the same space as the selection
//! moves so page steps and pinned headings do not depend on field length.
use qat_session::Bindings;
use qat_source::pages::{LIMIT, Pages};
use qat_table::Field;
use qat_terminal::Size;
use qat_view::rows::{Label, Line};
use std::io::{self, Write};
use std::ops::Range;

pub(super) use crate::config::Detail;

pub(super) enum Value<'a> {
    Field(&'a Field),
    Json(Range<u64>),
    Note(&'a str),
}

pub(super) fn read_field(
    pages: &mut Pages,
    field: &Field,
    bytes: &mut [u8],
) -> io::Result<(usize, bool)> {
    let mut decoder = field.decoder();
    let mut len = 0;
    while !decoder.done() && len < bytes.len() {
        let input = pages.window(decoder.offset())?;
        if input.is_empty() {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let mut part = &input[..input.len().min(bytes.len() - len)];
        while let Some(run) = decoder.next(&mut part).map_err(io::Error::other)? {
            let n = run.bytes.len();
            bytes[len..len + n].copy_from_slice(run.bytes);
            len += n;
        }
    }
    Ok((len, !decoder.done()))
}

impl Detail {
    /// Leave room for the selected row and keep at least half the grid
    /// (rounded down). A one-line preview omits the separator.
    pub(super) fn height(self, room: usize) -> usize {
        if self.open && room > 1 {
            room.div_ceil(2).min(self.limit.saturating_add(1))
        } else {
            0
        }
    }

    pub(super) fn hint(
        self,
        keys: Bindings,
        out: &mut impl Write,
        height: usize,
    ) -> io::Result<()> {
        let action = if !self.open {
            "wrap"
        } else if height == 0 {
            "close (no room)"
        } else {
            "close"
        };
        write!(out, "  {} {action}", char::from(keys.wrap))
    }

    pub(super) fn paint(
        self,
        out: &mut impl Write,
        pages: &mut Pages,
        value: Value<'_>,
        size: Size,
        height: usize,
        keys: Bindings,
    ) -> io::Result<()> {
        if height == 0 {
            return Ok(());
        }
        let mut first = size.rows - height;
        if height > 1 {
            let (mode, next) = if self.decode {
                ("decoded", "raw")
            } else {
                ("raw", "decode")
            };
            let mut buf = [0; 48];
            let mut header = &mut buf[..];
            write!(header, " {mode}  {} {next} ", char::from(keys.decode))?;
            let n = (48 - header.len()).min(size.cols);
            write!(out, "\x1b[{first};1H")?;
            out.write_all(&buf[..n])?;
            write!(out, "{:─<w$}", "", w = size.cols - n)?;
            first += 1;
        }
        let rows = size.rows - first;
        // A surrogate pair can cost twelve source bytes for two columns.
        // Bound the prefix independently of terminal dimensions and field size.
        let cap = rows
            .saturating_mul(size.cols)
            .saturating_add(1)
            .saturating_mul(12)
            .min(LIMIT);
        let mut storage = [0; LIMIT];
        let output = &mut storage[..cap];
        let (text, more) = match value {
            Value::Note(note) => (note.as_bytes(), false),
            Value::Field(field) if self.decode => {
                let (len, more) = read_field(pages, field, output)?;
                (normalise(&mut output[..len]), more)
            }
            Value::Field(field) => prefix(pages, field.span.clone(), cap)?,
            Value::Json(span) => {
                let (raw, more) = prefix(pages, span, cap)?;
                if self.decode && raw.first() == Some(&b'"') {
                    let end = raw.len() - usize::from(!more);
                    let (n, rest) = lodestone_json::decode_prefix(&raw[1..end], more, output);
                    (normalise(&mut output[..n]), rest)
                } else {
                    (raw, more)
                }
            }
        };
        let text = if text.is_empty() && !more {
            b"empty"
        } else {
            text
        };
        Line::plain(text, size.cols, Label::Off)
            .with_breaks()
            .paint_preview(out, first, rows, more)?;
        Ok(())
    }
}

// Newlines in a decoded string are layout. Bare CR remains visible as
// document data. Raw mode keeps the spelling of both bytes.
fn normalise(text: &mut [u8]) -> &[u8] {
    let Some(start) = text.iter().position(|&byte| byte == b'\r') else {
        return text;
    };
    let mut to = start;
    for i in start..text.len() {
        if text[i] != b'\r' || text.get(i + 1) != Some(&b'\n') {
            text[to] = text[i];
            to += 1;
        }
    }
    &text[..to]
}

fn prefix(pages: &mut Pages, span: Range<u64>, cap: usize) -> io::Result<(&[u8], bool)> {
    if span.is_empty() {
        return Ok((&[], false));
    }
    let bytes = pages.window(span.start)?;
    let len = usize::try_from(span.end - span.start).unwrap_or(usize::MAX);
    let n = bytes.len().min(len).min(cap);
    Ok((&bytes[..n], n < len))
}
