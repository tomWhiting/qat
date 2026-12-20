//! The provider owns the actual conversation. Each slot keeps a bounded
//! recent presentation and monotonic local item IDs for detached views.
//! What leaves that window is dropped when the provider can send it again
//! and written to [`crate::earlier`] when it cannot.
use crate::data::catalog::{Choices, Kind, Listing};
use crate::source::Source;
#[expect(
    clippy::disallowed_types,
    reason = "dequeue history on the 512-item or 256 KiB limit"
)]
use std::collections::VecDeque;
use std::fmt::Write;

pub(crate) const ITEM: usize = 32 * 1024;
pub const ITEM_CLIPPED: &str = "\n… [item clipped]";
/// The first line of a text item that is still streaming and has passed
/// the item limit. The newest text follows it.
pub const STREAMING: &str = "… [still streaming · only the newest text is held]\n";
pub(crate) const HISTORY: usize = 256 * 1024;
/// Rows of one export page before the host lock is released.
/// About how many bytes of rows one export page holds. A row whose text is
/// in a file ends its page and is read by whoever writes the page.
const EXPORT: usize = 32 * 1024;
pub const DEFAULT_CODEX: &str = "cdx";
pub const PROMPT: usize = 128 * 1024;
pub const SLOTS: usize = 128;
pub const CONTROL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(12);
pub const CONTROL_LIMIT: usize = 1 << 20;
/// A backend may write to its own history before it answers.
pub const REFERENCE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// One displayed message, named the way its backend named it. The text lets
/// the backend refuse when its record differs from what the view showed.
pub struct Selected<'a> {
    pub run: &'a str,
    pub id: &'a str,
    pub bytes: Option<std::ops::Range<usize>>,
    /// `None` for an item kept in a file: the backend's recording is the
    /// text, and there is nothing here to compare it with.
    pub text: Option<&'a str>,
}

/// A request about what a backend keeps: an action, its argument as typed
/// and, for a selection made in a view, the items it names. The backend owns
/// the history and decides what each action means.
pub struct Reference<'a> {
    pub action: &'a str,
    pub argument: &'a str,
    /// Run of the newest prompt on display, for an action with no selection.
    pub latest: Option<&'a str>,
    pub selection: &'a [Selected<'a>],
}

pub enum Action<'a> {
    Send(&'a str),
    Skill {
        name: &'a str,
        text: &'a str,
    },
    Resume(&'a str),
    Fork {
        parent: usize,
        turn: &'a str,
        before: bool,
    },
    Interrupt,
    Answer(&'a str),
}
#[expect(clippy::disallowed_types, reason = "one 30-row listing per caller")]
pub type Recent = std::sync::mpsc::SyncSender<Result<String, String>>;
#[expect(
    clippy::disallowed_types,
    reason = "transfer owned provider errors across the reader boundary"
)]
pub trait Provider: Send {
    /// Optional asynchronous preparation of a newly allocated blank slot.
    /// The caller must always be able to send without waiting for this.
    fn prepare(&mut self, _slot: usize) {}
    fn tasks(&mut self, _: &Room, _: usize, _: Recent) -> Result<(), String> {
        Err("provider does not report background tasks".into())
    }
    /// Ask the backend to act on a reference it keeps. The reply is text for
    /// the requesting view alone. A backend without a history of its own
    /// leaves this refusal in place.
    fn reference(
        &mut self,
        _room: &Room,
        _slot: usize,
        _request: Reference<'_>,
        _reply: Recent,
    ) -> Result<(), String> {
        Err("this backend does not offer Touchstone actions".into())
    }
    /// A native request has a private response channel, separate from chat history.
    fn control(
        &mut self,
        _room: &Room,
        _slot: usize,
        _method: &str,
        _params: &str,
        _reply: Recent,
    ) -> Result<(), String> {
        Err("provider has no native control interface".into())
    }
    /// Apply to an existing conversation without answering pending requests.
    /// Reply with confirmed fields only. A provider can also publish settings
    /// asynchronously in its ordinary event stream.
    fn configure(
        &mut self,
        _room: &Room,
        _slot: usize,
        _setting: &str,
        _value: &str,
        _reply: Recent,
    ) -> Result<(), String> {
        Err("provider does not support changing live settings".into())
    }
    /// Optional additional restrictions from providers whose policy discovery
    /// is independent of model discovery.
    fn policies(&mut self, _room: &Room, reply: Listing) -> Result<(), String> {
        let _ = reply.send(Ok(Choices::default()));
        Ok(())
    }
    fn discover(&mut self, _: &Room, _: usize, _: Kind, reply: Listing) -> Result<(), String> {
        let _ = reply.send(Ok(Choices::default()));
        Ok(())
    }
    #[expect(
        clippy::disallowed_macros,
        clippy::disallowed_methods,
        reason = "one short cursor per page or one short error"
    )]
    fn page(
        &mut self,
        room: &Room,
        cursor: &str,
        reply: crate::data::PageSender,
    ) -> Result<(), String> {
        // Newest first, a bounded page at a time. Text kept in a file is
        // read here and never held, so an export of any size streams. The
        // cursor `ID:N` resumes at the entry `ID` with `N` of its rows
        // sent. `@END:N` resumes at the earlier entry whose record ends at
        // `END`. An entry named by `ID` that has left the window since is
        // found among the earlier ones by the same ID.
        let (place, sent) = cursor.split_once(':').unwrap_or(("", "0"));
        let sent = sent.parse::<u64>().unwrap_or(0);
        let before = place.parse::<u64>().unwrap_or(u64::MAX);
        let from = place
            .strip_prefix('@')
            .and_then(|end| end.parse::<u64>().ok());
        // One allocation for the page, made at its usual full size, so
        // that filling it leaves no smaller copies behind.
        let mut page = crate::data::Page {
            rows: String::with_capacity(EXPORT + EXPORT / 4),
            next: String::new(),
            last: None,
        };
        if from.is_none() {
            for m in room.entries.iter().rev() {
                if m.id > before || m.gone {
                    continue;
                }
                let unit = Unit {
                    thread: &room.thread,
                    turn: &m.turn,
                    key: &m.key,
                    kind: m.kind,
                    text: &m.body,
                    source: m.source.as_ref(),
                };
                let done = if m.id == before { sent } else { 0 };
                if let Some(n) = unit.rows(&mut page, done) {
                    page.next = format!("{}:{n}", m.id);
                    let _ = reply.send(Ok(page));
                    return Ok(());
                }
            }
        }
        if let Some(earlier) = room.earlier() {
            // Each record is turned into its rows where it lies in the
            // block that was read, so no entry of the file is held.
            let mut end = from.unwrap_or(earlier.len);
            while end > 0 && page.next.is_empty() {
                let walked = earlier.back(end, crate::earlier::PIECE, |row| {
                    if row.id > before {
                        return Ok(true);
                    }
                    let (text, source) = (row.text(), row.source()?);
                    let unit = Unit {
                        thread: &room.thread,
                        turn: row.turn,
                        key: row.key,
                        kind: row.kind,
                        text: &text,
                        source: source.as_ref(),
                    };
                    let resumed = from == Some(row.at.end) || row.id == before;
                    if let Some(n) = unit.rows(&mut page, if resumed { sent } else { 0 }) {
                        page.next = format!("@{}:{n}", row.at.end);
                    }
                    Ok(page.next.is_empty())
                });
                end = walked.map_err(|error| error.to_string())?;
            }
        }
        let _ = reply.send(Ok(page));
        Ok(())
    }
    fn recent(&mut self, _: crate::data::sessions::Query<'_>, _: Recent) -> Result<(), String> {
        Err("no saved conversations on this provider".into())
    }
    fn capabilities(&self) -> &str {
        "send interrupt"
    }
    fn key(&self) -> &str {
        "demo"
    }
    fn shutdown(&mut self) {}

    fn act(&mut self, rooms: &mut [Room], slot: usize, action: Action<'_>) -> Result<(), String>;
    // None means no visible change. A change restricted to one transcript
    // does not wake terminals watching other conversations.
    fn event(&mut self, rooms: &mut [Room], line: &str) -> Result<Change, String>;
}

