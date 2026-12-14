//! JSON Lines projection. LF is an unconditional restart, including after
//! syntax errors. Only complete records are visible. All offsets are source
//! bytes, so searching and leaving this view need no coordinate conversion.
mod filtered;
mod inspect;
mod motion;
mod paint;
mod project;
mod reverse;

use super::{Pager, Place, search::Hit, table::TablePrefs};
pub(super) use filtered::find::Find;
use project::{Pending, ROWS, Row, Schema};
use qat_session::Action;
use qat_source::pages::{LIMIT, Pages};
use qat_terminal::Size;
use std::io;

struct Back {
    before: u64,
    lines: usize,
    number: Option<u64>,
}

pub(super) struct View {
    file: usize,
    pub active: bool,
    pub busy: bool,
    generation: u64,
    changed: bool,
    return_to: Option<inspect::Origin>,
    prefs: TablePrefs,
    schema: Schema,
    preview: Option<Schema>,
    column: usize,
    pub anchor: Option<u64>,
    #[expect(
        clippy::disallowed_types,
        reason = "128 viewport records at most, reserved before scanning"
    )]
    rows: Vec<Row>,
    pending: Pending,
    filter: Option<filtered::Filter>,
    ahead: usize,
    turns: motion::Turns,
    back: Option<Back>,
    start: u64,
    cursor: u64,
}

