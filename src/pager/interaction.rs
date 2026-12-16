//! The renderer owns the event loop. Work is resumed in bounded batches
//! between input checks. An idle renderer, including a waiting search, sleeps.

use std::io;
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};

use lodestone_search::Direction::{self, Backward, Forward};
use qat_session::{Action, Keys};
use qat_terminal::{Control, Event};
use qat_view::screen::Screen;

use super::rank::{Goal, Rank};
use super::search::{Bookmark, Column, Edit, Member};
use super::{Budget, Pager, Place};

#[derive(Default)]
struct Motion {
    eligible: bool,
    skipped: u8,
}

#[derive(Default)]
struct Work {
    escape: Option<Instant>,
    deferred: Option<io::Result<Event>>,
    motion: Motion,
    back: usize,
    rank: Option<Rank>,
    jumping: bool,
    dirty: bool,
    recovering: bool,
}

impl Work {
    // Acknowledge only a completed movement. Commit every move in order
    // (including clamping and reversals), but skip intermediate paints
    // when another row key is already queued. Stop at the first other
    // event. A reserved owner byte can disappear, so bound the wait too.
    fn next_motion(&mut self, control: &mut Control, keys: &Keys) -> io::Result<bool> {
        if self.motion.eligible
            && self.motion.skipped < 15
            && self.deferred.is_none()
            && control.input_pending().unwrap_or(false)
        {
            let event = control.poll(None, 1)?;
            self.deferred = Some(Ok(event));
            if let Event::Key(byte) = event {
                let mut preview = keys.clone();
                if matches!(preview.feed(byte), Some(Action::Up | Action::Down))
                    || preview.arrow_pending()
                {
                    self.motion.skipped += 1;
                    return Ok(true);
                }
            }
        }
        self.motion.skipped = 0;
        Ok(false)
    }

    const fn redraw_selection(&mut self) {
        self.rank = None;
        self.back = 0;
        self.jumping = false;
        self.dirty = true;
    }
}

impl Pager {
    pub(super) fn origin(&mut self) -> io::Result<u64> {
        let at = self.top;
        if at.header || at.anchor == 0 {
            return Ok(at.byte);
        }
        let doc = &mut self.inputs.docs[at.file];
        let Some(item) = doc.item(
            at,
            self.size.cols,
            self.numbers,
            self.depth,
            &mut self.scratch,
        )?
        else {
            return Ok(at.byte);
        };
        self.scratch.locate = Some(item.line.offset(item.line.row(at.anchor)));
        let offset = doc
            .item(
                at,
                self.size.cols,
                self.numbers,
                self.depth,
                &mut self.scratch,
            )?
            .and_then(|item| item.source)
            .unwrap_or(0);
        Ok(at.byte + offset as u64)
    }

    fn toggle_pretty(&mut self) -> io::Result<()> {
        if self.inputs.docs[self.top.file].json() {
            return self.toggle_expansion();
        }
        if let Some(view) = self.records.as_mut().filter(|view| view.active) {
            self.search.cancel();
            self.scratch.hit = None;
            view.leave();
            self.scratch.pretty = true;
            return Ok(());
        }
        let byte = self.origin()?;
        self.scratch.pretty = !self.scratch.pretty;
        self.top.anchor = 0;
        if byte > self.top.byte && self.scratch.cell.is_none() && self.scratch.hit.is_none() {
            // Reflow around the same source byte without leaving a selection.
            self.scratch.hit = Some(super::search::Hit {
                file: self.top.file,
                start: byte,
                end: byte + 1,
            });
            let item = self.inputs.docs[self.top.file].item(
                self.top,
                self.size.cols,
                self.numbers,
                self.depth,
                &mut self.scratch,
            )?;
            self.top.anchor = item.and_then(|item| item.selected).unwrap_or(0);
            self.scratch.hit = None;
        }
        Ok(())
    }

    fn search_origin(&mut self, direction: Direction) -> io::Result<(usize, u64)> {
        if self.filtered_column().is_some() {
            return Ok((self.top.file, self.top.byte));
        }
        if let Some(hit) = self.scratch.cell {
            return Ok((hit.file, hit.start));
        }
        if direction == Backward
            && let Some(end) = self.end_origin
        {
            return Ok((end.file, end.byte));
        }
        Ok((self.top.file, self.origin()?))
    }