pub enum Change {
    None,
    All,
    Slot(usize),
}

/// One entry as an export gives it: the pages of text kept in a file, last
/// first, then the entry's own row.
struct Unit<'a> {
    thread: &'a str,
    turn: &'a str,
    key: &'a str,
    kind: &'a str,
    text: &'a str,
    source: Option<&'a Source>,
}

impl Unit<'_> {
    /// Append the rows from number `done` on. A page that is full first
    /// returns how many rows of this entry are sent. A row of text kept in
    /// a file is only opened. It ends the page, and its text is read when
    /// the page is written.
    fn rows(&self, page: &mut crate::data::Page, done: u64) -> Option<u64> {
        let out = &mut page.rows;
        let output = crate::data::activity::kind(self.kind)
            .then(|| crate::data::activity::kept(self.text))
            .flatten();
        let whole = self.source.or(output.as_ref());
        // An item kept in a file is its pages. A call is its output's
        // pages and then its record.
        let pages = whole.map_or(0, |source| source.count());
        let rows = if self.source.is_some() {
            pages
        } else {
            pages + 1
        };
        for unit in done..rows {
            if out.len() >= EXPORT {
                return Some(unit);
            }
            if let Some(whole) = whole.filter(|_| unit < pages) {
                crate::data::open(out, self.thread, self.turn, self.key, self.kind);
                page.last = Some(whole.nth(pages - 1 - unit));
                return Some(unit + 1);
            } else {
                // The pages above are the whole output. The record's own
                // copy of its head would be found a second time.
                let head = output
                    .as_ref()
                    .and_then(|_| crate::data::activity::Record::parse(self.text))
                    .map_or(0, |record| record.output().len());
                let text = &self.text[..self.text.len() - head];
                crate::data::row(out, self.thread, self.turn, self.key, self.kind, text);
            }
        }
        None
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "one provider key, 128 KiB prompt or 32 KiB display item plus clipping marker"
)]
pub struct Entry {
    pub id: u64,
    pub observed: u64,
    rev: u64,
    pub key: String,
    pub turn: String,
    pub kind: &'static str,
    pub body: String,
    pub clipped: bool,
    /// The text is in a file and `body` is empty. One entry stands for
    /// the whole item. Whoever reads it numbers its pages.
    pub source: Option<Source>,
    /// Withdrawn by its backend. Kept so a view that showed it hears.
    pub gone: bool,
}
#[expect(
    clippy::disallowed_types,
    reason = "append at most the history limit of text to the caller's reply"
)]
impl Entry {
    /// Append the text for a reader that cannot follow a file itself: the
    /// last `take` bytes of an item kept in a file, under a line that says
    /// how much precedes them. With nothing to take the item is only
    /// stated. What is read goes to `out` and no other copy is made.
    pub fn write(&self, out: &mut String, take: u64) {
        let Some(source) = &self.source else {
            return out.push_str(&self.body);
        };
        let len = source.len();
        if take == 0 && len > 0 {
            let _ = write!(out, "[{len} bytes kept in {}]", source.path);
            return;
        }
        let tail = source.tail(take);
        match tail.read_within(take.saturating_add(crate::source::LOOK)) {
            Ok(read) => {
                if read.offset != 0 {
                    let _ = writeln!(
                        out,
                        "[the first {} bytes are kept in {}]",
                        read.offset, source.path
                    );
                }
                out.push_str(&read.text);
            }
            Err(error) => out.push_str(&source.notice(&error)),
        }
    }
}
#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "bounded identifiers, two 128 KiB listings, 128 KiB queue and 256 KiB history"
)]
pub struct Room {
    pub thread: String,
    pub turn: String,
    /// A subscription is independent of turns and never holds up shutdown.
    pub observer: Option<String>,
    pub title: String,
    pub agent: String,
    pub usage: String,
    pub model: String,
    /// Exact provider ID when the selectable model is an alias.
    pub resolved: String,
    /// Last provider report. An empty value means unknown.
    pub effort: String,
    pub permission: String,
    pub sandbox: String,
    pub profile: String,
    /// A requested value must not masquerade as a confirmed one.
    pub selected: Option<String>,
    pub next_effort: Option<String>,
    pub next_permission: Option<String>,
    pub configuring: bool,
    pub settings_revision: u64,
    pub cwd: String,
    pub skills: Choices,
    pub models: Choices,
    pub generation: u64,
    pub catalog_request: u64,
    pub queue: VecDeque<String>,
    pub dispatching: bool,
    pub paused: bool,
    pub pending: bool,
    pub question: Option<u64>,
    pub failed: bool,
    pub background_hold: bool,
    /// A provider-initiated turn can overlap a foreground prompt.
    pub follow_up: Option<String>,
    pub entries: VecDeque<Entry>,
    /// The turn of the newest prompt entered here. It outlives the entry,
    /// which a long turn can push out of `entries`. A room serves one
    /// conversation for its whole life, so nothing clears it.
    pub prompted: String,
    pub rev: u64,
    pub dropped: bool,
    /// The backend cannot give this history again, so an entry that leaves
    /// the window is written to `earlier` and not dropped. A provider that
    /// pages older history from its own store leaves this unset.
    pub whole: bool,
    /// Where entries that leave the window go. The host that makes the
    /// room says where. Without it a whole room keeps every entry here.
    pub earlier: Option<crate::earlier::Log>,
    /// The turns that have entries and have not ended, each as a hash. An
    /// entry of one can still change after it has left the window. `earlier`
    /// finds it then and it comes back, so one item never has two versions.
    running: Vec<u64>,
    /// The calls that left the window unanswered: the hash of each one's
    /// turn and where its record is. They come back to be marked when the
    /// turn ends.
    waiting: Vec<(u64, u64)>,
    /// The revision at which an entry last left for `earlier`.
    left: u64,
    /// How many withdrawn entries have left the window.
    withdrawn: u64,
    pub(crate) bytes: usize,
}