impl View {
    fn new(file: usize, prefs: TablePrefs) -> io::Result<Self> {
        let mut schema = Schema::default();
        schema.reserve()?;
        let mut pending = Pending::default();
        pending.reserve()?;
        Ok(Self {
            file,
            active: false,
            busy: false,
            generation: 0,
            changed: false,
            return_to: None,
            prefs,
            schema,
            preview: None,
            column: 0,
            anchor: None,
            #[expect(
                clippy::disallowed_types,
                reason = "empty until the first bounded viewport reservation"
            )]
            rows: Vec::new(),
            pending,
            filter: None,
            ahead: 0,
            turns: motion::Turns::default(),
            back: None,
            start: 0,
            cursor: 0,
        })
    }

    pub(super) const fn set_detail(&mut self, detail: super::detail::Detail) {
        self.prefs.detail = detail;
        self.busy = true;
    }

    fn height(&self, size: Size) -> usize {
        let room = self.room(size);
        (room - self.prefs.detail.height(room)).min(ROWS)
    }

    fn room(&self, size: Size) -> usize {
        let room = size.rows - 1;
        if self.prefs.row && room >= 2 {
            room - 1 - usize::from(room >= 3)
        } else {
            room
        }
    }

    pub(super) const fn filtered(&self) -> bool {
        self.filter.is_some()
    }

    pub(super) fn seeking(&self) -> bool {
        self.active
            && (self.back.is_some() || self.filter.as_ref().is_some_and(filtered::Filter::seeking))
    }

    pub(super) fn begin_preview(&mut self) -> io::Result<()> {
        let mut original = Schema::default();
        original.reserve()?;
        original.restore(&self.schema);
        self.preview = Some(original);
        Ok(())
    }

    pub(super) fn finish_preview(&mut self) {
        self.preview = None;
    }

    pub(super) fn leave(&mut self) {
        self.active = false;
        self.filter = None;
    }

    #[expect(
        clippy::disallowed_types,
        reason = "move the validated bounded draft into the active filter"
    )]
    pub(super) fn activate(&mut self, text: Vec<u8>) {
        self.turns.clear();
        self.ahead = 0;
        self.filter = (!text.is_empty()).then(|| filtered::Filter::new(text));
    }

    #[expect(
        clippy::disallowed_types,
        reason = "consume the bounded draft without copying it"
    )]
    pub(super) fn replace(
        &mut self,
        text: Vec<u8>,
        byte: u64,
        pages: &mut Pages,
    ) -> io::Result<()> {
        self.activate(text);
        // Source mode may have handed us the middle of a long record.
        if self.back.is_none() {
            self.reset(byte, pages)?;
        }
        Ok(())
    }

    pub fn reset(&mut self, byte: u64, pages: &mut Pages) -> io::Result<()> {
        self.turns.clear();
        self.reposition(byte, pages)
    }

    fn reposition(&mut self, byte: u64, pages: &mut Pages) -> io::Result<()> {
        self.generation = pages.replay_generation();
        if let Some(filter) = &mut self.filter {
            filter.reset();
        }
        self.ahead = 0;
        self.back = None;
        self.rows.clear();
        self.start = byte;
        self.cursor = byte;
        self.pending
            .reset(pages.at(byte)?.is_some_and(|s| s.continued));
        self.busy = true;
        Ok(())
    }

    const fn backward(&mut self, before: u64, lines: usize, number: Option<u64>) {
        self.back = Some(Back {
            before,
            lines,
            number,
        });
        self.busy = true;
    }

    fn rewind(&mut self, pages: &mut Pages, top: &mut Place) -> io::Result<bool> {
        let job = self.back.as_mut().expect("pending rewind");
        let low = job.before.saturating_sub(LIMIT as u64).max(pages.start());
        let n = usize::try_from(job.before.saturating_sub(low)).expect("one window");
        let bytes = &pages.window(low)?[..n];
        let mut start = low;
        for (i, &b) in bytes.iter().enumerate().rev() {
            if b == b'\n' {
                job.lines -= 1;
                if job.lines == 0 {
                    start += i as u64 + 1;
                    break;
                }
            }
        }
        if job.lines > 0 && low > pages.start() {
            job.before = low;
            return Ok(false);
        }
        top.byte = start;
        top.number = if start == pages.start() {
            Some(pages.first_line())
        } else {
            job.number
        };
        let ahead = self.ahead;
        self.reposition(start, pages)?;
        self.ahead = ahead;
        Ok(true)
    }

    fn forward(
        &mut self,
        page: bool,
        count: usize,
        pages: &mut Pages,
        top: &mut Place,
    ) -> io::Result<()> {
        let count = self.ahead.saturating_add(count);
        if self.back.is_some() {
            self.ahead = count;
            return Ok(());
        }
        let steps = count.min(
            self.rows
                .iter()
                .take_while(|r| r.next < pages.end() || page && pages.paused(top.byte))
                .count(),
        );
        if steps > 0 {
            top.byte = self.rows[steps - 1].next;
            top.number = top.number.map(|n| n + steps as u64);
            self.rows.drain(..steps);
            if self
                .rows
                .first()
                .is_some_and(|row| row.notice == Some(project::REBASE))
            {
                self.reposition(top.byte, pages)?;
            }
            self.busy = true;
        } else if page && pages.paused(top.byte) && self.rows.is_empty() && !self.busy {
            // Space releases the retained prefix of an oversized live row.
            // Leave the last byte available for piece alignment in source mode.
            let at = pages.containing(pages.end() - 1)?;
            if at > top.byte {
                top.byte = at;
                top.number = None;
                self.reset(at, pages)?;
                self.pending.reset(true);
            }
        }
        // Keep traversing incomplete records in bounded batches. Drop
        // outstanding moves at EOF or when waiting for new live input.
        self.ahead = if self.busy { count - steps } else { 0 };
        Ok(())
    }

    fn navigate(
        &mut self,
        key: Action,
        pages: &mut Pages,
        top: &mut Place,
        size: Size,
    ) -> io::Result<()> {
        self.anchor = None;
        let height = self.height(size);
        match key {
            Action::Start | Action::End => self.turns.clear(),
            Action::Up | Action::PageUp => {
                let steps = if key == Action::Up { 1 } else { height };
                if self.ahead != 0 || self.turns.pending() {
                    self.turns.reverse(steps)?;
                } else {
                    self.previous(steps, top, pages);
                }
                return Ok(());
            }
            Action::Down | Action::PageDown if self.turns.pending() => {
                self.turns
                    .forward(if key == Action::Down { 1 } else { height });
                return Ok(());
            }
            _ => (),
        }
        if self.filtered() && matches!(key, Action::End | Action::Down | Action::PageDown) {
            let mut filter = self.filter.take().expect("active filter");
            let result = filter.navigate(self, key, pages, top, height);
            self.filter = Some(filter);
            return result;
        }
        match key {
            Action::Left => self.column = self.column.saturating_sub(1),
            Action::Right => {
                self.column = (self.column + 1).min(self.schema.len().saturating_sub(1));
            }
            Action::ToggleHeaderColumn => self.prefs.column = !self.prefs.column,
            Action::ToggleHeaderRow => {
                self.prefs.row = !self.prefs.row;
                self.busy = true;
            }
            Action::Start => {
                top.byte = pages.start();
                top.number = Some(pages.first_line());
                self.reset(top.byte, pages)?;
            }
            Action::End if pages.end() > pages.start() => {
                self.ahead = 0;
                self.backward(pages.end() - 1, 1, None);
            }
            Action::Down => self.forward(false, 1, pages, top)?,
            Action::PageDown => self.forward(true, height, pages, top)?,
            _ => (),
        }
        Ok(())
    }

    fn commit(&mut self, pages: &mut Pages) -> io::Result<()> {
        self.pending.feed(None);
        let mut row = self
            .pending
            .commit(self.start, self.cursor, &mut self.schema, pages)?;
        // A union of unrelated shapes can fill the name budget even
        // when each record fits alone. Rebase only at the selected row.
        if self.rows.is_empty() && row.notice == Some(project::REBASE) {
            self.schema.clear();
            self.column = 0;
            row = self
                .pending
                .commit(self.start, self.cursor, &mut self.schema, pages)?;
        }
        if self.rows.is_empty()
            && let Some(at) = self.anchor.take()
            && let Some(col) = row.cells.iter().position(|s| s.start <= at && at < s.end)
        {
            self.column = col;
        }
        self.rows.push(row);
        self.start = self.cursor;
        self.pending.reset(false);
        Ok(())
    }

    /// Yield to the input owner between byte batches, even inside a string.
    pub fn advance(
        &mut self,
        pages: &mut Pages,
        top: &mut Place,
        size: Size,
        interrupted: &mut impl FnMut() -> bool,
    ) -> io::Result<bool> {
        if !self.busy {
            return Ok(false);
        }
        let changed = self.fill(pages, top, size, interrupted)?;
        if self.ahead == 0
            && self.back.is_none()
            && !self.seeking()
            && let Some((up, down)) = self.turns.pop()
        {
            self.previous(up, top, pages);
            self.ahead = down;
            self.busy = true;
        }
        Ok(changed)
    }

    fn previous(&mut self, steps: usize, top: &Place, pages: &Pages) {
        if let Some(filter) = &mut self.filter {
            if self.back.is_none() && (filter.seeking() || top.byte > pages.start()) {
                filter.previous(steps, top);
                self.busy = true;
            }
        } else {
            let rank = |n: u64| n.saturating_sub(steps as u64);
            if let Some(job) = &mut self.back {
                job.lines = job.lines.saturating_add(steps);
                job.number = job.number.map(rank);
            } else if top.byte > pages.start() {
                self.backward(top.byte - 1, steps, top.number.map(rank));
            }
        }
    }

    fn fill(
        &mut self,
        pages: &mut Pages,
        top: &mut Place,
        size: Size,
        interrupted: &mut impl FnMut() -> bool,
    ) -> io::Result<bool> {
        if self.back.is_some() && !self.rewind(pages, top)? {
            return Ok(false);
        }
        let height = self.height(size).max(if self.filtered() { 2 } else { 1 });
        if height > self.rows.len() {
            self.rows
                .try_reserve_exact(height - self.rows.len())
                .map_err(io::Error::other)?;
        }
        if let Some(mut filter) = self.filter.take() {
            let result = filter.advance(self, pages, top, height, interrupted);
            self.filter = Some(filter);
            return result;
        }
        let old = self.rows.len();
        let stop = pages
            .end()
            .min(self.cursor.saturating_add(4 * LIMIT as u64));
        while self.rows.len() < height && self.cursor < stop {
            let bytes = pages.window(self.cursor)?;
            let n =
                usize::try_from((stop - self.cursor).min(bytes.len() as u64)).expect("one window");
            let lf = bytes[..n].iter().position(|&b| b == b'\n');
            let len = lf.unwrap_or(n);
            self.pending.feed(Some(&bytes[..len]));
            self.cursor += len as u64;
            if lf.is_some() {
                self.cursor += 1;
                self.commit(pages)?;
            }
        }
        if self.cursor == pages.end()
            && self.cursor > self.start
            && !pages.is_live()
            && self.rows.len() < height
        {
            self.commit(pages)?;
        }
        self.busy = self.rows.len() < height && self.cursor < pages.end();
        let changed = !self.busy || self.rows.len() != old;
        if changed && self.ahead > 0 {
            self.forward(false, 0, pages, top)?;
        }
        Ok(changed)
    }
}