    fn prompt(&mut self, direction: Direction, field: Option<Column>) -> io::Result<()> {
        let saved = Bookmark {
            generation: self.inputs.docs[self.top.file].pages.replay_generation(),
            refuted: false,
            expansion: self.scratch.expansion.as_ref().map(|e| e.top),
            top: self.top,
            end: self.end_origin,
            hit: self.scratch.hit,
            cell: self.scratch.cell,
            origin: self.search_origin(direction)?,
            column: self.filtered_column(),
            field,
        };
        if saved.column.is_some() {
            self.records
                .as_mut()
                .expect("filtered view")
                .begin_preview()?;
        }
        self.search.prompt(direction, &saved);
        Ok(())
    }

    fn repeat(&mut self, direction: Direction, field: Option<Column>) -> io::Result<()> {
        if self.search.defer_repeat(direction) {
            return Ok(());
        }
        let hit = self.scratch.hit;
        let filtered = self.filtered_column().is_some();
        let (file, origin) = if let Some(position) = hit.filter(|_| !filtered) {
            (position.file, position.start)
        } else {
            self.search_origin(direction)?
        };
        let origin = self.search.field_origin(direction, field, origin);
        self.search
            .start(&self.inputs.docs, direction, (file, origin), hit, filtered);
        Ok(())
    }

    // A structural search can detect a rewrite that also invalidates
    // displayed spans and line counts, even if the byte offsets survive.
    pub(super) fn invalidate_selection(&mut self) {
        self.cache = super::rank::Cache::default();
        self.top.number = None;
        self.scratch.hit = None;
        self.scratch.expansion = None;
        self.scratch.cell = None;
    }

    fn edit(&mut self, key: u8, keys: &mut Keys, work: &mut Work) -> io::Result<()> {
        if key == 27 {
            // An arrow can start with the same Escape that closes the prompt.
            keys.feed(key);
        }
        work.dirty = true;
        let edit = self.search.edit(key)?;
        match edit {
            Edit::Restore(saved) | Edit::Preview(saved, _) => {
                work.rank = None;
                self.top = saved.top;
                self.end_origin = saved.end;
                self.scratch.hit = saved.hit;
                self.scratch.cell = saved.cell;
                // A later draft can invalidate the saved result. Keep
                // its position and pattern without rerunning it on Esc.
                let pages = &mut self.inputs.docs[saved.top.file].pages;
                if key == 27 || saved.expansion.is_some() && matches!(edit, Edit::Restore(_)) {
                    pages.verify_replay()?;
                }
                let changed = saved.refuted || pages.replay_generation() != saved.generation;
                self.scratch.expansion = saved
                    .expansion
                    .filter(|_| !changed && matches!(edit, Edit::Restore(_)))
                    .map(super::expand::Expansion::resume);
                if changed {
                    self.invalidate_selection();
                    if key == 27 {
                        self.search.cancel();
                        self.search.table_error = None;
                    }
                }
                if let Some(column) = saved.column {
                    self.restore_record(column, changed)?;
                }
                if key == 27 && saved.field.is_some() {
                    self.scratch.cell = None;
                    self.grid
                        .as_mut()
                        .expect("saved table")
                        .resize(self.size, &self.inputs.docs[saved.top.file])?;
                }
                if let Edit::Preview(_, direction) = edit {
                    self.scratch.hit = None;
                    self.scratch.cell = None;
                    let (file, origin) = saved.origin;
                    let origin = self.search.field_origin(direction, saved.field, origin);
                    self.search.start(
                        &self.inputs.docs,
                        direction,
                        (file, origin),
                        None,
                        saved.column.is_some(),
                    );
                }
            }
            Edit::Jump(direction) => self.repeat(direction, None)?,
            Edit::Stay => {}
        }
        if self.search.editing().is_none() {
            // An unavailable scope can leave the saved preview on screen
            // without accepting its member. Its layout cannot outlive it.
            if self.scratch.expansion.is_some() && self.expandable().is_none() {
                self.scratch.expansion = None;
                self.scratch.hit = None;
                self.top.anchor = 0;
            }
            if let Some(view) = &mut self.records {
                view.finish_preview();
            }
        }
        Ok(())
    }

