//! The provider owns the actual conversation. Each slot keeps a bounded
//! recent presentation and monotonic local item IDs for detached views.
use crate::data::catalog::{Choices, Kind, Listing};
#[expect(
    clippy::disallowed_types,
    reason = "dequeue history on the 512-item or 256 KiB limit"
)]
use std::collections::VecDeque;
use std::fmt::Write;

pub(crate) const ITEM: usize = 32 * 1024;
pub(crate) const ITEM_CLIPPED: &str = "\n… [item clipped]";
pub(crate) const HISTORY: usize = 256 * 1024;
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
    pub text: &'a str,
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
    fn page(
        &mut self,
        room: &Room,
        _cursor: &str,
        reply: crate::data::PageSender,
    ) -> Result<(), String> {
        let mut rows = String::new();
        for m in room.entries.iter().rev() {
            crate::data::row(&mut rows, &room.thread, &m.turn, &m.key, m.kind, &m.body);
        }
        let _ = reply.send(Ok(crate::data::Page {
            rows,
            next: String::new(),
        }));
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
    pub(crate) bytes: usize,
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
        });
        self.entries.len() - 1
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
        let n = body.floor_char_boundary(body.len().min(limit.saturating_sub(before)));
        msg.body.push_str(&body[..n]);
        if n < body.len() {
            msg.body.push_str(ITEM_CLIPPED);
            msg.clipped = true
        } else if record {
            msg.clipped = body.ends_with(ITEM_CLIPPED);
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
        while self.entries.len() > 512 || self.bytes > HISTORY {
            self.bytes -= self.entries.pop_front().unwrap().body.len();
            self.dropped = true;
        }
    }
    pub fn emit(&self, out: &mut String, since: u64, timed: bool) {
        for m in &self.entries {
            if m.rev > since {
                if timed {
                    let _ = write!(out, "{}\t", m.observed);
                }
                let _ = write!(
                    out,
                    "{}\t{}\t{}\t{}\t{}\0",
                    m.id,
                    m.kind,
                    crate::wire::token(&m.turn),
                    crate::wire::token(&m.key),
                    crate::wire::safe(&m.body)
                );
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
        r.put("a", "agent", &text, true);
        assert!(r.entries[0].body.ends_with("[item clipped]"));
        let rev = r.rev;
        r.put("a", "agent", "more", true);
        assert_eq!(r.rev, rev);
        r.put("a", "agent", "done", false);
        assert_eq!(r.entries.len(), 1);
        assert_eq!(r.bytes, 4);
        assert!(r.entries[0].body.capacity() <= 256);
        let mut out = String::new();
        r.emit(&mut out, rev, false);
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
}
