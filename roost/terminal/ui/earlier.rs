//! The stretch of a long conversation that this view holds.
//!
//! The host keeps a window of the newest entries and writes each one that
//! leaves it to a file. A view that follows the conversation holds that
//! window and nothing else. When its reader goes further back it reads the
//! file a piece at a time, keeps the pieces around what is on screen and
//! lets the rest go, the window included once the reader is well above
//! it. So a view holds about a window's worth of a conversation of any
//! length, and every entry can still be reached.
use super::*;
use message::Held;
use roost_core::{earlier::Earlier, source::Source};
use std::{collections::VecDeque, ops::Range};
use window::{PAGES, key};

/// About how much of the file is held around what is on screen. The trim
/// keeps the pieces a frame shows and one on either side whatever this is,
/// so a reader who turns round finds the next screen already held.
const NEAR: u64 = 2 * PIECE as u64;
/// How much of the file this view reads at a time: a few screens of short
/// messages. A long entry is a piece by itself.
const PIECE: usize = roost_core::earlier::PIECE / 4;

/// A stretch of the file whose entries are held, and the key of the first.
struct Piece {
    at: Range<u64>,
    from: u64,
}

#[derive(Default)]
#[expect(clippy::disallowed_types, reason = "a few pieces around the screen")]
pub(super) struct Reach {
    /// The file as the host last described it: where it is and how much
    /// of it is written. Nothing past that length is read.
    file: Option<Earlier>,
    /// The host's count of records that no longer stand. When it moves, a
    /// held piece may show something that has been replaced.
    changed: u64,
    stale: bool,
    /// The pieces held, oldest first, each starting where the last ends.
    pieces: VecDeque<Piece>,
    /// The host's window is not held: the reader is well above it.
    away: bool,
    /// Ask for the whole window again, to hold it after the pieces.
    joining: bool,
    /// The key of the window's first entry.
    first: u64,
    /// The first and last message of the last frame.
    pub(super) shown: Option<(u64, u64)>,
}

impl Reach {
    /// Whether rows from the host's window belong in what is held.
    pub(super) fn joined(&self) -> bool {
        !self.away
    }
    /// What to ask the host for: everything when joining its window again.
    pub(super) fn since(&self, rev: u64) -> u64 {
        if self.joining { 0 } else { rev }
    }
}

/// Hold one entry as the view shows it. A call joins its group. An item
/// kept in a file is held as its last page, and a page of it that is
/// already held stays where it is when the item has only grown.
#[expect(
    clippy::disallowed_types,
    reason = "the bounded view and the few pages of one item that are held"
)]
pub(super) fn put(
    messages: &mut BTreeMap<u64, Message>,
    fold: activity::Folds,
    parked: (&[u64], &[u64]),
    row: activity::Row,
    file: Option<Source>,
) -> u64 {
    if activity::is_tool(&row.kind) {
        return activity::place(messages, fold, parked, row);
    }
    let activity::Row {
        id,
        observed,
        kind,
        turn,
        key,
        body,
    } = row;
    let old: Vec<u64> = messages.range(id..id + PAGES).map(|(k, _)| *k).collect();
    let mut said = Message::said(observed, kind, key, turn, body);
    let Some(source) = file else {
        for key in old {
            messages.remove(&key);
        }
        messages.insert(id, said);
        return id;
    };
    let count = source.count().min(PAGES);
    for key in old {
        let page = key - id;
        let message = messages.get_mut(&key).unwrap();
        let same = message.file.as_ref().is_some_and(|held| {
            held.source.path == source.path && held.source.item.start == source.item.start
        });
        if same && page < count {
            message.file = Some(Held::new(source.nth(page)));
            message.observed = observed;
            message.cols = 0;
        } else {
            messages.remove(&key);
        }
    }
    let last = id + count - 1;
    if let std::collections::btree_map::Entry::Vacant(free) = messages.entry(last) {
        said.file = Some(Held::new(source.nth(count - 1)));
        free.insert(said);
    }
    last
}

/// An entry read from the file, as a row from the host would give it.
fn shown(row: roost_core::earlier::Row) -> (activity::Row, Option<Source>) {
    let shown = activity::Row {
        id: key(row.id),
        observed: row.observed,
        kind: row.kind,
        turn: row.turn,
        key: row.key,
        body: wire::safe(&row.text),
    };
    (shown, row.source)
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one piece of at most PIECE bytes or one record at a time"
)]
impl View {
    /// Where the pane's reader is held, or `None` when it follows.
    fn held_at(&self) -> Option<(u64, usize)> {
        match &self.reply {
            Some(reply) => reply.editor.anchor,
            None => self.drafts.get(&self.slot).and_then(|d| d.anchor),
        }
    }