    fn ignores(&self, action: Action) -> bool {
        if action == Action::TogglePretty {
            return self.table() && !self.records()
                || !self.inputs.docs[self.top.file].records() && self.expandable().is_none();
        }
        !self.table()
            && (matches!(
                action,
                Action::ToggleWrap
                    | Action::ToggleDecode
                    | Action::Left
                    | Action::Right
                    | Action::ToggleHeaderRow
                    | Action::ToggleHeaderColumn
            ) || action == Action::ToggleTable
                && !self.json_table
                && !self.inputs.docs[self.top.file].records()
                && self.dialect.is_none()
                && self.inputs.docs[self.top.file].dialect().is_none())
    }

    /// A saved pair can outlive a grant or a table view. A detected
    /// rewrite can invalidate both spans and the row containing them.
    pub(super) fn check_member(&mut self, member: &Member) -> io::Result<bool> {
        let pages = &mut self.inputs.docs[member.key.file].pages;
        if pages.verify_replay()? == member.generation && member.key.start >= pages.start() {
            return Ok(true);
        }
        self.top.byte = pages.containing(self.top.byte.max(pages.start()))?;
        self.top.anchor = 0;
        self.invalidate_selection();
        if self.search.editing().is_none() {
            self.search.cancel();
            self.search.message = "selection changed, search again";
        }
        Ok(false)
    }

    fn toggle_member(&mut self, work: &mut Work) -> io::Result<()> {
        let Some(hit) = self.scratch.hit else {
            return Ok(());
        };
        let Some(member) = self.search.member(hit) else {
            return Ok(());
        };
        work.redraw_selection();
        if !self.check_member(&member)? {
            return Ok(());
        }
        let target = member.other(hit);
        let doc = &mut self.inputs.docs[hit.file];
        let expandable = hit == member.key
            && doc.pipe.is_none()
            && doc.json()
            && matches!(doc.pages.window(target.start)?[0], b'{' | b'[');
        self.scratch.expansion = None;
        self.search.show_member(self.top.byte, target, expandable);
        self.select_hit(target, None)
    }

    fn expandable(&self) -> Option<Member> {
        self.search
            .member(self.scratch.hit?)
            .filter(|m| m.expandable)
    }

    fn toggle_expansion(&mut self) -> io::Result<()> {
        let Some(member) = self.expandable() else {
            return Ok(());
        };
        if self.check_member(&member)? {
            if self.scratch.expansion.take().is_some() {
                self.select_hit(self.scratch.hit.expect("expanded value"), None)?;
            } else {
                self.scratch.expansion = Some(super::expand::Expansion::default());
            }
        }
        Ok(())
    }

    fn expanded_action(&mut self, action: Action) -> io::Result<bool> {
        if action == Action::Quit || self.inspecting() {
            return Ok(true);
        }
        let member = self.expandable().expect("expanded selection");
        if !self.check_member(&member)? {
            return Ok(false);
        }
        match action {
            Action::Up
            | Action::Down
            | Action::PageDown
            | Action::PageUp
            | Action::SearchForward
            | Action::SearchBackward
            | Action::ToggleNumbers => {}
            Action::PreviousMatch | Action::NextMatch => {
                self.select_hit(self.scratch.hit.expect("expanded value"), None)?;
            }
            _ => self.scratch.expansion = None,
        }
        Ok(true)
    }

    // Resizes and continued recovery can paint without a new command.
    fn refresh_expansion(&mut self, work: &mut Work) -> io::Result<()> {
        if self.inspecting() {
            if !self.check_cell()? {
                work.redraw_selection();
            }
        } else if self.scratch.expansion.is_some()
            && let Some(member) = self.expandable().or_else(|| self.search.saved_member())
            && !self.check_member(&member)?
        {
            work.redraw_selection();
        }
        Ok(())
    }

