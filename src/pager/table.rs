//! A projection of one operand. Navigation uses logical records. Source
//! positions and the number gutter always refer to the original file.

mod header;
mod paint;
mod scan;

use qat_session::Action;
use qat_table::Dialect;
use qat_terminal::Size;
use std::io;

use super::{Pager, Place, document::Document, search::Hit};
pub(super) use scan::Floor;
use scan::{History, Job, Position, Step, Target, Window};

#[derive(Clone, Copy)]
pub(super) struct Pins {
    pub row: bool,
    pub column: bool,
}

pub(super) struct Grid {
    pins: Pins,
    header: header::Header,
    file: usize,
    dialect: Dialect,
    pub active: bool,
    pub busy: bool,
    at: Position,
    history: History,
    window: Window,
    job: Option<Job>,
}

impl Grid {
    fn new(file: usize, dialect: Dialect, pins: Pins) -> Self {
        Self {
            pins,
            header: header::Header::default(),
            file,
            dialect,
            active: false,
            busy: false,
            at: Position::FIRST,
            history: History::new(),
            window: Window::default(),
            job: None,
        }
    }

    fn seek(&mut self, target: Target, doc: &Document, size: Size) -> io::Result<()> {
        self.window
            .size(size.rows - 1, size.cols, self.pins.column)?;
        self.active = true;
        self.job = if let Some(at) = self.history.restart(target, doc.pages.start(), self.at) {
            Some(Job::new(self.dialect, target, at))
        } else if let Some(floor) = &doc.floor {
            match floor.resume(target, &doc.pages) {
                Ok(job) => Some(job),
                Err(err) => {
                    self.window.error = Some(err);
                    None
                }
            }
        } else {
            return Err(io::ErrorKind::InvalidData.into());
        };
        self.wake();
        Ok(())
    }

    pub fn resize(&mut self, size: Size, doc: &Document) -> io::Result<()> {
        self.seek(Target::Row(self.at.row), doc, size)
    }

    pub const fn wake(&mut self) {
        self.busy = self.job.is_some() || self.pins.row && self.header.pending();
    }

    pub fn protect(&self, byte: u64) -> u64 {
        self.job.as_ref().map_or(byte, |job| {
            if self.window.rows.is_empty() && job.protect() != job.at.byte {
                job.protect()
            } else {
                job.protect().min(byte)
            }
        })
    }

    /// Finish at most one batch before polling for another key. Incomplete
    /// live records sleep until the source produces more data or closes.
    pub fn advance(&mut self, doc: &mut Document, top: &mut Place) -> io::Result<bool> {
        if !self.busy {
            return Ok(false);
        }
        let changed = self.advance_rows(doc, top)?;
        if self.pins.row && !self.window.rows.is_empty() {
            let ready = self
                .header
                .update(&self.window, self.dialect, &mut doc.pages)?;
            self.busy |= self.header.pending();
            return Ok(changed || ready);
        }
        Ok(changed)
    }