fn name(turn: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    turn.hash(&mut hasher);
    hasher.finish()
}

/// The kind of an entry read back from a file, as one of the fixed names.
fn fixed(kind: &str) -> &'static str {
    const KINDS: [&str; 10] = [
        "you", "agent", "command", "files", "plan", "tool", "web", "system", "error", "request",
    ];
    KINDS
        .iter()
        .find(|k| **k == kind)
        .copied()
        .unwrap_or("agent")
}
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "bounded history storage and an incremental socket reply"
)]
impl Room {
    pub fn model(&self) -> &str {
        self.selected.as_deref().unwrap_or(&self.model)
    }
    pub fn queued(&self) -> usize {
        self.queue
            .len()
            .saturating_sub(usize::from(self.dispatching))
    }
    pub fn pause(&mut self) {
        if !self.queue.is_empty() {
            self.paused = true;
        }
    }
    pub fn status(&self) -> &'static str {
        if let Some(run) = &self.observer {
            if run.is_empty() { "ended" } else { "following" }
        } else if self.question.is_some() {
            "input"
        } else if self.pending {
            "sending"
        } else if !self.turn.is_empty() {
            "working"
        } else if self.paused {
            "paused"
        } else if self.failed {
            "error"
        } else if self.background_hold || self.follow_up.is_some() {
            "background"
        } else if self.thread.is_empty() {
            "draft"
        } else {
            "ready"
        }
    }
    pub fn busy(&self) -> bool {
        self.configuring || self.pending || !self.turn.is_empty() || self.question.is_some()
    }
    pub fn note(&mut self, kind: &'static str, body: &str) {
        self.put("", kind, body, false);
    }
    pub fn error(&mut self, body: &str) {
        self.pause();
        self.failed = true;
        self.note("error", body)
    }
    pub fn put(&mut self, key: &str, kind: &'static str, body: &str, append: bool) {
        self.put_at("", key, kind, body, append);
    }
    pub fn put_at(&mut self, turn: &str, key: &str, kind: &'static str, body: &str, append: bool) {
        self.record_at(turn, key, kind, body, append, None)
    }
    pub fn record_at(
        &mut self,
        turn: &str,
        key: &str,
        kind: &'static str,
        body: &str,
        append: bool,
        at: Option<u64>,
    ) {
        if key.len() > 256 || turn.len() > 256 {
            return;
        }
        let found = self.find(turn, key);
        if let Some(i) = found
            && append
            && self.entries[i].clipped
        {
            return;
        }
        let i = found.unwrap_or_else(|| self.entry(turn, key, kind));
        self.store(i, kind, body, append, at, false);
    }
    /// The entry held under this turn and key. One that left the window
    /// while its turn could still change it is brought back as the newest
    /// entry, and its record among the earlier entries is passed over from
    /// then on.
    pub(crate) fn find(&mut self, turn: &str, key: &str) -> Option<usize> {
        if key.is_empty() {
            return None;
        }
        let held = self
            .entries
            .iter()
            .rposition(|m| m.key == key && m.turn == turn);
        if held.is_some() || !self.running.contains(&name(turn)) {
            return held;
        }
        let row = self.earlier.as_ref()?.changing(turn, key).ok()??;
        self.restore(row)
    }
    /// Bring back an entry from its record, which is passed over from now.
    fn restore(&mut self, row: crate::earlier::Row) -> Option<usize> {
        self.earlier.as_mut()?.replace(row.at.start).ok()?;
        self.waiting.retain(|(_, at)| *at != row.at.start);
        let i = self.entry(&row.turn, &row.key, fixed(&row.kind));
        let m = &mut self.entries[i];
        (m.observed, m.source, m.clipped) = (row.observed, row.source, row.clipped);
        self.bytes += row.text.len();
        m.body = row.text;
        self.left = self.rev + 1;
        Some(i)
    }
    /// The entries that have left the window, for a reader to follow.
    pub fn earlier(&self) -> Option<crate::earlier::Earlier> {
        let log = self.earlier.as_ref()?;
        Some(log.earlier()).filter(|earlier| !earlier.is_empty())
    }
    /// How many entries that have left the window no longer stand: a
    /// later entry replaced them, or they were withdrawn and written
    /// nowhere. A reader that holds earlier entries reads them again when
    /// this changes.
    pub fn replaced(&self) -> u64 {
        self.earlier.as_ref().map_or(0, |log| log.replaced()) + self.withdrawn
    }
    /// One line for a reader that is sent the window alone.
    #[expect(clippy::disallowed_macros, reason = "one short statement")]
    pub fn earlier_line(&self) -> Option<String> {
        let count = self.earlier.as_ref().map_or(0, |log| log.count());
        (count > 0).then(|| {
            format!(
                "[{count} earlier {} not shown here · the terminal view and the export reach {}]",
                if count == 1 {
                    "entry is"
                } else {
                    "entries are"
                },
                if count == 1 { "it" } else { "them" }
            )
        })
    }
    /// A turn has ended, or with `None` every turn. Its calls that left
    /// the window unanswered come back to be marked, and after that nothing
    /// of it can change.
    pub(crate) fn finished(&mut self, turn: Option<&str>) {
        let turn = turn.map(name);
        let ended = |hash: u64| turn.is_none_or(|turn| turn == hash);
        let mut n = 0;
        while n < self.waiting.len() {
            let (hash, at) = self.waiting[n];
            if !ended(hash) {
                n += 1;
                continue;
            }
            self.waiting.swap_remove(n);
            // A call that was answered since has been replaced already.
            let row = self.earlier.as_ref().map(|log| log.earlier().row(at));
            if let Some(Ok(Some(row))) = row {
                self.restore(row);
            }
        }
        self.running.retain(|hash| !ended(*hash));
        if self.running.is_empty()
            && let Some(log) = &mut self.earlier
        {
            log.settled();
        }
    }
    pub(crate) fn entry(&mut self, turn: &str, key: &str, kind: &'static str) -> usize {
        if kind == "you" && !turn.is_empty() {
            turn.clone_into(&mut self.prompted);
        }
        self.entries.push_back(Entry {
            id: self.rev + 1,
            observed: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            rev: self.rev + 1,
            key: key.to_string(),
            turn: turn.into(),
            kind,
            body: String::new(),
            clipped: false,
            source: None,
            gone: false,
        });
        if self.whole && self.earlier.is_some() && !key.is_empty() {
            let turn = name(turn);
            if !self.running.contains(&turn) {
                self.running.push(turn);
            }
        }
        self.entries.len() - 1
    }
    /// Record an item whose text a backend keeps in a file. The path must
    /// name a regular file that holds the range, which is asked once.
    /// Nothing is opened or read, and the item is one entry whatever its
    /// length. It takes the place of anything held under the same
    /// identity, where that was.
    pub fn file_at(
        &mut self,
        turn: &str,
        key: &str,
        kind: &'static str,
        path: &str,
        item: std::ops::Range<u64>,
        at: Option<u64>,
    ) -> bool {
        if key.is_empty()
            || key.len() > 256
            || turn.len() > 256
            || crate::source::holds(path, item.start, item.end).is_err()
        {
            return false;
        }
        // Positions are only ever sent by a backend that records.
        self.whole = true;
        let i = self
            .find(turn, key)
            .unwrap_or_else(|| self.entry(turn, key, kind));
        self.rev += 1;
        let m = &mut self.entries[i];
        self.bytes -= m.body.len();
        m.body = String::new();
        (m.kind, m.rev, m.clipped, m.gone) = (kind, self.rev, false, false);
        if let Some(seconds) = at {
            m.observed = seconds;
        }
        m.source = Some(Source {
            path: path.into(),
            page: item.clone(),
            item,
        });
        self.evict();
        true
    }
    /// Hold the window to its limits. The oldest entry is dropped when its
    /// provider can send it again. Otherwise it is written among the
    /// earlier entries, and stays here if that cannot be done. A withdrawn
    /// entry leaves in its turn and is written nowhere.
    fn evict(&mut self) {
        while self.entries.len() > 512 || self.bytes > HISTORY {
            let m = &self.entries[0];
            if !self.whole {
                self.dropped = true;
            } else if !m.gone {
                let Some(log) = &mut self.earlier else { return };
                // An entry whose turn still runs can change, so its record
                // must be found again.
                let turn = name(&m.turn);
                let changing = !m.key.is_empty() && self.running.contains(&turn);
                if changing && log.expect(&m.turn, &m.key).is_err() {
                    return;
                }
                let Ok(at) = log.append(
                    m.observed,
                    m.id,
                    m.kind,
                    &m.turn,
                    &m.key,
                    &m.body,
                    m.clipped,
                    m.source.as_ref(),
                ) else {
                    return;
                };
                if changing && crate::data::activity::waiting(m) {
                    self.waiting.push((turn, at));
                }
                self.left = self.rev;
            } else {
                self.withdrawn += 1;
            }
            let old = self.entries.pop_front().unwrap();
            self.bytes -= old.body.len();
        }
    }
    /// How much of each item kept in a file a reader without file access
    /// is sent as text: the newest bytes within the history limit. Entries
    /// after the first value are sent whole, that entry is sent the second
    /// value of bytes, and those before it are only stated.
    pub fn inline(&self) -> (u64, u64) {
        let mut room = HISTORY as u64;
        for m in self.entries.iter().rev() {
            if let Some(source) = &m.source {
                if source.len() >= room {
                    return (m.id, room);
                }
                room -= source.len();
            }
        }
        (0, 0)
    }
    /// `record` is true only for a body composed by [`Room::activity`].
    pub(crate) fn store(
        &mut self,
        i: usize,
        kind: &'static str,
        body: &str,
        append: bool,
        at: Option<u64>,
        record: bool,
    ) {
        self.rev += 1;
        let msg = &mut self.entries[i];
        // Text takes the place of a file that held this item.
        msg.source = None;
        let limit = if kind == "you" { PROMPT } else { ITEM };
        self.bytes -= msg.body.len();
        if let Some(seconds) = at {
            msg.observed = seconds;
        }
        msg.kind = kind;
        msg.rev = self.rev;
        if !append {
            if msg.body.capacity() > 2 * body.len().clamp(128, limit) {
                msg.body = String::new();
            } else {
                msg.body.clear();
            }
            msg.clipped = false;
        }
        let before = msg.body.len();
        // A call record arrives within the limit and states its own cut.
        let limit = if record { usize::MAX } else { limit };
        if append && !crate::data::activity::kind(kind) && before + body.len() > limit {
            // Text that is still streaming stays within the limit by giving
            // up its oldest text, so the newest keeps arriving. One line at
            // the top says so until the complete item replaces it.
            let room = limit - STREAMING.len();
            let new = &body[body.ceil_char_boundary(body.len() - body.len().min(room))..];
            let head = if msg.body.starts_with(STREAMING) {
                STREAMING.len()
            } else {
                0
            };
            let keep = (before - head).min(room - new.len());
            let mut cut = msg.body.ceil_char_boundary(before - keep);
            // Start the kept text at a line when one begins nearby.
            if cut > head && cut < before && msg.body.as_bytes()[cut - 1] != b'\n' {
                let ahead = &msg.body.as_bytes()[cut..before.min(cut + 512)];
                if let Some(line) = ahead.iter().position(|b| *b == b'\n') {
                    cut += line + 1;
                }
            }
            msg.body.replace_range(..cut, STREAMING);
            msg.body.push_str(new);
        } else {
            let n = body.floor_char_boundary(body.len().min(limit.saturating_sub(before)));
            msg.body.push_str(&body[..n]);
            if n < body.len() {
                msg.body.push_str(ITEM_CLIPPED);
                msg.clipped = true
            } else if record {
                msg.clipped = body.ends_with(ITEM_CLIPPED);
            }
        }
        // Text from elsewhere must not read as a call record. Only a tab
        // that this write placed is replaced, so output appended to a real
        // record leaves its header alone. Both bytes are one wide.
        if !record
            && crate::data::activity::kind(kind)
            && let Some(at) = msg.body.find('\n')
            && at + 1 >= before
            && msg.body.as_bytes().get(at + 1) == Some(&b'\t')
        {
            msg.body.replace_range(at + 1..at + 2, " ");
        }
        self.bytes += msg.body.len();
        // An agent item replaced by nothing was withdrawn, such as a
        // preview that the final answer supersedes. It is not an empty row.
        msg.gone = msg.kind == "agent" && msg.body.is_empty();
        self.evict();
    }
    /// Rows changed after `since`. A view that reads files itself asks for
    /// `files` and is sent where each item is. Any other reader is sent
    /// text: the newest bytes within the history limit and a statement for
    /// the rest, under one line that counts the earlier entries.
    pub fn emit(&self, out: &mut String, since: u64, timed: bool, files: bool) {
        let (edge, part) = if files { (0, 0) } else { self.inline() };
        if !files
            && self.left > since
            && let Some(line) = self.earlier_line()
        {
            let before = self.entries.front().map_or(1, |m| m.id) - 1;
            if timed {
                out.push_str("0\t");
            }
            let _ = write!(out, "{before}\tsystem\t\t\t{line}\0");
        }
        for m in &self.entries {
            // A reader starting from nothing never showed a withdrawn item.
            if m.rev > since && !(m.gone && since == 0) {
                if timed {
                    let _ = write!(out, "{}\t", m.observed);
                }
                let _ = write!(
                    out,
                    "{}\t{}\t{}\t{}\t",
                    m.id,
                    m.kind,
                    crate::wire::token(&m.turn),
                    crate::wire::token(&m.key),
                );
                let take = match m.id.cmp(&edge) {
                    std::cmp::Ordering::Greater => u64::MAX,
                    std::cmp::Ordering::Equal => part,
                    std::cmp::Ordering::Less => 0,
                };
                match &m.source {
                    Some(source) if files => source.encode(out),
                    Some(_) => m.write(out, take),
                    None if m.gone && files => out.push_str(crate::source::GONE),
                    None => out.push_str(&crate::wire::safe(&m.body)),
                }
                out.push('\0');
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[expect(
        clippy::disallowed_types,
        reason = "oversized item and captured view frame in a bounded test"
    )]
    fn clip_then_replace_and_evict() {
        let mut r = Room::default();
        let text = "€".repeat(ITEM / 3 + 1);
        r.put("a", "agent", &text, false);
        assert!(r.entries[0].body.ends_with("[item clipped]"));
        let rev = r.rev;
        r.put("a", "agent", "more", true);
        assert_eq!(r.rev, rev);
        r.put("a", "agent", "done", false);
        assert_eq!(r.entries.len(), 1);
        assert_eq!(r.bytes, 4);
        assert!(r.entries[0].body.capacity() <= 256);
        let mut out = String::new();
        r.emit(&mut out, rev, false, false);
        assert_eq!(out, "1\tagent\t\ta\tdone\0");
        for _ in 0..12 {
            r.note("tool", &text);
        }
        assert!(r.dropped && r.bytes <= HISTORY);
        for _ in 0..520 {
            r.note("agent", "x");
        }
        assert_eq!((r.bytes, r.entries.len()), (512, 512));
    }

    fn rows(r: &Room, since: u64, files: bool) -> Vec<String> {
        let mut out = String::new();
        r.emit(&mut out, since, false, files);
        out.split_terminator('\0').map(String::from).collect()
    }

    /// A file of a given length with no bytes written to it.
    fn sparse(name: &str, len: u64) -> String {
        std::fs::create_dir_all(dir()).unwrap();
        let path = dir().join(name);
        std::fs::File::create(&path).unwrap().set_len(len).unwrap();
        path.into_os_string().into_string().unwrap()
    }

    /// A directory of the running test's own, removed when it passes.
    fn dir() -> std::path::PathBuf {
        let test = std::thread::current()
            .name()
            .unwrap_or("main")
            .replace("::", "-");
        std::env::temp_dir().join(format!("roost-sparse-{}-{test}", std::process::id()))
    }

    fn log(name: &str) -> Option<crate::earlier::Log> {
        std::fs::create_dir_all(dir()).unwrap();
        crate::earlier::Log::at(dir().join(name).to_str().unwrap())
    }

    /// Every row an export gives, newest first, read a page at a time.
    fn export(r: &Room) -> Vec<(String, String)> {
        let mut cursor = String::new();
        let mut rows = Vec::new();
        loop {
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            Reader.page(r, &cursor, tx).unwrap();
            let page = rx.recv().unwrap().unwrap();
            // A page holds its budget of rows and at most one longest row.
            assert!(page.rows.len() < EXPORT + PROMPT + 8 * 1024);
            let mut written = Vec::new();
            page.write(&mut written).unwrap();
            assert!(written.len() >= page.rows.len());
            for row in String::from_utf8(written).unwrap().lines() {
                // The fixtures hold no quote or backslash.
                let id = row.split_once("\"id\":\"").unwrap().1;
                let id = id.split_once("\",\"kind\"").unwrap().0;
                let text = row.split_once("\"text\":\"").unwrap().1;
                let text = text.strip_suffix("\"}").unwrap().replace("\\n", "\n");
                rows.push((id.to_string(), text));
            }
            if page.next.is_empty() {
                return rows;
            }
            assert_ne!(page.next, cursor);
            cursor = page.next;
        }
    }

    /// The file is sparse and four tebibytes long. Recording the item reads
    /// none of it and makes one entry, as a file of forty bytes does.
    #[test]
    fn a_file_item_is_one_entry_whatever_its_length() {
        let mut r = Room::default();
        let size = 4 << 40;
        let (long, short) = (sparse("huge", size + 7), sparse("m", 40));
        let started = std::time::Instant::now();
        assert!(r.file_at("run", "small", "agent", &short, 0..40, None));
        assert!(r.file_at("run", "huge", "agent", &long, 7..size + 7, None));
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
        assert!(r.entries.len() == 2 && r.bytes == 0 && !r.dropped);
        let item = r.entries[1].source.clone().unwrap();
        assert_eq!(
            (item.page.clone(), item.item.clone()),
            (7..size + 7, 7..size + 7)
        );
        // Whoever reads it numbers the pages, and needs no file to do so.
        assert_eq!(item.count(), 1 << 26);
        let last = item.nth(item.count() - 1);
        assert_eq!(last.page, size + 7 - crate::source::PAGE..size + 7);
        assert_eq!((last.index(), item.nth(3).index()), (item.count() - 1, 3));
        assert_eq!(item.nth(u64::MAX).page, size + 7..size + 7);
        // A view that reads files is told where the item is.
        let sent = rows(&r, 0, true);
        assert_eq!(sent.len(), 2);
        let body = sent[1].splitn(5, '\t').nth(4).unwrap();
        assert_eq!(Source::decode(body), Some(item));
        // Text under the same identity takes its place, where it was.
        let rev = r.rev;
        r.put_at("run", "small", "agent", "short now", false);
        assert_eq!(rows(&r, rev, true), ["1\tagent\trun\tsmall\tshort now"]);
        // And a file takes the place of text.
        assert!(r.file_at("run", "small", "agent", &short, 0..9, None));
        let first = &r.entries[0];
        assert_eq!((first.id, first.body.as_str()), (1, ""));
        assert_eq!(first.source.as_ref().unwrap().len(), 9);
        assert_eq!((r.entries.len(), r.bytes), (2, 0));
        for (path, start, end) in [("relative", 0, 1), ("/a\nb", 0, 1), ("/a", 2, 1)] {
            let range = std::ops::Range { start, end };
            assert!(
                !r.file_at("run", "bad", "agent", path, range, None),
                "{path}"
            );
        }
        assert!(!r.file_at("run", "", "agent", &short, 0..1, None));
        std::fs::remove_dir_all(dir()).unwrap();
    }

    /// Text that streams past the item limit keeps arriving on screen. The
    /// newest text is held, within the limit, under one line that says the
    /// earlier text is not. A call record keeps its head, which names it.
    #[test]
    fn a_streaming_item_holds_its_newest_text() {
        let mut r = Room::default();
        let mut revs = 0;
        for n in 0..4000 {
            let rev = r.rev;
            r.put(
                "answer",
                "agent",
                &format!("streamed line {n:04} of a long reply\n"),
                true,
            );
            revs += usize::from(r.rev > rev);
            assert!(r.entries[0].body.len() <= ITEM && r.bytes == r.entries[0].body.len());
        }
        let body = &r.entries[0].body;
        assert_eq!(revs, 4000, "a delta past the limit was ignored");
        assert!(
            body.ends_with("streamed line 3999 of a long reply\n"),
            "{}",
            &body[body.len() - 80..]
        );
        assert!(!body.contains("[item clipped]") && body.len() > ITEM - 256);
        let mut lines = body.lines();
        assert_eq!(lines.next(), Some(STREAMING.trim_end()));
        assert!(lines.all(|line| line.starts_with("streamed line ") && line.ends_with("reply")));
        // One delta longer than the limit, with no line to cut at.
        r.put("answer", "agent", &"é".repeat(ITEM), true);
        let body = &r.entries[0].body;
        assert!(body.len() <= ITEM && body.starts_with(STREAMING) && body.ends_with("éé"));
        // The complete item replaces what streamed.
        r.put("answer", "agent", "the whole reply", false);
        assert_eq!(r.entries[0].body, "the whole reply");
        // Output streamed into a call record keeps the record's head.
        r.put("call", "command", "$ make", false);
        for _ in 0..40 {
            r.put("call", "command", &"x".repeat(1024), true);
        }
        let call = &r.entries[1].body;
        assert!(call.starts_with("$ make") && call.ends_with("[item clipped]"));
    }

    /// The window holds 512 entries and 256 KiB whatever the conversation
    /// holds. An entry that leaves a room whose backend will not send it
    /// again is written to a file, and an export still gives every one.
    #[test]
    fn entries_that_leave_the_window_are_kept_in_a_file_and_none_is_lost() {
        let long = sparse("mixed", 200_000);
        let fill = |r: &mut Room, count: usize, size: usize| {
            r.record_at("run", "oldest", "agent", "the oldest text", false, None);
            assert!(r.file_at("run", "long", "agent", &long, 0..200_000, None));
            for n in 0..count {
                let text = format!("{n:05}{}", "x".repeat(size - 5));
                r.record_at("run", &format!("t{n}"), "agent", &text, false, None);
            }
        };
        let mut r = Room {
            whole: true,
            earlier: log("rows"),
            ..Room::default()
        };
        fill(&mut r, 4000, 100);
        assert!(!r.dropped && r.entries.len() == 512 && r.bytes == 51_200);
        assert_eq!(r.entries[0].key, "t3488");
        let earlier = r.earlier().unwrap();
        assert_eq!(r.earlier.as_ref().unwrap().count(), 3490);
        let line = r.earlier_line().unwrap();
        assert!(
            line.starts_with("[3490 earlier entries are not shown here"),
            "{line}"
        );
        // A reader sent the window alone is told what precedes it.
        let sent = rows(&r, 0, false);
        assert_eq!(
            (sent.len(), sent[0].as_str()),
            (513, &*format!("3490\tsystem\t\t\t{line}"))
        );
        assert_eq!(rows(&r, r.rev, false).len(), 0);
        assert_eq!(rows(&r, 0, true).len(), 512);
        // The export: every entry once, newest first, the file's pages too.
        let all = export(&r);
        assert_eq!(all.len(), 4000 + 4 + 1);
        assert!(all[0].1.starts_with("03999") && all[3999].1.starts_with("00000"));
        assert!(all[4000..4004].iter().all(|(id, _)| id == "long"));
        assert_eq!(all[4004], ("oldest".into(), "the oldest text".into()));
        let first = earlier.after(0, 64).unwrap().rows;
        assert_eq!(
            (first[0].id, first[0].text.as_str()),
            (1, "the oldest text")
        );

        // The byte limit decides as well as the count: thirty entries of
        // 30 KiB leave eight in the window.
        let mut r = Room {
            whole: true,
            earlier: log("bytes"),
            ..Room::default()
        };
        fill(&mut r, 30, 30_000);
        assert!(r.entries.len() == 8 && r.bytes == 240_000 && !r.dropped);
        assert_eq!(r.earlier.as_ref().unwrap().count(), 24);
        assert_eq!(export(&r).len(), 30 + 4 + 1);

        // With nowhere to write, such a room keeps every entry here.
        let mut r = Room {
            whole: true,
            ..Room::default()
        };
        fill(&mut r, 4000, 100);
        assert!(!r.dropped && r.entries.len() == 4002 && r.earlier().is_none());
        // A room whose provider pages its own history keeps the window.
        let mut windowed = Room::default();
        for n in 0..4000 {
            windowed.record_at("run", &format!("t{n}"), "agent", "text", false, None);
        }
        assert!(windowed.dropped && windowed.entries.len() == 512);
        std::fs::remove_dir_all(dir()).unwrap();
    }

    /// An entry can change for as long as its turn runs. One that has left
    /// the window by then is brought back as the newest entry and its
    /// record is passed over, so no reader meets two versions of it.
    #[test]
    fn a_late_change_brings_an_entry_back_and_leaves_one_version() {
        use crate::data::activity::{Record, Update};
        let mut r = Room {
            whole: true,
            earlier: log("late"),
            ..Room::default()
        };
        let call = Update {
            name: Some("Agent"),
            label: "Survey",
            facts: &[("status", "running"), ("call", "c1")],
            ..Update::default()
        };
        r.activity("run", "c1", "tool", &call, None);
        r.put_at("run", "plan", "plan", "plan, first version", false);
        r.put_at("run", "stream", "agent", "a reply that is still", false);
        assert!(r.file_at(
            "run",
            "kept",
            "agent",
            &sparse("late-file", 90),
            0..90,
            None
        ));
        for n in 0..600 {
            r.put_at("run", &format!("t{n}"), "agent", "x", false);
        }
        let held = |r: &Room, key: &str| r.entries.iter().filter(|m| m.key == key).count();
        let earlier = |r: &Room, key: &str| {
            let file = r.earlier().unwrap();
            file.find(file.len, |row| row.key == key).unwrap()
        };
        for key in ["c1", "plan", "stream", "kept"] {
            assert!(held(&r, key) == 0 && earlier(&r, key).is_some(), "{key}");
        }
        // An item is replaced, a stream goes on, a call gets its result
        // and text takes the place of a file.
        r.put_at("run", "plan", "plan", "plan, second version", false);
        r.put_at("run", "stream", "agent", " arriving", true);
        let done = Update {
            facts: &[("status", "completed")],
            output: Some("surveyed"),
            ..Update::default()
        };
        r.activity("run", "c1", "tool", &done, None);
        r.put_at("run", "kept", "agent", "text now", false);
        for key in ["c1", "plan", "stream", "kept"] {
            assert!(held(&r, key) == 1 && earlier(&r, key).is_none(), "{key}");
        }
        assert_eq!(r.replaced(), 4);
        let body = |key: &str| &r.entries.iter().find(|m| m.key == key).unwrap().body;
        assert_eq!(body("plan"), "plan, second version");
        assert_eq!(body("stream"), "a reply that is still arriving");
        assert_eq!(body("kept"), "text now");
        let record = Record::parse(body("c1")).unwrap();
        assert_eq!((record.name, record.label), ("Agent", "Survey"));
        assert_eq!(
            (record.status(), record.output()),
            ("completed", "surveyed")
        );
        assert!(record.get("unpaired").is_none());
        let all = export(&r);
        for key in ["c1", "plan", "stream", "kept"] {
            assert_eq!(all.iter().filter(|(id, _)| id == key).count(), 1, "{key}");
        }
        assert_eq!(all.len(), 604);
        // The count a windowed reader is told follows.
        assert!(r.earlier_line().unwrap().starts_with("[92 earlier entries"));
        // A call that left unanswered comes back when its turn ends, to
        // be marked as never answered. Nothing of the turn is looked for
        // after that.
        let call = Update {
            name: Some("Shell"),
            label: "sleep",
            facts: &[("status", "running"), ("call", "c2")],
            ..Update::default()
        };
        r.activity("run", "c2", "command", &call, None);
        for n in 0..600 {
            r.put_at("run", &format!("u{n}"), "agent", "x", false);
        }
        assert!(held(&r, "c2") == 0 && r.waiting.len() == 1);
        r.settle("run");
        assert!(r.waiting.is_empty() && r.running.is_empty());
        let last = r.entries.back().unwrap();
        assert_eq!(last.key, "c2");
        assert_eq!(Record::parse(&last.body).unwrap().status(), "no-result");
        assert!(earlier(&r, "c2").is_none());
        let all = export(&r);
        assert_eq!(all.iter().filter(|(id, _)| id == "c2").count(), 1);
        assert_eq!(all.len(), 604 + 601);
        // A provider is not heard for a turn that has ended. Were it, the
        // text would be a new entry: an ended turn is not searched.
        r.put_at("run", "plan", "plan", "after the turn", false);
        assert!(held(&r, "plan") == 1 && earlier(&r, "plan").is_some());
        std::fs::remove_dir_all(dir()).unwrap();
    }

    /// A range no file holds is refused at once, whatever its size.
    #[test]
    fn a_range_is_refused_unless_a_regular_file_holds_it() {
        let mut r = Room::default();
        let short = sparse("short", 40);
        let dir = short.rsplit_once('/').unwrap().0.to_string();
        let started = std::time::Instant::now();
        for (path, start, end) in [
            ("/nowhere/at-all", 0, u64::MAX),
            ("/nowhere/at-all", 0, 1),
            (short.as_str(), 0, u64::MAX),
            (short.as_str(), u64::MAX - 1, u64::MAX),
            (short.as_str(), 0, 41),
            (short.as_str(), 41, 41),
            (dir.as_str(), 0, 1),
        ] {
            let range = std::ops::Range { start, end };
            assert!(
                !r.file_at("run", "bad", "agent", path, range, None),
                "{path} {start} {end}"
            );
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        assert!(r.entries.is_empty() && r.rev == 0);
        assert!(r.file_at("run", "edge", "agent", &short, 40..40, None));
        assert_eq!(r.entries.len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_agent_item_replaced_by_nothing_is_withdrawn() {
        let mut r = Room::default();
        r.put("a", "agent", "a preview", false);
        r.put("b", "agent", "next", false);
        let rev = r.rev;
        r.put("a", "agent", "", false);
        assert_eq!(rows(&r, rev, true), ["1\tagent\t\ta\t\u{2}"]);
        assert_eq!(rows(&r, rev, false), ["1\tagent\t\ta\t"]);
        assert_eq!(rows(&r, 0, true), ["2\tagent\t\tb\tnext"]);
        assert_eq!(rows(&r, 0, false), ["2\tagent\t\tb\tnext"]);
        r.put("a", "agent", "back", false);
        assert_eq!(rows(&r, 0, true)[0], "1\tagent\t\ta\tback");
        // A withdrawn item leaves the window in its turn like any other,
        // so a view that showed it hears. It is written nowhere.
        r.whole = true;
        r.earlier = log("withdrawn");
        for n in 0..600 {
            r.put(&format!("gone{n}"), "agent", "", false);
        }
        assert!(!r.dropped && r.entries.len() == 512 && rows(&r, 0, true).is_empty());
        assert_eq!(export(&r).len(), 2);
        assert_eq!(r.earlier.as_ref().unwrap().count(), 2);
        // Only an agent's text is withdrawn this way.
        r.put("s", "system", "", false);
        assert!(
            rows(&r, 0, true)
                .last()
                .unwrap()
                .ends_with("\tsystem\t\ts\t")
        );
        std::fs::remove_dir_all(dir()).unwrap();
    }

    struct Reader;
    impl Provider for Reader {
        fn act(&mut self, _: &mut [Room], _: usize, _: Action<'_>) -> Result<(), String> {
            Ok(())
        }
        fn event(&mut self, _: &mut [Room], _: &str) -> Result<Change, String> {
            Ok(Change::None)
        }
    }

    /// A reader that cannot follow files is sent bounded text: the end of
    /// the newest item kept in a file and a statement for older ones. An
    /// export streams every byte in bounded pages.
    #[test]
    fn other_readers_get_bounded_text_and_the_export_gets_everything() {
        let dir = std::env::temp_dir().join(format!("roost-model-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("six").into_os_string().into_string().unwrap();
        let text: String = (0..40_000).map(|n| format!("row {n:05}\n")).collect();
        assert_eq!(text.len(), 400_000);
        std::fs::write(&path, &text).unwrap();
        let mut r = Room::default();
        r.note("system", "before");
        assert!(r.file_at("run", "older", "agent", &path, 0..400_000, None));
        assert!(r.file_at("run", "six", "agent", &path, 0..400_000, None));
        assert!(r.file_at("run", "short", "agent", &path, 10..30, None));
        let sent = rows(&r, 0, false);
        assert_eq!(sent.len(), 4);
        assert!(sent[1].ends_with(&format!("\t[400000 bytes kept in {path}]")));
        let (stated, tail) = sent[2].split_once("]\n").unwrap();
        let kept = 400_000 - tail.len();
        assert!(stated.ends_with(&format!("\t[the first {kept} bytes are kept in {path}")));
        assert!(tail.len() <= HISTORY && tail.len() > HISTORY - 64 && text.ends_with(tail));
        assert!(tail.starts_with("row "));
        assert!(sent[3].ends_with("\trow 00001\nrow 00002\n"));
        let all = export(&r);
        assert_eq!(all.len(), 1 + 7 + 7 + 1);
        assert_eq!(all[0].1, "row 00001\nrow 00002\n");
        for item in [&all[1..8], &all[8..15]] {
            let whole: String = item.iter().rev().map(|(_, text)| text.as_str()).collect();
            assert_eq!(whole, text);
        }
        // The file no longer holds the ranges: each page says so in its
        // place, and the export still ends.
        std::fs::write(&path, "short").unwrap();
        let all = export(&r);
        assert_eq!(all.len(), 1 + 7 + 7 + 1);
        let unread = format!("[Cannot read bytes 0..400000 of {path}: ");
        assert!(all[1..15].iter().all(|(_, text)| text.starts_with(&unread)));
        assert!(
            all[0]
                .1
                .starts_with(&format!("[Cannot read bytes 10..30 of {path}: "))
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