    fn command(&mut self, key: u8, keys: &mut Keys, work: &mut Work) -> io::Result<Option<Action>> {
        if self.filter_prompt.is_some() {
            work.dirty = true;
            self.edit_filter(key, keys)?;
            return Ok(None);
        }
        if self.search.editing().is_some() {
            self.edit(key, keys, work)?;
            return Ok(None);
        }
        let Some(action) = keys.feed(key) else {
            if key == 11 && (self.records() || self.inspecting()) {
                if self.toggle_cell()? {
                    work.redraw_selection();
                }
            } else if key == 11 && !self.table() {
                self.toggle_member(work)?;
            }
            return Ok(None);
        };
        if action == Action::Cancel
            && (work.back != 0
                || self.scratch.expansion.is_some()
                || self.scanning_table()
                || self
                    .records
                    .as_ref()
                    .is_some_and(super::records::View::filtered))
        {
            // An arrow prefix must not discard a pending movement or a
            // projection. Pause until the owner forwards the next byte.
            work.escape = Some(Instant::now() + Duration::from_millis(50));
            return Ok(None);
        }
        if self.inspecting() && action != Action::Quit {
            if !self.check_cell()? {
                work.redraw_selection();
                return Ok(None);
            }
            // Scroll within the expansion. Other commands act on the
            // original table, including changes to its filter or query.
            if !matches!(
                action,
                Action::Up
                    | Action::Down
                    | Action::PageDown
                    | Action::PageUp
                    | Action::ToggleNumbers
            ) {
                self.resume_table();
                work.redraw_selection();
                if action == Action::ToggleTable {
                    return Ok(None);
                }
            }
        }
        let action = if self.records() && matches!(key, b'\n' | b'\r') {
            Action::ToggleTable
        } else {
            action
        };
        if action == Action::Filter {
            if self.records()
                || !self.table() && (self.json_table || self.inputs.docs[self.top.file].records())
            {
                self.filter_prompt = Some(super::filter::Prompt::default());
                work.dirty = true;
                work.back = 0;
                work.rank = None;
                work.jumping = false;
            }
            return Ok(None);
        }
        if self.ignores(action) {
            return Ok(None);
        }
        Ok(Some(action))
    }

    fn key(
        &mut self,
        key: u8,
        keys: &mut Keys,
        work: &mut Work,
        live: Option<usize>,
    ) -> io::Result<bool> {
        let Some(action) = self.command(key, keys, work)? else {
            return Ok(false);
        };
        work.rank = None;
        let pending = std::mem::take(&mut work.back);
        work.jumping = false;
        work.dirty = true;
        if action == Action::TogglePretty {
            self.toggle_pretty()?;
            return Ok(false);
        }
        if self.scratch.expansion.is_some() && !self.expanded_action(action)? {
            return Ok(false);
        }
        // Revealing a table switches to source mode. Capture the actual
        // ordinal first, even if this row lacks the selected field.
        let field = match action {
            Action::SearchForward
            | Action::SearchBackward
            | Action::NextMatch
            | Action::PreviousMatch => self
                .grid
                .as_ref()
                .filter(|g| g.active)
                .map(super::table::Grid::column),
            _ => None,
        };
        if self.table_key(action)? {
            return Ok(false);
        }
        match action {
            Action::Quit => return Ok(true),
            Action::Cancel => {
                if self.search.message.is_empty() {
                    // Wait for the final byte of an arrow or paging sequence.
                    work.dirty = false;
                }
                self.search.cancel();
                self.scratch.hit = None;
            }
            Action::ToggleNumbers => self.numbers = !self.numbers,
            Action::SearchForward => self.prompt(Forward, field)?,
            Action::SearchBackward => self.prompt(Backward, field)?,
            Action::NextMatch => self.repeat(Forward, field)?,
            Action::PreviousMatch => self.repeat(Backward, field)?,
            Action::PageDown
                if let Some((file, keep)) = self.search.paused(&self.inputs.docs, self.top) =>
            {
                // Space authorises expiry of the old viewport. Preserve
                // every byte that could still begin the pending match.
                let pages = &mut self.inputs.docs[file].pages;
                let byte = pages.containing(keep)?;
                self.search.forget_selection();
                if byte <= pages.start() {
                    self.search.cancel();
                    self.search.message = "query exceeds live history";
                } else {
                    self.top = Place {
                        file,
                        byte,
                        header: false,
                        number: None,
                        anchor: 0,
                    };
                }
                self.scratch.hit = None;
                self.end_origin = None;
            }
            movement => {
                work.motion.eligible = matches!(movement, Action::Up | Action::Down)
                    && live.is_none()
                    && self.scratch.expansion.is_none()
                    && !self.table();
                self.end_origin = None;
                self.scratch.cell = None;
                if self.scratch.expansion.is_none() {
                    self.scratch.hit = None;
                    self.search.cancel();
                }
                match movement {
                    Action::Up => work.back = pending.saturating_add(1),
                    Action::Down => self.down(1)?,
                    Action::PageUp => work.back = pending.saturating_add(self.height()),
                    Action::PageDown => self.down(self.height())?,
                    Action::Start => self.jump_to(self.inputs.first()),
                    Action::End => {
                        self.jump_to(self.end(live.unwrap_or(self.inputs.docs.len() - 1)));
                        self.end_origin = Some(self.top);
                        if self.inputs.docs[self.top.file].records() {
                            work.back = self.height();
                        } else {
                            self.up(self.height(), true)?;
                        }
                    }
                    Action::Line(n) => {
                        work.jumping = self.records();
                        work.rank = Some(self.rank(Goal::Line(n)));
                        work.dirty = false;
                    }
                    _ => unreachable!(),
                }
            }
        }
        Ok(false)
    }

