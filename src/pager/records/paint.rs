use super::super::detail::Value;
use super::{Pager, Row, View};
use crate::style::{self, Depth, Style, theme};
use qat_source::pages::Pages;
use qat_view::rows::cell;
use std::io::{self, Write};

struct Layout {
    count: usize,
    width: usize,
    gutter: usize,
    skip: usize,
    fixed: bool,
    depth: Depth,
}

impl Layout {
    const fn column(&self, i: usize) -> usize {
        if self.fixed && i == 0 {
            0
        } else {
            i + self.skip
        }
    }

    fn style(&self, out: &mut impl Write, style: Style) -> io::Result<()> {
        if self.depth != Depth::None {
            let mut buf = [0; style::SGR_MAX];
            let n = style::sgr(style, self.depth, &mut buf);
            out.write_all(&buf[..n])?;
        }
        Ok(())
    }

    fn header(&self, view: &View, out: &mut impl Write, rule: bool) -> io::Result<()> {
        write!(out, "\x1b[1;1H{:g$}", "", g = self.gutter)?;
        self.style(out, theme::HEADING)?;
        for i in 0..self.count {
            if i > 0 {
                write!(out, " │ ")?;
            }
            let (name, n) = view.schema.label(self.column(i));
            let name = if name.is_empty() { &b"\"\""[..] } else { name };
            if n > 1 && self.width >= 5 {
                cell(out, name, self.width - 4, false)?;
                write!(out, "#{n:<3}")?;
            } else {
                cell(out, name, self.width, false)?;
            }
        }
        if rule {
            self.style(out, theme::TABLE)?;
            write!(out, "\x1b[2;1H{:─<g$}", "", g = self.gutter)?;
            for i in 0..self.count {
                if i > 0 {
                    write!(out, "─┼─")?;
                }
                write!(out, "{:─<w$}", "", w = self.width)?;
            }
        }
        self.style(out, Style::PLAIN)
    }

    fn row(
        &self,
        row: &Row,
        selected: Option<usize>,
        pages: &mut Pages,
        out: &mut impl Write,
    ) -> io::Result<bool> {
        if let Some(note) = row.notice {
            self.style(out, theme::KEYWORD)?;
            cell(
                out,
                note.as_bytes(),
                self.count * (self.width + 3) - 3,
                false,
            )?;
            self.style(out, Style::PLAIN)?;
            return Ok(false);
        }
        let mut container = false;
        for i in 0..self.count {
            if i > 0 {
                write!(out, " │ ")?;
            }
            let col = self.column(i);
            let (bytes, more, style) = if let Some(span) = row.selected(col) {
                let data = pages.window(span.start)?;
                let length = span.end - span.start;
                let n = usize::try_from(length.min(data.len() as u64)).expect("one window");
                let style = match data[0] {
                    b'"' => theme::STRING,
                    b'[' | b'{' => theme::KEY,
                    b'n' | b'f' | b't' => theme::KEYWORD,
                    _ => theme::NUMBER,
                };
                (&data[..n], length > n as u64, style)
            } else {
                (&b"missing"[..], false, theme::NOTICE)
            };
            self.style(out, style)?;
            if selected == Some(col) {
                container = matches!(bytes.first(), Some(b'{' | b'['));
                out.write_all(b"\x1b[7m")?;
            }
            cell(out, bytes, self.width, more)?;
            if selected == Some(col) {
                out.write_all(b"\x1b[27m")?;
            }
            self.style(out, Style::PLAIN)?;
        }
        Ok(container)
    }
}

