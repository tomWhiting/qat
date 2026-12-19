//! The provider owns the actual conversation. Each slot keeps a bounded
//! recent presentation and monotonic local item IDs for detached views.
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
/// Withdrawn items kept so that a view which showed one hears. Pages of
/// items kept in files have no limit of their own: a real file bounds them.
pub(crate) const WITHDRAWN: usize = 4096;
/// Rows of one export page before the host lock is released.
const EXPORT: usize = 128 * 1024;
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
    #[expect(clippy::disallowed_macros, reason = "one short cursor per page")]
    fn page(
        &mut self,
        room: &Room,
        cursor: &str,
        reply: crate::data::PageSender,
    ) -> Result<(), String> {
        // Newest first, a bounded page at a time. Text kept in a file is
        // read here and never held, so an export of any size streams. The
        // cursor `ID:N` resumes at entry `ID` with `N` of its rows sent: the
        // pages of a call's kept output, last first, then the entry itself.
        let (before, sent) = cursor
            .split_once(':')
            .and_then(|(id, n)| Some((id.parse::<u64>().ok()?, n.parse::<u64>().ok()?)))
            .unwrap_or((u64::MAX, 0));
        let mut rows = String::new();
        let mut next = String::new();
        'entries: for m in room.entries.iter().rev() {
            if m.id > before || m.gone {
                continue;
            }
            let output = crate::data::activity::kind(m.kind)
                .then(|| crate::data::activity::kept(&m.body))
                .flatten();
            let pages = output
                .as_ref()
                .map_or(0, |o| o.len().div_ceil(crate::source::PAGE));
            for unit in if m.id == before { sent } else { 0 }..=pages {
                if rows.len() >= EXPORT {
                    next = format!("{}:{unit}", m.id);
                    break 'entries;
                }
                if let Some(whole) = output.as_ref().filter(|_| unit < pages) {
                    let from = whole.item.start + (pages - 1 - unit) * crate::source::PAGE;
                    let page = Source {
                        path: whole.path.clone(),
                        page: from..(from + crate::source::PAGE).min(whole.item.end),
                        item: whole.item.clone(),
                    };
                    let text = match page.read() {
                        Ok(read) => read.text,
                        Err(error) => page.notice(&error),
                    };
                    crate::data::row(&mut rows, &room.thread, &m.turn, &m.key, m.kind, &text);
                } else {
                    let text = m.text(true);
                    // The pages above are the whole output. The record's
                    // own copy of its head would be found a second time.
                    let head = output
                        .as_ref()
                        .and_then(|_| crate::data::activity::Record::parse(&text))
                        .map_or(0, |record| record.output().len());
                    let text = &text[..text.len() - head];
                    crate::data::row(&mut rows, &room.thread, &m.turn, &m.key, m.kind, text);
                }
            }
        }
        let _ = reply.send(Ok(crate::data::Page { rows, next }));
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
    /// The text is in a file and `body` is empty.
    pub source: Option<Source>,
    /// Withdrawn by its backend. Kept so a view that showed it hears.
    pub gone: bool,
}
#[expect(
    clippy::disallowed_macros,
    reason = "one page of at most 68 KiB or one short statement, never held"
)]
impl Entry {
    fn light(&self) -> bool {
        self.gone || self.source.is_some()
    }
    /// The text for a reader that cannot follow a file itself. Without
    /// `inline` a page in a file is stated and not read.
    pub fn text(&self, inline: bool) -> std::borrow::Cow<'_, str> {
        match &self.source {
            None => (&*self.body).into(),
            Some(source) if inline => match source.read() {
                Ok(read) => read.text.into(),
                Err(error) => source.notice(&error).into(),
            },
            Some(source) => format!(
                "[{} bytes kept in {}]",
                source.page.end - source.page.start,
                source.path
            )
            .into(),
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
    /// The backend cannot give this history again, so no entry leaves. A
    /// provider that pages older history from its own store leaves this
    /// unset and keeps a window. Each text item keeps its own limit.
    pub whole: bool,
    pub(crate) bytes: usize,
    /// Entries that hold no text: pages kept in files and withdrawn items.
    pub(crate) light: usize,
    pub(crate) withdrawn: usize,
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
        // Text replaces pages kept in a file. The last of them is reused.
        if !key.is_empty() && self.entries.iter().any(|m| m.source.is_some()) {
            self.retire(turn, key);
        }
        let found = if key.is_empty() {
            None
        } else {
            self.entries
                .iter()
                .rposition(|m| m.key == key && m.turn == turn)
        };
        if let Some(i) = found
            && append
            && self.entries[i].clipped
        {
            return;
        }
        let i = found.unwrap_or_else(|| self.entry(turn, key, kind));
        self.store(i, kind, body, append, at, false);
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
        self.entries.len() - 1
    }
    /// Withdraw every entry held under this identity. A view that showed
    /// one removes it on its next frame.
    fn retire(&mut self, turn: &str, key: &str) {
        for m in &mut self.entries {
            if m.key == key && m.turn == turn && !m.gone {
                self.rev += 1;
                m.rev = self.rev;
                self.bytes -= m.body.len();
                m.body = String::new();
                m.clipped = false;
                if !m.light() {
                    self.light += 1;
                }
                m.source = None;
                m.gone = true;
                self.withdrawn += 1;
            }
        }
    }
    /// Record an item whose text a backend keeps in a file. The path must
    /// name a regular file that holds the range, which is asked once and
    /// bounds the pages. Nothing is opened or read. The item becomes one
    /// entry per page, in order, at the end of the conversation, and
    /// replaces anything held under the same identity.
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
        self.retire(turn, key);
        let path: std::sync::Arc<str> = path.into();
        for page in crate::source::pages(&item) {
            let i = self.entry(turn, key, kind);
            self.rev += 1;
            let m = &mut self.entries[i];
            m.rev = self.rev;
            if let Some(seconds) = at {
                m.observed = seconds;
            }
            m.source = Some(Source {
                path: path.clone(),
                page,
                item: item.clone(),
            });
            self.light += 1;
            self.evict();
        }
        true
    }
    fn evict(&mut self) {
        if self.whole {
            return;
        }
        while self.entries.len() - self.light > 512
            || self.bytes > HISTORY
            || self.withdrawn > WITHDRAWN
        {
            let old = self.entries.pop_front().unwrap();
            self.bytes -= old.body.len();
            self.light -= usize::from(old.light());
            self.withdrawn -= usize::from(old.gone);
            self.dropped = true;
        }
    }
    /// The oldest entry whose page a reader without file access is sent as
    /// text. The newest pages are inlined up to the history limit.
    pub fn inline_from(&self) -> u64 {
        let mut room = HISTORY as u64;
        for m in self.entries.iter().rev() {
            if let Some(source) = &m.source {
                let size = source.page.end - source.page.start;
                if size > room {
                    return m.id + 1;
                }
                room -= size;
            }
        }
        0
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
        let light = msg.light();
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
        let gone = msg.gone;
        msg.gone = msg.kind == "agent" && msg.body.is_empty();
        if msg.light() != light {
            if light {
                self.light -= 1;
            } else {
                self.light += 1;
            }
        }
        if msg.gone != gone {
            if gone {
                self.withdrawn -= 1;
            } else {
                self.withdrawn += 1;
            }
        }
        self.evict();
    }
    /// Rows changed after `since`. A view that reads files itself asks for
    /// `files` and is sent where each page is. Any other reader is sent
    /// text: the newest pages within the history limit and a statement for
    /// the rest.
    pub fn emit(&self, out: &mut String, since: u64, timed: bool, files: bool) {
        let inline = if files { 0 } else { self.inline_from() };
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
                match &m.source {
                    Some(source) if files => source.encode(out),
                    Some(_) => out.push_str(&m.text(m.id >= inline)),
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
        let dir = std::env::temp_dir().join(format!("roost-sparse-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::File::create(&path).unwrap().set_len(len).unwrap();
        path.into_os_string().into_string().unwrap()
    }

    /// The files are sparse: recording an item reads none of their bytes.
    #[test]
    fn a_file_item_is_held_by_position_and_never_cut_or_dropped() {
        let mut r = Room::default();
        let huge = 7..7 + 60 * 1024 * 1024;
        let (long, short) = (sparse("huge", huge.end), sparse("m", 40));
        for n in 0..4000 {
            if n == 2000 {
                assert!(r.file_at("run", "huge", "agent", &long, huge.clone(), None));
            }
            assert!(r.file_at("run", &format!("m{n}"), "agent", &short, 0..40, None));
        }
        assert!(!r.dropped && r.bytes == 0);
        assert_eq!(r.entries.len(), 4000 + 960);
        assert!(r.entries.iter().all(|m| m.body.is_empty() && !m.clipped));
        assert!(
            r.entries
                .iter()
                .zip(r.entries.iter().skip(1))
                .all(|(a, b)| a.id < b.id)
        );
        let pages: Vec<_> = r
            .entries
            .iter()
            .filter(|m| m.key == "huge")
            .map(|m| m.source.clone().unwrap())
            .collect();
        assert_eq!(
            (pages[0].page.start, pages[959].page.end),
            (huge.start, huge.end)
        );
        assert!(pages.windows(2).all(|w| w[0].page.end == w[1].page.start));
        assert!(pages.iter().all(|p| p.item == huge));
        // A view that reads files is told where each page is.
        let sent = rows(&r, 0, true);
        assert_eq!(sent.len(), 4960);
        for (row, m) in sent.iter().zip(&r.entries) {
            let body = row.splitn(5, '\t').nth(4).unwrap();
            assert_eq!(Source::decode(body), m.source);
        }
        // Text under the same identity replaces every page.
        let rev = r.rev;
        r.put_at("run", "huge", "agent", "short now", false);
        assert_eq!(r.entries.len(), 4960);
        let sent = rows(&r, rev, true);
        assert_eq!(sent.len(), 960);
        assert_eq!(
            sent.iter().filter(|row| row.ends_with('\u{2}')).count(),
            959
        );
        assert!(sent[959].ends_with("\tshort now"));
        assert_eq!(rows(&r, 0, true).len(), 4001);
        // A file under the same identity replaces the text, at the end.
        assert!(r.file_at("run", "huge", "agent", &long, 0..9, None));
        let last = r.entries.back().unwrap();
        assert_eq!(
            (last.key.as_str(), last.source.as_ref().unwrap().len()),
            ("huge", 9)
        );
        assert_eq!(rows(&r, 0, true).len(), 4001);
        for (path, start, end) in [("relative", 0, 1), ("/a\nb", 0, 1), ("/a", 2, 1)] {
            let range = std::ops::Range { start, end };
            assert!(
                !r.file_at("run", "bad", "agent", path, range, None),
                "{path}"
            );
        }
        assert!(!r.file_at("run", "", "agent", &short, 0..1, None));
        assert!(!r.dropped);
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

    /// Text items after a file item push out neither it nor each other.
    /// A room whose provider pages its own history keeps the window.
    #[test]
    fn text_items_never_push_out_a_file_item_or_each_other() {
        let mut r = Room::default();
        let long = sparse("mixed", 200_000);
        r.record_at("run", "oldest", "agent", "the oldest text", false, None);
        assert!(r.file_at("run", "long", "agent", &long, 0..200_000, None));
        for n in 0..4000 {
            r.record_at(
                "run",
                &format!("t{n}"),
                "agent",
                &"x".repeat(100),
                false,
                None,
            );
        }
        assert!(!r.dropped && r.entries.len() == 1 + 4 + 4000);
        assert_eq!(r.entries.front().unwrap().key, "oldest");
        assert!(r.bytes > HISTORY);
        let mut windowed = Room::default();
        for n in 0..4000 {
            windowed.record_at("run", &format!("t{n}"), "agent", "text", false, None);
        }
        assert!(windowed.dropped && windowed.entries.len() == 512);
    }

    /// The file a backend names bounds the pages. A range no file holds is
    /// refused at once, whatever its size, and a real one of any size is
    /// taken whole.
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
        // Six gibibytes: every page is numbered and none is dropped.
        let size = 6 * 1024 * 1024 * 1024;
        let large = sparse("large", size);
        assert!(r.file_at("run", "large", "agent", &large, 0..size, None));
        assert_eq!(r.entries.len(), 1 + (size / crate::source::PAGE) as usize);
        assert!(!r.dropped && r.bytes == 0);
        let last = r.entries.back().unwrap().source.as_ref().unwrap();
        assert_eq!(last.page, size - crate::source::PAGE..size);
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
        // Withdrawn items do not push text out of the conversation.
        for n in 0..600 {
            r.put(&format!("gone{n}"), "agent", "", false);
        }
        assert!(!r.dropped && rows(&r, 0, true).len() == 1);
        r.put("a", "agent", "back", false);
        assert_eq!(rows(&r, 0, true)[0], "1\tagent\t\ta\tback");
        // Only an agent's text is withdrawn this way.
        r.put("s", "system", "", false);
        assert!(
            rows(&r, 0, true)
                .last()
                .unwrap()
                .ends_with("\tsystem\t\ts\t")
        );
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

    /// A reader that cannot follow files is sent bounded text. An export
    /// streams every byte in bounded pages.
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
        assert!(r.file_at("run", "six", "agent", &path, 0..400_000, None));
        let sent = rows(&r, 0, false);
        assert_eq!(sent.len(), 8);
        let stated = sent
            .iter()
            .filter(|row| row.contains(" bytes kept in "))
            .count();
        assert_eq!(stated, 3, "the newest pages within 256 KiB are text");
        assert!(sent[7].ends_with("row 39999\n") && sent[1].ends_with(&format!("in {path}]")));
        let mut cursor = String::new();
        let mut pages = 0;
        let mut exported = Vec::new();
        loop {
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            Reader.page(&r, &cursor, tx).unwrap();
            let page = rx.recv().unwrap().unwrap();
            assert!(page.rows.len() < EXPORT + 2 * 70 * 1024);
            exported.extend(page.rows.lines().map(String::from));
            pages += 1;
            if page.next.is_empty() {
                break;
            }
            cursor = page.next;
        }
        assert!(pages >= 3);
        let mut whole = String::new();
        for row in exported.iter().rev().skip(1) {
            let start = row.find("\"text\":").unwrap() + 7;
            whole.push_str(&row[start + 1..row.len() - 2].replace("\\n", "\n"));
        }
        assert_eq!(whole, text);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
