//! Fine rules separate the fixed context from the moving rows. Row one
//! is still selectable and is never painted twice.
use std::io::{self, Write};

use qat_source::pages::Pages;
use qat_table::Dialect;
use qat_terminal::Size;

use super::super::detail::Value;
use super::{Grid, header::Preview};
use crate::style::{self, Depth, Style, theme};
use qat_session::Bindings;

struct Layout {
    depth: Depth,
    gutter: usize,
    width: usize,
    count: usize,
}

impl Layout {
    fn style(&self, out: &mut impl Write, style: Style) -> io::Result<()> {
        if self.depth != Depth::None {
            let mut buf = [0; style::SGR_MAX];
            let n = style::sgr(style, self.depth, &mut buf);
            out.write_all(&buf[..n])?;
        }
        Ok(())
    }

    fn rule(&self, out: &mut impl Write) -> io::Result<()> {
        out.write_all(b"\x1b[2;1H")?;
        self.style(out, theme::TABLE)?;
        for i in 0..self.count {
            if i != 0 {
                out.write_all("─┼─".as_bytes())?;
            }
            let margin = if i == 0 { self.gutter } else { 0 };
            write!(out, "{:─<n$}", "", n = self.width + margin)?;
        }
        self.style(out, Style::PLAIN)
    }

    fn row(&self, out: &mut impl Write, screen: usize, line: u64, heading: bool) -> io::Result<()> {
        write!(out, "\x1b[{screen};1H")?;
        if heading {
            self.style(out, theme::HEADING)?;
        }
        if self.gutter > 0 {
            write!(out, "{:>digits$} ", line, digits = self.gutter - 1)?;
        }
        Ok(())
    }
}

impl Grid {
    fn pinned(&self) -> bool {
        self.prefs.row
            && self.window.height > 1
            && self.at.row != 1
            && !self.window.rows.is_empty()
            && self.header.visible(self.window.columns).is_some()
    }

    fn rule(&self) -> bool {
        self.prefs.row
            && self.window.height >= 3
            && !self.window.rows.is_empty()
            && (self.at.row == 1 || self.pinned())
    }

    pub(super) fn body_rows(&self) -> usize {
        self.room() - self.prefs.detail.height(self.room())
    }

    fn room(&self) -> usize {
        self.window.height - usize::from(self.rule()) - usize::from(self.pinned())
    }

    fn layout(&self, size: Size, numbers: bool, depth: Depth) -> Layout {
        let last = self.window.rows.last().map_or(1, |r| r.at.line);
        let digits = usize::try_from(last.ilog10()).expect("decimal digits") + 1;
        let gutter = if numbers && size.cols > digits + 2 {
            digits + 1
        } else {
            0
        };
        let count = self
            .window
            .rows
            .iter()
            .take(self.body_rows())
            .map(|row| row.cells.len())
            .max()
            .unwrap_or(0)
            .max(if self.pinned() {
                self.header
                    .visible(self.window.columns)
                    .map_or(0, <[_]>::len)
            } else {
                0
            })
            .max(1);
        let width = ((size.cols - gutter + 3) / count)
            .saturating_sub(3)
            .clamp(1, 32);
        Layout {
            depth,
            gutter,
            width,
            count,
        }
    }

    pub(in crate::pager) fn paint(
        &self,
        pages: &mut Pages,
        size: Size,
        numbers: bool,
        keys: Bindings,
        depth: Depth,
        output: &mut impl Write,
    ) -> io::Result<()> {
        let layout = self.layout(size, numbers, depth);
        let mut screen = 1;
        if self.pinned() {
            layout.row(output, screen, 1, true)?;
            for (i, cell) in self
                .header
                .visible(self.window.columns)
                .expect("pinned")
                .iter()
                .enumerate()
            {
                if i != 0 {
                    output.write_all(" │ ".as_bytes())?;
                }
                cell.paint(output, layout.width)?;
            }
            layout.style(output, Style::PLAIN)?;
            screen += 1;
        }
        for (i, row) in self.window.rows.iter().take(self.body_rows()).enumerate() {
            if screen == 2 && self.rule() {
                layout.rule(output)?;
                screen += 1;
            }
            let heading = self.prefs.row && row.at.row == 1;
            layout.row(output, screen, row.at.line, heading)?;
            for (j, field) in self.window.fields[row.cells.clone()].iter().enumerate() {
                if j != 0 {
                    output.write_all(" │ ".as_bytes())?;
                }
                let stub = !heading
                    && self.prefs.column
                    && j == 0
                    && self.window.columns.slot(0) == Some(0);
                if stub {
                    layout.style(output, theme::KEY)?;
                }
                let selected = i == 0 && self.window.selected() == Some(j);
                if selected {
                    output.write_all(b"\x1b[7m")?;
                }
                Preview::read(pages, field)?.paint(output, layout.width)?;
                if selected {
                    output.write_all(b"\x1b[27m")?;
                }
                if stub {
                    layout.style(output, Style::PLAIN)?;
                }
            }
            if heading {
                layout.style(output, Style::PLAIN)?;
            }
            screen += 1;
        }
        let value = self
            .window
            .selection()
            .map_or(Value::Note("missing"), Value::Field);
        if !self.window.rows.is_empty() {
            self.prefs.detail.paint(
                output,
                pages,
                value,
                size,
                self.prefs.detail.height(self.room()),
                keys,
            )?;
        }
        self.status(pages, size, keys, output)
    }

    fn status(
        &self,
        pages: &Pages,
        size: Size,
        keys: Bindings,
        output: &mut impl Write,
    ) -> io::Result<()> {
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
        if self.prefs.row
            && self.at.row != 1
            && !self.window.rows.is_empty()
            && self.header.visible(self.window.columns).is_none()
        {
            if self.header.pending() {
                out.write_all(b"  loading header")?;
            } else {
                out.write_all(b"  header expired")?;
            }
        }
        write!(out, "  {} source", char::from(keys.table))?;
        self.prefs
            .detail
            .hint(keys, &mut out, self.prefs.detail.height(self.room()))?;
        let len = 256 - out.len();
        output.write_all(&buf[..len.min(size.cols)])
    }
}