    /// The host has said where its window starts and how much of the file
    /// is written. Bring what is held into line before its rows are taken.
    pub(super) fn settle(&mut self, first: u64, file: Option<Earlier>, changed: u64, had: bool) {
        let was = self.reach.file.as_ref().map_or(0, |f| f.len);
        let now = file.as_ref().map_or(0, |f| f.len);
        let reading = self.held_at().is_some();
        if self.reach.joining {
            // The window follows the pieces only if they reach the end of
            // the file as it is now. Otherwise there is more to read first.
            let end = self.reach.pieces.back().map_or(0, |piece| piece.at.end);
            self.reach.joining = false;
            self.reach.away = end != now;
        } else if !self.reach.away && had && first > self.reach.first {
            if reading && now > was {
                // What left the window is in the file and stays held.
                match self.reach.pieces.back_mut() {
                    Some(back) if back.at.end - back.at.start < PIECE as u64 => back.at.end = now,
                    _ => self.reach.pieces.push_back(Piece {
                        at: was..now,
                        from: self.reach.first,
                    }),
                }
            } else if !reading || self.reach.pieces.is_empty() {
                self.release(first);
            }
        }
        self.reach.stale |= changed != self.reach.changed && !self.reach.pieces.is_empty();
        (self.reach.file, self.reach.changed, self.reach.first) = (file, changed, first);
    }

    /// Let go of everything before `first`. A group of calls that loses
    /// its first calls carries on under the first that remains.
    fn release(&mut self, first: u64) {
        while let Some(moved) = activity::evict(&mut self.messages, first) {
            self.follow(moved);
        }
        self.selection.retain_from(first);
        while self.reach.pieces.front().is_some_and(|p| p.from < first) {
            self.reach.pieces.pop_front();
        }
    }

    /// Let go of everything from `from` on. A group of calls that reaches
    /// past it keeps the calls before it.
    fn cut(&mut self, from: u64) {
        self.messages.split_off(&from);
        if let Some(mut last) = self.messages.last_entry() {
            let group = last.get_mut();
            if group.calls.last().is_some_and(|call| call.id >= from) {
                group.calls.retain(|call| call.id < from);
                group.focus = group.focus.filter(|id| *id < from);
                group.cols = 0;
            }
        }
        self.selected = self.selected.filter(|key| *key < from);
    }

    /// One group of calls was read in two parts, which have met at the
    /// message `later`. Make them one group again under the first part's
    /// heading, open or closed as the part the reader had was. Whatever
    /// pointed at that part follows it.
    fn mend(&mut self, later: u64) {
        let Some((&group, first)) = self.messages.range(..later).next_back() else {
            return;
        };
        if !self
            .messages
            .get(&later)
            .is_some_and(|part| first.continues(part))
        {
            return;
        }
        let mut part = self.messages.remove(&later).unwrap();
        let head = part.calls[0].id;
        let whole = self.messages.get_mut(&group).unwrap();
        if let [only] = &mut part.calls[..] {
            // A call shown alone is its group. Among others it has a row
            // of its own, open if it was, and chosen if its group was.
            only.open = !part.folded;
            whole.folded = false;
            whole.focus = (self.selected == Some(later)).then_some(head);
        } else {
            whole.folded = part.folded;
            whole.focus = part.focus;
        }
        whole.calls.append(&mut part.calls);
        whole.cols = 0;
        let above = self.row(group, Some(head)).saturating_sub(1);
        let moved = |id: &mut u64| {
            if *id == later {
                *id = group;
            }
        };
        self.selected.iter_mut().for_each(moved);
        if let Some((id, _)) = &mut self.keep {
            moved(id);
        }
        if let Some(draft) = self.drafts.get_mut(&self.slot)
            && let Some((id, row)) = &mut draft.anchor
            && *id == later
        {
            (*id, *row) = (group, *row + above);
        }
        self.selection.invalidate(later);
    }

    /// Follow the newest entry again, holding the host's window alone.
    pub(super) fn rejoin(&mut self) {
        self.messages.clear();
        self.reach = Reach {
            file: self.reach.file.take(),
            ..Reach::default()
        };
        self.rev = 0;
        self.refresh = true;
    }