impl Pager {
    pub(super) fn records(&self) -> bool {
        self.records.as_ref().is_some_and(|v| v.active)
    }

    pub(super) fn open_records(&mut self) -> io::Result<()> {
        self.scratch.pretty = false;
        let file = self.top.file;
        if self.records.as_ref().is_none_or(|v| v.file != file) {
            self.records = Some(View::new(file, self.prefs)?);
        }
        let at = self
            .scratch
            .hit
            .or(self.scratch.cell)
            .filter(|h| h.file == file)
            .map_or(self.top.byte, |h| h.start);
        let pages = &mut self.inputs.docs[file].pages;
        let view = self.records.as_mut().expect("current view");
        view.prefs = self.prefs;
        view.active = true;
        view.changed = false;
        view.anchor = Some(at);
        self.top.header = false;
        self.top.anchor = 0;
        let at = at.clamp(
            pages.start(),
            pages.end().saturating_sub(1).max(pages.start()),
        );
        view.reset(self.top.byte, pages)?;
        view.backward(at, 1, self.top.number);
        self.search.cancel();
        self.scratch.hit = None;
        self.scratch.cell = None;
        self.end_origin = None;
        Ok(())
    }

    pub(super) fn filtered_column(&self) -> Option<usize> {
        self.records
            .as_ref()
            .filter(|v| v.active && v.filtered())
            .map(|v| v.column)
    }