    // Transfer before the first destination read (including the backwards
    // walk for G). As in park_outside, invalidate both lexer and line state.
    fn jump_to(&mut self, target: Place) {
        if !self.search.retains_pages()
            && let Ok([from, to]) = self
                .inputs
                .docs
                .get_disjoint_mut([self.top.file, target.file])
            && from.pages.recycle_into(&mut to.pages)
        {
            from.history = super::syntax::History::new();
            self.cache.select(target.file);
        }
        self.top = target;
    }

    fn select_hit(&mut self, hit: super::search::Hit, row: Option<u64>) -> io::Result<()> {
        self.scratch.expansion = None;
        self.end_origin = None;
        self.scratch.cell = None;
        self.scratch.hit = Some(hit);
        let pages = &mut self.inputs.docs[hit.file].pages;
        // EOF is a searchable boundary without a row of its own.
        let at = hit
            .start
            .min(pages.end().saturating_sub(1))
            .max(pages.start());
        let byte = if let Some(row) = row {
            row
        } else {
            pages.containing(at)?
        };
        self.top = Place {
            file: hit.file,
            header: false,
            byte,
            anchor: 0,
            number: (byte == pages.start()).then(|| pages.first_line()),
        };
        if row.is_some() {
            self.locate_record(0, Some(hit.start))?;
        }
        Ok(())
    }

    fn advance_scroll(&mut self, back: &mut usize) -> io::Result<()> {
        if *back != 0 {
            // Many arrows can arrive during one cold replay. Keep the
            // distance, but walk at most a viewport per input check.
            let rows = (*back).min(self.height().max(1));
            let remaining = self.up(rows, false)?;
            *back -= rows - remaining;
        }
        if self.scratch.expansion.is_some()
            && self.scratch.hit.is_some_and(|h| h.file != self.top.file)
        {
            if self.inspecting() {
                self.resume_table();
                *back = 0;
                return Ok(());
            }
            self.scratch.expansion = None;
            self.scratch.hit = None;
            self.search.cancel();
        }
        Ok(())
    }