    /// Read the piece before the oldest one held.
    fn before(&mut self) -> io::Result<bool> {
        let Some(file) = self.reach.file.clone() else {
            return Ok(false);
        };
        let end = match self.reach.pieces.front() {
            Some(piece) => piece.at.start,
            None if self.reach.away => return Ok(false),
            None => file.len,
        };
        if end == 0 {
            return Ok(false);
        }
        let piece = file.before(end, PIECE)?;
        let from = piece.rows.first().map(|row| key(row.id));
        let mut held = BTreeMap::new();
        for row in piece.rows {
            let (row, file) = shown(row);
            put(&mut held, self.fold, (&[], &[]), row, file);
        }
        let next = self.messages.first_key_value().map(|(key, _)| *key);
        self.messages.append(&mut held);
        if let Some(next) = next {
            self.mend(next);
        }
        match (from, self.reach.pieces.front_mut()) {
            // Every record in it was replaced. The next piece starts there.
            (None, Some(front)) => front.at.start = piece.at.start,
            _ => self.reach.pieces.push_front(Piece {
                at: piece.at,
                from: from.unwrap_or(self.reach.first),
            }),
        }
        Ok(true)
    }

    /// Read the piece after the newest one held, or from `start` when none
    /// is. Past the end of the file comes the host's window.
    fn after(&mut self, start: Option<u64>) -> io::Result<bool> {
        if !self.reach.away {
            return Ok(false);
        }
        let start = start.or(self.reach.pieces.back().map(|piece| piece.at.end));
        let (Some(file), Some(start)) = (self.reach.file.clone(), start) else {
            return self.join();
        };
        if start >= file.len {
            return self.join();
        }
        self.hold(file.after(start, PIECE)?);
        Ok(true)
    }

    /// Hold a piece that was read from where the newest one held ends.
    fn hold(&mut self, piece: roost_core::earlier::Piece) {
        let from = piece.rows.first().map(|row| key(row.id));
        for row in piece.rows {
            let (row, file) = shown(row);
            put(&mut self.messages, self.fold, (&[], &[]), row, file);
        }
        match (from, self.reach.pieces.back_mut()) {
            (None, Some(back)) => back.at.end = piece.at.end,
            _ => self.reach.pieces.push_back(Piece {
                at: piece.at,
                from: from.unwrap_or(u64::MAX),
            }),
        }
    }

    /// Hold the host's window after the pieces. True when it is held now
    /// or the file has grown, so that there is more of it to read first.
    fn join(&mut self) -> io::Result<bool> {
        let len = self.reach.file.as_ref().map_or(0, |f| f.len);
        self.reach.joining = true;
        self.refresh_view(false)?;
        Ok(!self.reach.away || self.reach.file.as_ref().map_or(0, |f| f.len) > len)
    }

    /// Hold the oldest entries of the conversation and nothing else.
    fn oldest(&mut self) -> io::Result<()> {
        if self.reach.file.is_none() || self.reach.pieces.front().is_some_and(|p| p.at.start == 0) {
            return Ok(());
        }
        self.around(0)
    }

    /// Hold the piece of the file that starts at `at` and nothing else.
    /// What is held stays as it is when the piece cannot be read.
    pub(super) fn around(&mut self, at: u64) -> io::Result<()> {
        let Some(file) = self.reach.file.clone().filter(|file| at < file.len) else {
            return Ok(());
        };
        let piece = file.after(at, PIECE)?;
        self.messages.clear();
        self.reach.pieces.clear();
        self.reach.away = true;
        self.reach.stale = false;
        self.selected = None;
        self.selection = Default::default();
        self.hold(piece);
        Ok(())
    }

