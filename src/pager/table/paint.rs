//! Request only a short decoded prefix from each visible field.

use std::io::{self, Write};

use qat_source::pages::Pages;
use qat_table::{Dialect, Field};
use qat_terminal::Size;
use qat_view::rows::cell;

use super::Grid;

fn preview(out: &mut impl Write, pages: &mut Pages, field: &Field, width: usize) -> io::Result<()> {
    let mut buf = [0; 128];
    let mut decoder = field.decoder();
    let mut len = 0;
    let mut more = false;
    while !decoder.done() && len < buf.len() {
        let bytes = pages.window(decoder.offset())?;
        if bytes.is_empty() {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let mut part = &bytes[..bytes.len().min(buf.len() - len)];
        while let Some(run) = decoder.next(&mut part).map_err(io::Error::other)? {
            let n = run.bytes.len();
            buf[len..len + n].copy_from_slice(run.bytes);
            len += n;
        }
        more = !decoder.done();
    }
    cell(out, &buf[..len], width, more)
}

impl Grid {
    pub(in crate::pager) fn paint(
        &self,
        pages: &mut Pages,
        size: Size,
        numbers: bool,
        toggle: u8,
        output: &mut impl Write,
    ) -> io::Result<()> {
        let columns = self.window.width;
        let last = self.window.rows.last().map_or(1, |r| r.at.line);
        let digits = usize::try_from(last.ilog10()).expect("decimal digits") + 1;
        let gutter = numbers && size.cols > digits + 2;
        let cols = size.cols - if gutter { digits + 1 } else { 0 };
        let width = ((cols + 1) / columns).saturating_sub(1).clamp(1, 32);
        for (i, row) in self.window.rows.iter().enumerate() {
            write!(output, "\x1b[{};1H", i + 1)?;
            if gutter {
                write!(output, "{:>digits$} ", row.at.line)?;
            }
            for (j, field) in self.window.fields[row.cells.clone()].iter().enumerate() {
                if (j + 1) * (width + 1) > cols + 1 {
                    break;
                }
                if j > 0 {
                    output.write_all(b"|")?;
                }
                let selected = i == 0 && self.window.selected() == Some(j);
                if selected {
                    output.write_all(b"\x1b[7m")?;
                }
                preview(output, pages, field, width)?;
                if selected {
                    output.write_all(b"\x1b[27m")?;
                }
            }
        }
        write!(output, "\x1b[{};1H", size.rows)?;
        let mut buf = [0; 256];
        let mut out = &mut buf[..];
        let kind = match self.dialect {
            Dialect::Csv => "CSV",
            Dialect::Tsv => "TSV",
        };
        write!(out, "q quit  {kind} ")?;
        if let Some(err) = self.window.error {
            write!(out, "error byte {}  ", err.offset)?;
        }
        if self.window.rows.is_empty() {
            if let Some(err) = self.window.error {
                write!(out, "{err}")?;
            } else if self.busy {
                out.write_all(b"scanning")?;
            } else if pages.is_live() {
                if self.job.as_ref().is_some_and(|j| j.protect() != j.at.byte) {
                    out.write_all(b"skipping row")?;
                } else {
                    out.write_all(b"waiting")?;
                }
            } else {
                out.write_all(b"empty")?;
            }
        } else {
            write!(out, "row {} col {}", self.at.row, self.window.column + 1)?;
            if let Some(field) = self.window.selection() {
                if field.payload().is_empty() {
                    out.write_all(b" empty")?;
                }
                write!(out, "  bytes {}..{}", field.span.start, field.span.end)?;
            } else {
                out.write_all(b" missing")?;
            }
        }
        if pages.paused(self.protect(self.at.byte)) {
            if self.window.rows.is_empty() && self.window.error.is_none() {
                out.write_all(b"  paused: Space skip row")?;
            } else {
                out.write_all(b"  paused: Space advance")?;
            }
        } else if pages.is_live() {
            write!(out, "  live {}..{}", pages.start(), pages.end())?;
        }
        write!(out, "  {} source", char::from(toggle))?;
        let len = 256 - out.len();
        output.write_all(&buf[..len.min(size.cols)])
    }
}