impl Pager {
    pub(in crate::pager) fn paint_records(&mut self, out: &mut impl Write) -> io::Result<()> {
        let view = self.records.as_ref().expect("active projection");
        let pages = &mut self.inputs.docs[self.top.file].pages;
        let size = self.size;
        let height = view.height(size);
        let distance = |i: usize| {
            if view.filtered() && !view.rows.is_empty() {
                view.rows[i].rank - view.rows[0].rank
            } else {
                i as u64
            }
        };
        let gutter = if self.numbers && size.cols >= 6 {
            let last = self
                .top
                .number
                .unwrap_or(1)
                .saturating_add(distance(view.rows.len().saturating_sub(1)));
            (usize::try_from(last.ilog10()).expect("decimal digits") + 2).min(size.cols - 3)
        } else {
            0
        };
        let room = size.cols - gutter;
        let count = (room / 18).max(1).min(view.schema.len().max(1));
        let layout = Layout {
            count,
            width: ((room + 3) / count - 3).min(40),
            gutter,
            skip: (view.column + 1).saturating_sub(count),
            fixed: view.prefs.column && count > 1,
            depth: self.depth,
        };
        let mut y = 1;
        if view.prefs.row && size.rows >= 3 {
            let rule = size.rows >= 4;
            layout.header(view, out, rule)?;
            y += 1 + usize::from(rule);
        }
        let mut container = false;
        for (i, row) in view.rows.iter().take(height).enumerate() {
            write!(out, "\x1b[{};1H", y + i)?;
            if gutter > 0 {
                let w = gutter - 1;
                if let Some(n) = self
                    .top
                    .number
                    .map(|n| n + distance(i))
                    .filter(|n| (*n).ilog10() < u32::try_from(w).expect("digits"))
                {
                    write!(out, "{n:>w$} ")?;
                } else {
                    write!(out, "{:>w$} ", "?")?;
                }
            }
            container |= layout.row(row, (i == 0).then_some(view.column), pages, out)?;
        }
        let detail = view.prefs.detail;
        let reserved = detail.height(view.room(size));
        if let Some(row) = view.rows.first() {
            let value = row.selected(view.column).map_or_else(
                || Value::Note(row.notice.unwrap_or("missing")),
                |span| Value::Json(span.start..span.end),
            );
            detail.paint(out, pages, value, size, reserved, self.search.keys)?;
        }
        write!(out, "\x1b[{};1H", size.rows)?;
        if let Some(prompt) = &self.filter_prompt {
            return prompt.draw(size.cols, out);
        }
        if let Some(direction) = self.search.editing() {
            let mut buf = [0; 48];
            let mut prefix = &mut buf[..];
            write!(prefix, "filtered ")?;
            if let Some(hit) = self.scratch.hit {
                write!(prefix, "byte {}  ", hit.start)?;
            }
            let n = size.cols.saturating_sub(16).min(48 - prefix.len());
            if n == 48 - prefix.len() {
                out.write_all(&buf[..n])?;
                return self.search.draw_prompt(direction, size.cols - n, out);
            }
            return self.search.draw_prompt(direction, size.cols, out);
        }
        self.record_status(out, reserved, container && self.can_inspect())
    }

    fn record_status(
        &self,
        out: &mut impl Write,
        reserved: usize,
        container: bool,
    ) -> io::Result<()> {
        let view = self.records.as_ref().expect("active projection");
        let pages = &self.inputs.docs[self.top.file].pages;
        let mut buf = [0; 384];
        let mut label = &mut buf[..];
        if view.turns.overflowed() {
            write!(label, "scroll input skipped  ")?;
        }
        write!(label, "q quit  JSONL ")?;
        if view.changed {
            write!(label, "selection changed  ")?;
        }
        if view.filtered() {
            write!(label, "filtered ")?;
            if !self.search.message.is_empty() {
                write!(label, "{} ", self.search.message)?;
                if let Some(key) = self.search.wrap_key() {
                    write!(label, "{} wrap  ", char::from(key))?;
                } else if let Some(hit) = self.scratch.hit {
                    write!(label, "byte {}  ", hit.start)?;
                }
            }
        }
        if let Some(row) = view.rows.first() {
            let unit = if self.scratch.hit.is_some() {
                "row"
            } else {
                "byte"
            };
            write!(label, "{unit} {} col {} ", row.at, view.column + 1)?;
            if let Some(note) = row.notice {
                write!(label, "{note}")?;
            } else if let Some(span) = row.selected(view.column) {
                write!(label, "bytes {}..{}", span.start, span.end)?;
            } else {
                write!(label, "missing")?;
            }
        } else if !view.busy && self.search.message != "waiting for input" {
            write!(
                label,
                "{}",
                if pages.is_live() { "waiting" } else { "empty" }
            )?;
        }
        if view.busy {
            write!(label, " scanning")?;
        }
        if pages.paused(self.top.byte) {
            write!(label, " paused: Space")?;
        } else if pages.is_live() {
            write!(label, " live {}..{}", pages.start(), pages.end())?;
        }
        if container {
            write!(label, "  ^K expand")?;
        }
        write!(label, "  {} source", char::from(self.search.keys.table))?;
        view.prefs
            .detail
            .hint(self.search.keys, &mut label, reserved)?;
        write!(
            label,
            "  {} pretty  {} filter",
            char::from(self.search.keys.pretty),
            char::from(self.search.keys.filter)
        )?;
        let len = 384 - label.len();
        out.write_all(&buf[..len.min(self.size.cols)])
    }
}