    pub(super) fn restore_record(&mut self, column: usize, changed: bool) -> io::Result<()> {
        self.locate_record(column, None)?;
        if changed {
            // The LF before this saved position may have moved. Reuse the
            // bounded rewind from source mode before admitting any rows.
            self.records
                .as_mut()
                .expect("active records")
                .backward(self.top.byte, 1, None);
        }
        Ok(())
    }

    pub(super) fn locate_record(&mut self, column: usize, anchor: Option<u64>) -> io::Result<()> {
        let view = self.records.as_mut().expect("active records");
        if anchor.is_none()
            && let Some(original) = &view.preview
        {
            view.schema.restore(original);
        }
        view.column = column;
        view.anchor = anchor;
        view.reset(self.top.byte, &mut self.inputs.docs[self.top.file].pages)
    }

    fn reveal_record(&mut self) -> io::Result<()> {
        let view = self.records.as_mut().expect("active projection");
        view.leave();
        if let Some(hit) = self.scratch.hit {
            self.scratch.cell = None;
            if let Some(member) = self.search.member(hit) {
                if !self.check_member(&member)? {
                    return Ok(());
                }
                self.search.show_member(self.top.byte, hit, false);
            } else {
                self.search.cancel();
                self.search.message = if hit.start == hit.end {
                    "empty match"
                } else {
                    "match"
                };
            }
            let pages = &mut self.inputs.docs[hit.file].pages;
            self.top.byte = pages.containing(
                hit.start
                    .min(pages.end().saturating_sub(1))
                    .max(pages.start()),
            )?;
            return Ok(());
        }
        self.search.cancel();
        let pages = &mut self.inputs.docs[view.file].pages;
        self.scratch.cell = view
            .rows
            .first()
            .and_then(|r| r.selected(view.column))
            .map(|span| Hit {
                file: view.file,
                start: span.start,
                end: span.end,
            });
        if let Some(hit) = self.scratch.cell {
            self.top.byte = pages.containing(hit.start)?;
        }
        Ok(())
    }

    pub(super) fn record_key(&mut self, key: Action) -> io::Result<bool> {
        self.records.as_mut().expect("active records").changed = false;
        if self.filtered_column().is_some() {
            match key {
                Action::SearchForward
                | Action::SearchBackward
                | Action::NextMatch
                | Action::PreviousMatch => return Ok(false),
                Action::ToggleNumbers | Action::ToggleTable | Action::Quit => {}
                Action::PageDown
                    if let Some((file, keep)) = self.search.paused(&self.inputs.docs, self.top) =>
                {
                    self.scratch.hit = None;
                    self.search.forget_selection();
                    let pages = &mut self.inputs.docs[file].pages;
                    if keep <= pages.start() {
                        self.search.cancel();
                        self.search.message = "record exceeds live history";
                    } else {
                        self.top.byte = keep;
                        self.top.number = None;
                        let view = self.records.as_mut().expect("filtered records");
                        view.anchor = None;
                        view.reset(keep, pages)?;
                        view.filter
                            .as_mut()
                            .expect("active filter")
                            .release_prefix();
                    }
                    return Ok(true);
                }
                _ => {
                    self.search.cancel();
                    self.scratch.hit = None;
                }
            }
        }
        match key {
            Action::Quit | Action::Line(_) => return Ok(false),
            Action::ToggleTable => self.reveal_record()?,
            Action::ToggleNumbers => self.numbers = !self.numbers,
            Action::SearchBackward
            | Action::SearchForward
            | Action::NextMatch
            | Action::PreviousMatch => {
                self.reveal_record()?;
                return Ok(false);
            }
            Action::Cancel => {
                let view = self.records.as_mut().expect("active projection");
                if view.filtered() {
                    view.filter = None;
                    if view.back.is_none() {
                        view.reset(self.top.byte, &mut self.inputs.docs[self.top.file].pages)?;
                    }
                } else if view.busy {
                    view.leave();
                }
            }
            _ => {
                let view = self.records.as_mut().expect("active projection");
                view.navigate(
                    key,
                    &mut self.inputs.docs[self.top.file].pages,
                    &mut self.top,
                    self.size,
                )?;
                self.prefs = view.prefs;
            }
        }
        Ok(true)
    }
}
