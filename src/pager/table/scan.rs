//! Retain only visible spans. A row is committed atomically at its final
//! separator. No amount of malformed or unfinished input grows a row buffer.

use std::io;

use qat_source::pages::Pages;
use qat_table::{Dialect, Error, Field, Scanner};

#[derive(Clone, Copy, Debug)]
pub(super) struct Position {
    pub byte: u64,
    pub row: u64,
    pub line: u64,
}

impl Position {
    pub const FIRST: Self = Self {
        byte: 0,
        row: 1,
        line: 1,
    };
}

#[derive(Clone, Copy)]
pub(super) enum Target {
    Row(u64),
    Byte(u64),
}

impl Target {
    const fn includes(self, pos: Position) -> bool {
        match self {
            Self::Row(row) => pos.row <= row,
            Self::Byte(byte) => pos.byte <= byte,
        }
    }
}

/// Recent boundaries for reverse scrolling and a coarser set for seeks.
/// All can be forgotten without changing interpretation of a regular file.
pub(super) struct History {
    recent: [Position; 64],
    sparse: [Position; 64],
    stride: u64,
}

impl History {
    pub const fn new() -> Self {
        Self {
            recent: [Position::FIRST; 64],
            sparse: [Position::FIRST; 64],
            stride: 64,
        }
    }

    fn record(&mut self, pos: Position) {
        let i = pos.row - 1;
        self.recent[usize::try_from(i % 64).expect("slot")] = pos;
        while i / self.stride >= 64 {
            for j in 0..32 {
                self.sparse[j] = self.sparse[2 * j];
            }
            self.sparse[32..].fill(Position::FIRST);
            self.stride *= 2;
        }
        if i.is_multiple_of(self.stride) {
            self.sparse[usize::try_from(i / self.stride).expect("bounded grid")] = pos;
        }
    }

    pub fn restart(&self, target: Target, floor: u64, current: Position) -> Option<Position> {
        let retained = self
            .recent
            .iter()
            .chain(&self.sparse)
            .copied()
            .chain([current, Position::FIRST])
            .filter(|p| p.byte >= floor);
        retained
            .filter(|p| target.includes(*p))
            .max_by_key(|p| p.byte)
    }
}

/// The optional stub occupies slot zero. Other slots form a consecutive
/// interval. A source hit can start that interval at any column.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Columns {
    first: u64,
    frozen: bool,
    pub width: usize,
}

impl Columns {
    pub fn new(width: usize, pin: bool, column: u64) -> Self {
        let frozen = pin && width > 1;
        let base = u64::from(frozen);
        let stride = width as u64 - base;
        let first = base + (column.saturating_sub(base) / stride) * stride;
        Self {
            first,
            frozen,
            width,
        }
    }

    pub fn slot(self, column: u64) -> Option<usize> {
        if self.frozen && column == 0 {
            return Some(0);
        }
        let offset = column.checked_sub(self.first)?;
        let n = offset.checked_add(u64::from(self.frozen))?;
        (n < self.width as u64).then(|| usize::try_from(n).expect("visible column"))
    }
}

pub(super) struct Row {
    pub at: Position,
    pub columns: u64,
    pub cells: std::ops::Range<usize>,
}

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "only visible rows and fields, capped by the viewport budget before scanning"
)]
pub(super) struct Window {
    pub rows: Vec<Row>,
    pub fields: Vec<Field>,
    pub error: Option<Error>,
    pub column: u64,
    pub columns: Columns,
    pub height: usize,
}

impl Window {
    fn dimensions(rows: usize, cols: usize) -> (usize, usize) {
        let width = (cols / 18).max(1);
        (rows.min(8192 / width), width)
    }

    pub fn fits(&self, rows: usize, cols: usize) -> bool {
        (self.height, self.columns.width) == Self::dimensions(rows, cols)
    }

    pub fn size(&mut self, rows: usize, cols: usize, pin: bool) -> io::Result<()> {
        self.rows.clear();
        self.fields.clear();
        self.error = None;
        // Include one incomplete row in the same budget as the viewport.
        let (height, width) = Self::dimensions(rows, cols);
        self.height = height;
        self.columns = Columns::new(width, pin, self.column);
        self.rows
            .try_reserve_exact(self.height)
            .map_err(io::Error::other)?;
        self.fields
            .try_reserve_exact(self.columns.width * self.height)
            .map_err(io::Error::other)
    }

    pub fn selected(&self) -> Option<usize> {
        self.columns.slot(self.column)
    }

    pub fn selection(&self) -> Option<&Field> {
        self.fields
            .get(self.rows.first()?.cells.clone())?
            .get(self.selected()?)
    }
}

/// State immediately before the retained pipe bytes. Each intake can
/// evict at most one source window. Consume it once before reuse, even
/// while displaying raw source. Escaped newlines cannot establish a cut.
pub(in crate::pager) struct Floor {
    scanner: Scanner,
    row: u64,
    boundary: u64,
    error: Option<Error>,
}

impl Floor {
    pub const fn new(dialect: Dialect) -> Self {
        Self {
            scanner: Scanner::new(dialect),
            row: 1,
            boundary: 0,
            error: None,
        }
    }

    pub fn retain(&mut self, pages: &mut Pages) -> io::Result<()> {
        let at = self.scanner.offset();
        if at >= pages.start() || self.error.is_some() {
            return Ok(());
        }
        let n = usize::try_from(pages.start() - at).expect("one discarded read");
        let mut bytes = &pages.context_window(at)?[..n];
        while !bytes.is_empty() {
            match self.scanner.next(&mut bytes) {
                Ok(Some(field)) if field.last() => {
                    self.row += 1;
                    self.boundary = field.next_offset();
                }
                Ok(_) => {}
                Err(error) => {
                    self.error = Some(error);
                    break;
                }
            }
        }
        Ok(())
    }