    fn advance(&mut self, work: &mut Work, control: &mut Control) -> io::Result<()> {
        if let Some(grid) = self.grid.as_mut().filter(|g| g.active) {
            work.dirty |= grid.advance(
                &mut self.inputs.docs[self.top.file],
                &mut self.top,
                self.size,
            )?;
            return Ok(());
        }
        let mut checks = 0;
        let mut stop = || {
            if work.deferred.is_some() {
                return true;
            }
            checks += 1;
            if checks < 32 {
                return false;
            }
            checks = 0;
            let event = control.poll(None, 0);
            if matches!(event, Ok(Event::Timeout)) {
                return false;
            }
            work.deferred = Some(event);
            true
        };
        if self.records() && work.jumping {
            if let Some(job) = work.rank.take() {
                work.rank = self.resolve(job)?;
            }
            if work.rank.is_some() {
                return Ok(());
            }
            work.jumping = false;
            let view = self.records.as_mut().expect("active records");
            view.anchor = None;
            view.reset(self.top.byte, &mut self.inputs.docs[self.top.file].pages)?;
            work.dirty = true;
        }
        self.advance_scroll(&mut work.back)?;
        if work.back != 0 {
            return Ok(());
        }
        if self.search.active() {
            let last = self.search.message;
            // The grant can invalidate a displayed result even when it
            // yields or ends without a replacement.
            let file = self.top.file;
            let generation = self.inputs.docs[file].pages.replay_generation();
            let result =
                self.search
                    .tick(&mut self.inputs.docs, self.records.as_mut(), &mut stop)?;
            // Invalid JSON around a validated key proves a rewrite that
            // the file stamps did not report.
            if self.search.refuted || self.inputs.docs[file].pages.replay_generation() != generation
            {
                self.invalidate_selection();
                work.rank = None;
                work.dirty = true;
                if result.is_none() {
                    self.search.forget_selection();
                    if let Some(column) = self.filtered_column() {
                        self.restore_record(column, true)?;
                    }
                }
            }
            if let Some((hit, row)) = result {
                self.select_hit(hit, row)?;
                work.rank = None;
                work.dirty = true;
            }
            if let Some(direction) = self.search.next_repeat() {
                self.repeat(direction, None)?;
            }
            work.dirty |= last != self.search.message;
        }
        if self.records() {
            let view = self.records.as_mut().expect("active records");
            let old = self.top.byte;
            work.dirty |= view.advance(
                &mut self.inputs.docs[self.top.file].pages,
                &mut self.top,
                self.size,
                &mut stop,
            )?;
            if old != self.top.byte {
                work.rank = None;
            }
        }
        if work.dirty && self.numbers && self.top.number.is_none() && work.rank.is_none() {
            work.rank = Some(self.rank(Goal::Byte(self.top.byte)));
        }
        if let Some(job) = work.rank.take() {
            work.rank = self.resolve(job)?;
            work.dirty |= work.rank.is_none();
        }
        Ok(())
    }

    fn protect(&self, file: usize) -> u64 {
        let pages = &self.inputs.docs[file].pages;
        // Moving a preview must not authorise eviction of the
        // location Escape will restore.
        let protect_at = |at: Place| match file.cmp(&at.file) {
            std::cmp::Ordering::Equal => at.byte,
            std::cmp::Ordering::Less => pages.end(),
            std::cmp::Ordering::Greater => pages.start(),
        };
        if self.top.file == file
            && self
                .records
                .as_ref()
                .is_some_and(|v| v.seeking() || v.active && v.filtered() && self.search.active())
        {
            return pages.start();
        }
        let current = if file == self.top.file {
            self.search.protect(self.top.byte)
        } else {
            protect_at(self.top)
        };
        let current = current.min(
            self.search
                .structural_floor(file, &self.inputs.docs)
                .unwrap_or_else(|| pages.end()),
        );
        if let Some(grid) = self
            .grid
            .as_ref()
            .filter(|g| g.active && self.top.file == file)
        {
            return grid.protect(current);
        }
        self.search
            .saved_top()
            .map_or(current, |saved| current.min(protect_at(saved)))
    }

    fn scanning_table(&self) -> bool {
        self.records.as_ref().is_some_and(|v| v.active && v.busy)
            || self.grid.as_ref().is_some_and(|g| g.active && g.busy)
    }