    /// A record in a held piece no longer stands. Read the pieces again.
    fn reread(&mut self) -> io::Result<()> {
        let (Some(front), Some(back)) = (self.reach.pieces.front(), self.reach.pieces.back())
        else {
            return Ok(());
        };
        let (start, end) = (front.at.start, back.at.end);
        let Some(file) = self.reach.file.clone() else {
            return Ok(());
        };
        // Everything is read before anything held is let go, so a file
        // that cannot be read leaves the view as it was.
        let mut fresh = BTreeMap::new();
        let (mut at, mut from) = (start, None);
        while at < end.min(file.len) {
            let piece = file.after(at, PIECE)?;
            from = from.or(piece.rows.first().map(|row| key(row.id)));
            for row in piece.rows {
                let (row, file) = shown(row);
                put(&mut fresh, self.fold, (&[], &[]), row, file);
            }
            at = piece.at.end;
        }
        // The window stays as it is, after the pieces.
        if self.reach.away {
            self.messages.clear();
        } else {
            self.release(self.reach.first);
        }
        self.reach.pieces.clear();
        self.reach.pieces.push_back(Piece {
            at: start..at,
            from: from.unwrap_or(if self.reach.away {
                u64::MAX
            } else {
                self.reach.first
            }),
        });
        let next = self.messages.first_key_value().map(|(key, _)| *key);
        fresh.append(&mut self.messages);
        self.messages = fresh;
        if let Some(next) = next {
            self.mend(next);
        }
        Ok(())
    }

    /// Keep about `NEAR` bytes of the file around the last frame, and let
    /// the window go once a whole piece lies between it and the screen.
    fn trim(&mut self, reading: bool) {
        let Some((first, last)) = self.reach.shown else {
            return;
        };
        if !reading && !self.reach.away {
            if !self.reach.pieces.is_empty() {
                self.release(self.reach.first);
            }
            return;
        }
        if !self.reach.away
            && self
                .reach
                .pieces
                .back()
                .is_some_and(|back| last < back.from)
        {
            self.cut(self.reach.first);
            self.reach.away = true;
        }
        loop {
            let pieces = &self.reach.pieces;
            let held: u64 = pieces.iter().map(|p| p.at.end - p.at.start).sum();
            let count = pieces.len();
            if held <= NEAR || count < 3 {
                break;
            }
            if pieces[2].from <= first {
                // Two whole pieces lie above the screen. The older goes.
                self.reach.pieces.pop_front();
                let from = self.reach.pieces[0].from;
                self.release(from);
            } else if self.reach.away && pieces[count - 2].from > last {
                let back = self.reach.pieces.pop_back().unwrap();
                self.cut(back.from);
            } else {
                break;
            }
        }
    }

    /// Before a frame is laid out, hold what it will show: read the file
    /// where the walk from the reading position runs out of held entries.
    pub(super) fn reach(&mut self, w: usize, h: usize) {
        if let Err(error) = self.reach_for(w, h) {
            // A host that is still there has its window to go back to.
            // Without one, what is held is all there is, and it stays.
            if !self.closed {
                self.rejoin();
                if let Some(draft) = self.drafts.get_mut(&self.slot) {
                    draft.anchor = None;
                }
                if let Some(reply) = &mut self.reply {
                    reply.editor.anchor = None;
                }
            }
            self.notice = format!("Earlier entries cannot be read · {error}");
        }
    }

    fn reach_for(&mut self, w: usize, h: usize) -> io::Result<()> {
        let held = self.held_at();
        if held.is_none() && self.reach.away && !self.closed {
            // Following means the newest entry, which is in the window.
            self.rejoin();
            return self.refresh_view(false);
        }
        self.trim(held.is_some());
        if std::mem::take(&mut self.reach.stale) {
            self.reread()?;
        }
        if self.scroll == i64::MIN {
            self.oldest()?;
        }
        for _ in 0..64 {
            if self.messages.is_empty() {
                if self.reach.away && self.after(None)? {
                    continue;
                }
                break;
            }
            let cols = w.saturating_sub(2);
            let mut page = window::Page::new(&mut self.messages, cols, self.rich, &mut self.trace);
            page.locate(held, self.scroll, h.max(1));
            let (start, end) = (page.start, page.end);
            if !((start && self.before()?) || (end && self.after(None)?)) {
                break;
            }
        }
        Ok(())
    }

    /// The newest entry among the earlier ones that `turn` and `item`
    /// name, held at the start of what this view holds. False when there
    /// is none.
    pub(super) fn find_earlier(&mut self, turn: &str, item: &str) -> bool {
        let Some(file) = self.reach.file.clone() else {
            return false;
        };
        let found = file.find(file.len, |row| row.turn == turn && row.key == item);
        let Ok(Some(row)) = found else {
            return false;
        };
        if self.around(row.at.start).is_err() {
            return false;
        }
        if let Some(draft) = self.drafts.get_mut(&self.slot) {
            draft.anchor = Some((key(row.id), 0));
        }
        true
    }
}