    /// The scanner includes any partial quoted field or prior error.
    pub(in crate::pager) fn checkpoint(&self) -> (Scanner, u64) {
        (self.scanner.clone(), self.boundary)
    }

    pub(super) fn resume(&self, target: Target, pages: &Pages) -> Result<Job, Error> {
        if let Some(error) = self.error {
            return Err(error);
        }
        let mut job = Job::from_scanner(
            self.scanner.clone(),
            target,
            Position {
                byte: self.boundary,
                row: self.row,
                line: pages.first_line(),
            },
        );
        job.omit = self.boundary < pages.start();
        Ok(job)
    }
}

pub(super) struct Job {
    scanner: Scanner,
    target: Target,
    pub at: Position,
    previous: Option<Position>,
    line: u64,
    fields: u64,
    start: usize,
    omit: bool,
}

pub(super) enum Step {
    More,
    Wait,
    Done,
    Retry(Position),
}

impl Job {
    pub const fn new(dialect: Dialect, target: Target, at: Position) -> Self {
        Self::from_scanner(Scanner::at(dialect, at.byte), target, at)
    }

    const fn from_scanner(scanner: Scanner, target: Target, at: Position) -> Self {
        Self {
            scanner,
            target,
            at,
            previous: None,
            line: at.line,
            fields: 0,
            start: 0,
            omit: false,
        }
    }

    pub const fn protect(&self) -> u64 {
        if self.omit {
            self.scanner.offset()
        } else {
            self.at.byte
        }
    }

    pub fn skip_open(&mut self, window: &mut Window) {
        self.omit = true;
        self.previous = None;
        self.start = 0;
        self.target = Target::Row(self.at.row + 1);
        window.fields.clear();
        window.rows.clear();
    }

    fn accept(&mut self, field: Field, window: &mut Window, history: &mut History) -> bool {
        // Separator bytes belong to the field on their left. The empty
        // final field of an unterminated row may start exactly at EOF.
        if !self.omit
            && let Target::Byte(byte) = self.target
            && (byte < field.next_offset() || matches!(field.end, qat_table::End::Eof))
        {
            window.column = self.fields;
            // A byte seek may discover the column arbitrarily late in
            // a wide record. Its predecessors have already been released.
            window.columns.first = self.fields.max(u64::from(window.columns.frozen));
            self.target = Target::Row(self.at.row);
        }
        let visible = !self.omit && matches!(self.target, Target::Row(n) if self.at.row >= n);
        let next = field.next_offset();
        let last = field.last();
        // A byte seek discovers the selected column partway through
        // the row. Keep its stub tentatively, discarding it at a miss.
        let stub = window.columns.frozen
            && self.fields == 0
            && !self.omit
            && matches!(self.target, Target::Byte(_));
        if stub || visible && window.columns.slot(self.fields).is_some() {
            window.fields.push(field);
        }
        self.fields += 1;
        if !last {
            return false;
        }
        if !self.omit {
            history.record(self.at);
            self.previous = Some(self.at);
        }
        self.omit = false;
        if !visible {
            window.fields.truncate(self.start);
        }
        if visible {
            window.rows.push(Row {
                at: self.at,
                columns: self.fields,
                cells: self.start..window.fields.len(),
            });
            self.start = window.fields.len();
        }
        self.at = Position {
            byte: next,
            row: self.at.row + 1,
            line: self.line,
        };
        self.fields = 0;
        window.rows.len() == window.height
    }

    const fn exhausted(&self, window: &Window) -> Step {
        if window.rows.is_empty()
            && let Some(last) = self.previous
        {
            return Step::Retry(last);
        }
        Step::Done
    }

    pub fn step(
        &mut self,
        pages: &mut Pages,
        window: &mut Window,
        history: &mut History,
    ) -> io::Result<Step> {
        pages.verify()?;
        let mut fields = 4096;
        for _ in 0..4 {
            let mut bytes = pages.window(self.scanner.offset())?;
            if bytes.is_empty() {
                return Ok(self.tail(pages.is_live(), window, history));
            }
            while !bytes.is_empty() {
                let before = bytes;
                let result = self.scanner.next(&mut bytes);
                self.line += qat_index::count(&before[..before.len() - bytes.len()]);
                match result {
                    Ok(Some(field)) => {
                        if self.accept(field, window, history) {
                            return Ok(Step::Done);
                        }
                        fields -= 1;
                        if fields == 0 {
                            return Ok(Step::More);
                        }
                    }
                    Ok(None) => break,
                    Err(error) => {
                        window.error = Some(error);
                        return Ok(Step::Done);
                    }
                }
            }
        }
        Ok(Step::More)
    }

    fn tail(&mut self, live: bool, window: &mut Window, history: &mut History) -> Step {
        if live {
            if window.rows.is_empty()
                && matches!(self.target, Target::Row(u64::MAX))
                && let Some(last) = self.previous
            {
                return Step::Retry(last);
            }
            return Step::Wait;
        }
        match self.scanner.clone().finish() {
            Ok(Some(field)) => {
                self.accept(field, window, history);
            }
            Ok(None) => {}
            Err(error) => {
                window.error = Some(error);
                return Step::Done;
            }
        }
        self.exhausted(window)
    }
}