    fn advance_rows(&mut self, doc: &mut Document, top: &mut Place) -> io::Result<bool> {
        let Some(job) = &mut self.job else {
            self.busy = false;
            return Ok(false);
        };
        let old = self.window.rows.len();
        let step = job.step(&mut doc.pages, &mut self.window, &mut self.history)?;
        if let Some(first) = self.window.rows.first() {
            self.at = first.at;
        } else if matches!(step, Step::Wait | Step::Done) {
            self.at = job.at;
        }
        top.header = false;
        top.byte = self.at.byte.max(doc.pages.start());
        top.number = Some(self.at.line);
        top.anchor = 0;
        match step {
            Step::More => return Ok(old != self.window.rows.len()),
            Step::Wait => self.busy = false,
            Step::Done => {
                self.job = None;
                self.busy = false;
            }
            Step::Retry(pos) => {
                self.job = Some(Job::new(self.dialect, Target::Row(pos.row), pos));
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn navigate(&mut self, key: Action, doc: &Document, size: Size) -> io::Result<()> {
        let row = self.at.row;
        let page = self.body_rows() as u64;
        if key == Action::PageDown
            && doc.pages.paused(self.at.byte)
            && let Some(job) = self.job.as_mut()
            && self.window.rows.len() <= 1
            && !self.busy
        {
            // Authorise expiry of precisely the displayed portion. If a
            // single row fills history, keep its quote state until it ends.
            if self.window.rows.is_empty() {
                job.skip_open(&mut self.window);
            } else {
                return self.seek(Target::Row(row + 1), doc, size);
            }
            return Ok(());
        }
        let n = match key {
            Action::ToggleHeaderRow => {
                self.pins.row = !self.pins.row;
                self.busy = self.pins.row || self.job.is_some();
                return Ok(());
            }
            Action::ToggleHeaderColumn => {
                self.pins.column = !self.pins.column;
                row
            }
            Action::Up => row.saturating_sub(1),
            Action::Down => row.saturating_add(1),
            Action::PageUp => row.saturating_sub(page),
            Action::PageDown => row.saturating_add(page),
            Action::Line(n) => n,
            Action::End => u64::MAX,
            Action::Start => 1,
            Action::Left => {
                self.window.column = self.window.column.saturating_sub(1);
                row
            }
            Action::Right => {
                if self
                    .window
                    .rows
                    .iter()
                    .any(|r| r.columns > self.window.column + 1)
                {
                    self.window.column += 1;
                }
                row
            }
            _ => return Ok(()),
        };
        // A horizontal move within the visible spans needs no new framing.
        if matches!(key, Action::Left | Action::Right) && self.window.selected().is_some() {
            return Ok(());
        }
        self.seek(Target::Row(n.max(1)), doc, size)
    }
}

impl Pager {
    pub(super) fn table(&self) -> bool {
        self.records() || self.grid.as_ref().is_some_and(|g| g.active)
    }

    pub(super) fn open_table(&mut self) -> io::Result<()> {
        let file = self.top.file;
        let doc = &self.inputs.docs[file];
        if self.json_table || self.dialect.is_none() && doc.records() {
            return self.open_records();
        }
        let Some(dialect) = self.dialect.or_else(|| doc.dialect()) else {
            return Ok(());
        };
        let source = self.scratch.hit.or(self.scratch.cell);
        let byte = if let Some(hit) = source.filter(|h| h.file == file) {
            hit.start
        } else {
            self.origin()?
        };
        if self.grid.as_ref().is_none_or(|g| g.file != file) {
            self.grid = Some(Grid::new(file, dialect, self.pins));
        }
        let grid = self.grid.as_mut().expect("current source");
        let same_cell = grid
            .window
            .selection()
            .is_some_and(|field| field.span.start == byte)
            || source.is_none() && grid.at.byte == byte && grid.window.selection().is_none();
        let doc = &self.inputs.docs[file];
        if same_cell && !grid.window.rows.is_empty() && grid.at.byte >= doc.pages.start() {
            if doc.pipe.is_none()
                && grid.job.is_none()
                && grid.window.fits(self.size.rows - 1, self.size.cols)
            {
                grid.active = true;
            } else {
                grid.seek(Target::Row(grid.at.row), doc, self.size)?;
            }
        } else {
            grid.seek(Target::Byte(byte), doc, self.size)?;
        }
        self.search.cancel();
        self.end_origin = None;
        self.scratch.hit = None;
        self.scratch.cell = None;
        Ok(())
    }

    fn reveal(&mut self) -> io::Result<()> {
        let grid = self.grid.as_mut().expect("table active");
        grid.active = false;
        let pages = &mut self.inputs.docs[grid.file].pages;
        let field = grid.window.selection();
        self.scratch.cell = field.map(|field| Hit {
            file: grid.file,
            start: field.span.start,
            end: field.span.end,
        });
        let at = self.scratch.cell.map_or_else(
            || {
                if grid.window.rows.is_empty() {
                    grid.window.error.map_or(grid.at.byte, |err| err.offset)
                } else {
                    grid.at.byte
                }
            },
            |hit| hit.start,
        );
        let byte = pages.containing(at.min(pages.end().saturating_sub(1)).max(pages.start()))?;
        self.top = Place {
            file: grid.file,
            header: false,
            anchor: 0,
            byte,
            number: (byte == grid.at.byte).then_some(grid.at.line),
        };
        Ok(())
    }

    /// Return false for commands shared with source mode.
    pub(super) fn table_key(&mut self, action: Action) -> io::Result<bool> {
        if self.records() {
            return self.record_key(action);
        }
        match action {
            Action::ToggleTable => {
                if self.table() {
                    self.reveal()?;
                } else {
                    self.open_table()?;
                }
            }
            _ if !self.table() => return Ok(matches!(action, Action::Left | Action::Right)),
            Action::Quit => return Ok(false),
            Action::Cancel if self.grid.as_ref().is_some_and(|g| g.busy) => {
                self.grid.as_mut().expect("active table").active = false;
            }
            Action::ToggleNumbers => self.numbers = !self.numbers,
            Action::SearchBackward
            | Action::SearchForward
            | Action::NextMatch
            | Action::PreviousMatch => {
                self.reveal()?;
                return Ok(false);
            }
            _ => {
                let doc = &self.inputs.docs[self.top.file];
                let grid = self.grid.as_mut().expect("active table");
                grid.navigate(action, doc, self.size)?;
                self.pins = grid.pins;
            }
        }
        Ok(true)
    }
}