    fn event(
        &mut self,
        control: &mut Control,
        input: Option<i32>,
        work: &mut Work,
        keys: &mut Keys,
    ) -> io::Result<Event> {
        if let Some(event) = work.deferred.take() {
            return event;
        }
        let Some(deadline) = work.escape else {
            let busy = work.back != 0
                || work.recovering
                || work.rank.is_some()
                || self.search.active()
                || self.scanning_table();
            return control.poll(
                input,
                if busy && self.filter_prompt.is_none() {
                    0
                } else {
                    -1
                },
            );
        };
        // No document read can settle the ambiguous prefix. A resize or
        // interrupted wait must not renew the deadline or consume a key.
        let wait = deadline.saturating_duration_since(Instant::now());
        let ms = wait.as_nanos().div_ceil(1_000_000);
        let event = control.poll(None, i32::try_from(ms).expect("short Escape deadline"))?;
        match event {
            Event::Resize(_) | Event::Document => return Ok(event),
            Event::Timeout if Instant::now() < deadline => return Ok(event),
            Event::Key(byte) if Keys::introduces_sequence(byte) => {}
            Event::Key(_) | Event::Timeout => {
                *keys = Keys::new(self.search.keys);
                work.rank = None;
                work.back = 0;
                work.jumping = false;
                work.dirty = true;
                if self.inspecting() {
                    self.toggle_cell()?;
                } else if self.scratch.expansion.is_some() {
                    self.toggle_expansion()?;
                    self.scratch.hit = None;
                    self.search.cancel();
                } else {
                    self.table_key(Action::Cancel)?;
                }
            }
        }
        work.escape = None;
        Ok(event)
    }

    pub(super) fn interact(&mut self, control: &mut Control) -> io::Result<bool> {
        self.size = control.size();
        let mut keys = Keys::new(self.search.keys);
        let mut screen = Screen::default();
        let mut output = io::BufWriter::with_capacity(8192, io::stdout().lock());
        let mut work = Work {
            dirty: true,
            ..Work::default()
        };
        if self.dialect.is_some() || self.json_table {
            self.open_table()?;
            self.advance(&mut work, control)?;
        }
        loop {
            if (work.dirty || work.recovering) && work.back == 0 {
                work.recovering = !self.table()
                    && !self.top.header
                    && self.inputs.docs[self.top.file].prepare(
                        self.top.file,
                        self.top.byte,
                        &mut Budget::new(),
                        &mut self.scratch,
                    )?;
                let provisional = work.dirty
                    && !self.inputs.docs[self.top.file].records()
                    && self.scratch.expansion.is_none();
                if (provisional || !work.recovering)
                    && (work.recovering
                        || work.rank.is_some()
                        || !work.next_motion(control, &keys)?)
                {
                    self.draw(&mut screen, &mut output, work.recovering)?;
                    work.dirty = false;
                    work.motion.skipped = 0;
                }
            }
            let live = self.inputs.docs.iter().position(|d| d.pages.is_live());
            let protect = live.map_or(0, |file| self.protect(file));
            let input = live.and_then(|file| {
                let doc = &self.inputs.docs[file];
                doc.pipe
                    .as_ref()
                    .filter(|_| !doc.pages.paused(protect))
                    .map(AsRawFd::as_raw_fd)
            });
            work.motion.eligible = false;
            match self.event(control, input, &mut work, &mut keys)? {
                Event::Key(key) => {
                    if self.key(key, &mut keys, &mut work, live)? {
                        return Ok(self.inputs.failed);
                    }
                    // A held Escape can cancel its own paint, never the
                    // movement preceding it. A split report may stop here.
                    if work.motion.skipped > 0 && keys.arrow_pending() {
                        work.dirty = true;
                        work.motion.eligible = true;
                    }
                }
                Event::Resize(size) => {
                    self.refresh_expansion(&mut work)?;
                    screen.invalidate();
                    self.size = size;
                    if let Some(v) = self.records.as_mut().filter(|v| v.active) {
                        v.busy = true;
                    }
                    if let Some(grid) = self.grid.as_mut().filter(|g| g.active) {
                        grid.resize(size, &self.inputs.docs[self.top.file])?;
                    }
                    work.dirty = true;
                }
                Event::Document => {
                    if let Some(file) = live {
                        let doc = &mut self.inputs.docs[file];
                        doc.ingest(protect)?;
                        self.search.wake();
                        if let Some(v) = self
                            .records
                            .as_mut()
                            .filter(|v| v.active && self.top.file == file)
                        {
                            v.busy = true;
                        }
                        if let Some(grid) = self
                            .grid
                            .as_mut()
                            .filter(|g| g.active && self.top.file == file)
                        {
                            grid.wake();
                        }
                        work.dirty = true;
                    }
                }
                Event::Timeout => self.refresh_expansion(&mut work)?,
            }
            if work.escape.is_none() && self.filter_prompt.is_none() {
                self.advance(&mut work, control)?;
            }
        }
    }
}

#[cfg(test)]
mod switches;
