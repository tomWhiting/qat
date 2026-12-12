//! Hold a bounded preview of the first complete record. The row cursor
//! remains independent, so a pinned header never holds a live pipe open.
use super::scan::{Columns, Window};
use qat_source::pages::Pages;
use qat_table::{Dialect, Field, Scanner};
use std::io;

pub(super) struct Preview {
    bytes: [u8; 128],
    len: usize,
    more: bool,
}

impl Preview {
    pub fn read(pages: &mut Pages, field: &Field) -> io::Result<Self> {
        let mut bytes = [0; 128];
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
        Ok(Self {
            bytes,
            len,
            more: !decoder.done(),
        })
    }

    pub fn paint(&self, out: &mut impl io::Write, width: usize) -> io::Result<()> {
        qat_view::rows::cell(out, &self.bytes[..self.len], width, self.more)
    }
}

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "at most one 128-byte preview per displayed header column"
)]
pub(super) struct Header {
    columns: Option<Columns>,
    cells: Vec<Preview>,
    scan: Option<Scanner>,
    next: u64,
}

impl Header {
    pub const fn pending(&self) -> bool {
        self.scan.is_some()
    }

    pub fn visible(&self, columns: Columns) -> Option<&[Preview]> {
        (self.columns == Some(columns) && !self.pending()).then_some(&self.cells)
    }

    // The main scanner has already verified the entire first record by
    // the time any data row is published. A new horizontal range needs
    // only the requested prefix, even on an extremely wide first record.
    pub fn update(
        &mut self,
        window: &Window,
        dialect: Dialect,
        pages: &mut Pages,
    ) -> io::Result<bool> {
        let columns = window.columns;
        if self.visible(columns).is_some() {
            return Ok(false);
        }
        if pages.start() != 0 {
            if self.pending() {
                self.columns = None;
                self.scan = None;
            }
            return Ok(false);
        }
        if self.columns != Some(columns) {
            self.cells.clear();
            self.cells
                .try_reserve_exact(columns.width)
                .map_err(io::Error::other)?;
            self.columns = Some(columns);
            self.next = 0;
            self.scan = Some(Scanner::new(dialect));
        }
        let first = &window.rows[0];
        if first.at.row == 1 {
            self.cells.clear();
            for field in &window.fields[first.cells.clone()] {
                self.cells.push(Preview::read(pages, field)?);
            }
            self.scan = None;
            return Ok(true);
        }
        let scanner = self.scan.as_mut().expect("incomplete header");
        let mut fields = 4096;
        let mut budget = 16_384;
        while fields > 0 && budget > 0 {
            let input = pages.window(scanner.offset())?;
            if input.is_empty() {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            let mut part = &input[..input.len().min(budget)];
            let before = part.len();
            let field = scanner.next(&mut part).map_err(io::Error::other)?;
            budget -= before - part.len();
            if let Some(field) = field {
                if columns.slot(self.next).is_some() {
                    self.cells.push(Preview::read(pages, &field)?);
                }
                if field.last() || self.cells.len() == columns.width {
                    self.scan = None;
                    return Ok(true);
                }
                self.next += 1;
                fields -= 1;
            }
        }
        Ok(false)
    }
}
