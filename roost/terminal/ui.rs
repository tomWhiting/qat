//! A disposable view. Drafts, scroll anchors and paint policy belong here.
mod actions;
mod activity;
mod away;
pub(crate) mod bindings;
mod blocks;
mod carry;
mod chrome;
mod commands;
mod earlier;
mod identity;
mod leader;
mod mermaid;
mod message;
mod note;
mod output;
mod palette;
pub(crate) use palette::open_command;
mod panes;
mod picker;
mod pointer;
mod pulse;
mod reply;
mod search;
mod selection;
mod settings;
mod table;
mod trace;
mod window;
use crate::endpoint::Endpoint;
use crate::{
    job::{Job, Task},
    model::PROMPT,
    wire,
};
use picker::Picker;
use qat_terminal::{
    Control, Event, Profile, Size, Watch,
    input::{Button, Decoder, Input, Key, Mods, Mouse, MouseKind},
};
use qat_view::{
    rows::{Label, Line, RowSink, cell},
    screen::CachedScreen,
};
use std::{
    collections::BTreeMap,
    io::{self, Write},
    os::unix::{io::AsRawFd, net::UnixStream},
    time::{Duration, Instant},
};

struct Terminal;
impl Profile for Terminal {
    const ENTER: &'static [u8] =
        b"\x1b[?1049h\x1b[?25l\x1b[?1002h\x1b[?1003h\x1b[?1006h\x1b[?2004h\x1b[>1u";
    const LEAVE: &'static [u8] =
        b"\x1b[<u\x1b[0m\x1b[?2004l\x1b[?1006l\x1b[?1003l\x1b[?1002l\x1b[?25h\x1b[?1049l";
    const END: &'static [u8] = &[28];
    const SUSPEND: Option<u8> = Some(26);
    const MIN: Size = Size { rows: 6, cols: 20 };
    const DEADLINE_MS: u32 = 2000;
}
const TEAL: &str = "\x1b[0;1;38;5;79m";
const GOLD: &str = "\x1b[0;1;38;5;215m";
const BLUE: &str = "\x1b[0;1;38;5;111m";
const DIM: &str = "\x1b[0;38;5;245m";
const RESET: &str = "\x1b[0m";
const HELP: &[&str] = &[
    "?? or ::   Start a message with a literal ? or :",
    "//text     Send a literal slash at the start",
    "Drag to select text, then {copy} to copy",
    "Click the model to change it, or the name to rename",
    "Right-click a message for details",
    "Tab changes category in Commands",
    "In a note: Shift-Tab opens actions · s save · u undo · r redo",
    "Esc closes this window",
];

mod editor;
use editor::Draft;

#[expect(
    clippy::disallowed_types,
    reason = "short display labels for up to 128 conversations"
)]
struct Meta {
    state: String,
    thread: String,
    model: String,
    settings: settings::Settings,
    title: String,
    usage: String,
    agent: String,
    revision: u64,
    pulse: pulse::Pulse,
    queued: usize,
    read: u64,
}
impl Meta {
    fn reply_complete(&self) -> bool {
        matches!(self.state.as_str(), "ready" | "background")
    }
    fn unread(&self) -> bool {
        self.reply_complete() && self.revision > self.read
    }
    fn attention(&self) -> bool {
        matches!(self.state.as_str(), "input" | "error") || self.unread()
    }
}
#[expect(
    clippy::disallowed_types,
    reason = "visible slot only, host bounds its history and item size"
)]
struct Message {
    observed: u64,
    kind: String,
    key: String,
    turn: String,
    body: String,
    cols: usize,
    height: usize,
    styled: Vec<u8>,
    folded: bool,
    /// Tool calls shown under this heading. Empty for anything else.
    calls: Vec<activity::Call>,
    summary: String,
    /// How much of the summary a narrow heading must still show.
    urgent: usize,
    alert: bool,
    /// The call the keyboard or pointer last chose within this group.
    focus: Option<u64>,
    /// Where the text is when the backend keeps it in a file. `body` then
    /// holds one page while that page is on screen, and nothing otherwise.
    file: Option<Box<message::Held>>,
}
#[expect(clippy::disallowed_types, reason = "one host item as received")]
impl Message {
    fn said(observed: u64, kind: String, key: String, turn: String, body: String) -> Self {
        Self {
            observed,
            kind,
            key,
            turn,
            body,
            cols: 0,
            height: 0,
            styled: Vec::new(),
            folded: false,
            calls: Vec::new(),
            summary: String::new(),
            urgent: 0,
            alert: false,
            focus: None,
            file: None,
        }
    }
}
#[expect(
    clippy::disallowed_types,
    reason = "one active transcript plus at most 128 drafts and labels"
)]
struct View {
    keymap: bindings::Keymap,
    voice: crate::voice::Voice,
    mic: Option<(usize, &'static str)>,
    conn: UnixStream,
    endpoint: Endpoint,
    jump: Option<palette::Jump>,
    demo: bool,
    slot: usize,
    previous: Option<usize>,
    reply: Option<reply::Reply>,
    rev: u64,
    meta: Vec<Meta>,
    pulse_at: Option<Instant>,
    away: away::Away,
    sample_away: bool,
    messages: BTreeMap<u64, Message>,
    running: activity::Running,
    drafts: BTreeMap<usize, Draft>,
    picker: Option<Picker>,
    find: Option<search::Live>,
    /// The whole output of one call, open over the conversation.
    output: Option<output::Output>,
    note: Option<Box<note::Note>>,
    notice: String,
    offline: String,
    closed: bool,
    question: String,
    clipped: bool,
    /// The host can say where an item's file is instead of sending text.
    /// Assumed until its first reply says otherwise.
    files: bool,
    /// Which stretch of a long conversation `messages` holds.
    reach: earlier::Reach,

    scroll: i64,
    refresh: bool,
    refresh_on_switch: bool,
    seen: u64,
    page_rows: usize,
    jobs: Vec<Job>,
    hits: Vec<actions::Hit>,
    hit: usize,
    selected: Option<u64>,
    query: String,
    targets: Vec<(usize, usize, u64, usize)>,
    /// A row just opened, kept on screen by the next paint.
    keep: Option<(u64, Option<u64>)>,
    selection: selection::Selection,
    catalog: Option<(Instant, String)>,
    menu: commands::Menu,
    leader: leader::Leader,
    palette: Option<palette::Palette>,
    provider: String,
    cursor: Option<(usize, usize)>,
    trace: trace::Recorder,
    hover: Option<(usize, usize)>,
    pointer: pointer::Frame,
    rich: bool,
    fold: activity::Folds,
    activity: bool,
    timed: bool,
    project: String,
    who: String,
    default_agent: String,
    offset: i64,
    details: Option<(u64, usize)>,
    status: identity::Status,
    styled_draft: Vec<u8>,
}
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "decode one bounded frame and index at most 512 display items"
)]
impl View {
    fn disconnected(&mut self) {
        self.closed = true;
        self.offline = "Host closed · use Device sessions".into();
        self.refresh = false;
    }
    fn refresh_view(&mut self, allow_read: bool) -> io::Result<()> {
        if self.closed {
            self.refresh = false;
            return Ok(());
        }
        match self.fetch(allow_read) {
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::UnexpectedEof
                        | io::ErrorKind::BrokenPipe
                        | io::ErrorKind::ConnectionReset
                        | io::ErrorKind::NotConnected
                ) || e.to_string() == "host shutting down" =>
            {
                self.disconnected();
                Ok(())
            }
            r => r,
        }
    }
    fn fetch(&mut self, allow_read: bool) -> io::Result<()> {
        // A legacy host reads the first 0/2 as zero. Use its original format thereafter.
        let started = self.trace.start();
        let had = self.rev != 0;
        let since_revision = self.reach.since(self.rev);
        let mut since = since_revision.to_string();
        if self.timed {
            since.push_str(if self.files { "/3" } else { "/2" });
        }
        let reply = wire::request(&mut self.conn, "view", self.slot, &since)?;
        let mut parts = reply.split('\0');
        let hdr: Vec<_> = parts.next().unwrap_or("").split('\t').collect();
        // An older host does not say that it offers files, and may have
        // read `/3` as a legacy request. Ask again the way it understands.
        if self.files && hdr.get(7) != Some(&"files") {
            self.files = false;
            return self.fetch(allow_read);
        }
        self.timed = hdr.get(5) == Some(&"2");
        self.project = hdr.get(6).copied().unwrap_or_default().into();
        if hdr.len() != 5 && !self.timed {
            return Err(io::Error::other("invalid view"));
        }
        self.rev = hdr[0].parse().map_err(io::Error::other)?;
        let first: u64 = hdr[1].parse().map_err(io::Error::other)?;
        let first = window::key(first);
        // Entries that have left the host's window are in a file: how much
        // of it is written, how many of its records no longer stand, and
        // where it is.
        let number = |n: usize| hdr.get(n).and_then(|field| field.parse::<u64>().ok());
        let earlier = number(8).zip(hdr.get(10)).and_then(|(len, path)| {
            roost_core::source::valid(path, 0, 0).then(|| roost_core::earlier::Earlier {
                path: (*path).into(),
                len,
            })
        });
        let changed = number(9).unwrap_or(0);
        self.clipped = hdr[2] == "true";
        self.question = hdr[3].to_string();
        self.offline = hdr[4].to_string();
        let observed = Instant::now();
        let initial = self.meta.is_empty();
        let mut count = 0;
        for row in parts.by_ref() {
            if row.is_empty() {
                break;
            }
            let mut fields = row.split('\t');
            let mut field = || fields.next().unwrap_or_default().to_owned();
            let mut meta = Meta {
                state: field(),
                thread: field(),
                model: field(),
                title: field(),
                usage: field(),
                agent: field(),
                revision: fields.next().and_then(|f| f.parse().ok()).unwrap_or(0),
                queued: fields.next().and_then(|f| f.parse().ok()).unwrap_or(0),
                settings: settings::Settings::read(fields),
                read: 0,
                pulse: Default::default(),
            };
            if let Some(old) = self.meta.get_mut(count) {
                meta.read = old.read;
                meta.pulse = std::mem::take(&mut old.pulse);
                *old = meta;
            } else {
                if initial {
                    meta.read = meta.revision;
                }
                self.meta.push(meta);
            }
            if chrome::quiet() && self.timed && self.offline.is_empty() {
                let slot = &mut self.meta[count];
                slot.pulse.observe(observed, &slot.state, slot.revision);
            } else {
                self.meta[count].pulse = Default::default();
            }
            count += 1;
        }
        self.meta.truncate(count);
        if self.slot > self.meta.len() {
            return Err(io::Error::other("missing slot"));
        }
        // Sample only after receiving a fresh roster under the host lock.
        // Notifications may have coalesced while this pane was hidden.
        if std::mem::take(&mut self.sample_away) && self.offline.is_empty() {
            let slots = self.meta.iter().map(|m| (m.state.as_str(), m.revision));
            if self.away.active() {
                self.notice = self
                    .away
                    .finish(slots)
                    .unwrap_or_else(|| "No slot changes to report".into());
            } else {
                self.away.start(slots);
                self.notice.clear();
            }
        }
        if !self.timed {
            let alias = &self.drafts[&self.slot].legacy_name;
            self.meta[self.slot - 1].agent.clone_from(alias);
        }
        self.settle(first, earlier, changed, had);
        let joined = self.reach.joined();
        if let Some(reply) = &mut self.reply
            && reply.token.is_empty()
        {
            reply.token.clone_from(&self.question);
        }
        let draft = self.drafts.get_mut(&self.slot).unwrap();
        // A reader well above the window holds none of it. Its rows are
        // asked for again when the reader comes back down.
        let live = chrome::shows_running()
            && self.offline.is_empty()
            && matches!(
                self.meta[self.slot - 1].state.as_str(),
                "working" | "background"
            );
        if !live || since_revision == 0 || self.rev < since_revision {
            self.running = Default::default();
        } else {
            self.running.retain_from(first);
        }
        for row in parts.filter(|x| (joined || live) && !x.is_empty()) {
            let mut fields = row.splitn(if self.timed { 6 } else { 5 }, '\t');
            let observed = if self.timed {
                fields.next().and_then(|s| s.parse().ok()).unwrap_or(0)
            } else {
                0
            };
            let id: u64 = fields
                .next()
                .unwrap_or("")
                .parse()
                .map_err(io::Error::other)?;
            let id = window::key(id);
            let kind = fields.next().unwrap_or("");
            let turn = fields.next().unwrap_or("");
            let key = fields.next().unwrap_or("");
            let body = fields.next().unwrap_or("");
            if live && id >= first {
                self.running.observe(id, kind, body);
            }
            if !joined {
                continue;
            }
            // A withdrawn item leaves the conversation. It is not a row.
            if body == roost_core::source::GONE {
                let pages: Vec<u64> = self
                    .messages
                    .range(id..id + window::PAGES)
                    .map(|(k, _)| *k)
                    .collect();
                for page in pages {
                    self.messages.remove(&page);
                    self.selection.invalidate(page);
                }
                continue;
            }
            let file = roost_core::source::Source::decode(body);
            let body = if file.is_some() {
                String::new()
            } else {
                body.to_owned()
            };
            self.trace.source(self.slot, id, kind, &body);
            // Calls gather under the group they belong to. An update to one
            // call leaves its neighbours and what is open as they were.
            let row = activity::Row {
                id,
                observed,
                kind: kind.into(),
                turn: turn.into(),
                key: key.into(),
                body,
            };
            let parked = (&draft.fold_exceptions[..], &draft.open_calls[..]);
            let shown = earlier::put(&mut self.messages, self.fold, parked, row, file);
            // A folded group's status may change mid-drag. Its heading
            // and hidden bodies are not part of the selected text.
            if !self.messages.get(&shown).is_some_and(|m| m.folded) {
                self.selection.invalidate(id);
                self.selection.invalidate(shown);
            }
        }
        draft.fold_exceptions.clear();
        draft.open_calls.clear();
        if self.meta[self.slot - 1].reply_complete() {
            if allow_read
                && !self.refresh_on_switch
                && self.drafts[&self.slot].auto
                && self.hits.is_empty()
                && self.jobs.is_empty()
                && joined
                && self
                    .messages
                    .last_key_value()
                    .is_some_and(|(&id, m)| m.kind == "agent" && window::id(id) > self.seen)
            {
                let selected = self.selected.take();
                // Auto-read can only send the new reply, never a drag selection
                // or an unsent fragment of the composer.
                let drag = std::mem::take(&mut self.selection);
                self.start_job(Task::Read, "");
                self.selection = drag;
                self.selected = selected;
            }
            self.seen = self.rev;
        }
        let m = &self.meta[self.slot - 1];
        self.status
            .update(self.slot, m, &self.default_agent, &self.who);
        self.trace.fetch(started, reply.len());
        self.refresh = false;
        self.refresh_on_switch = false;
        Ok(())
    }
    fn select(&mut self, n: usize) {
        self.leader = Default::default();
        if let Some(old) = self.drafts.get_mut(&self.slot) {
            if self.slot != n {
                old.set_after_speech(editor::AfterSpeech::Review);
                self.previous = Some(self.slot);
            }
            old.selection = self.selected;
        }
        self.park();
        self.scroll = 0;
        self.catalog = None;
        self.menu = Default::default();
        self.selection = Default::default();
        self.targets.clear();
        self.pointer = Default::default();
        self.picker = None;
        self.selected = self.drafts.entry(n).or_default().selection;
        self.details = None;
        self.output = None;
        self.find = None;
        self.hits.clear();
        self.jobs.retain(|j| {
            !matches!(
                j.task,
                Task::Search | Task::Catalog | Task::Recent | Task::Call
            )
        });
        self.messages.clear();
        self.running = Default::default();
        self.reach = Default::default();
        self.slot = n;
        self.rev = 0;
        self.seen = 0;
        self.refresh_on_switch = true;
        self.refresh = true;
    }
    fn follow_tail(&mut self) {
        self.drafts.get_mut(&self.slot).unwrap().anchor = None;
        self.scroll = 0;
        self.keep = None;
    }
    fn command(&mut self, op: &str, arg: &str) -> bool {
        self.refresh = true;
        // An attached host may predate automatic queueing. Use its existing
        // queue operation rather than retrying a possibly delivered send.
        let mut provider = self.provider.split_whitespace();
        let op = if op == "send"
            && provider.next() == Some("touchstone")
            && !provider.any(|cap| cap == "steer")
            && self.meta[self.slot - 1].state == "working"
        {
            "queue"
        } else {
            op
        };
        match wire::request(
            &mut self.conn,
            if op == "resume" { "open" } else { op },
            self.slot,
            arg,
        ) {
            Ok(reply) => {
                if matches!(op, "send" | "queue") {
                    self.unfocus();
                    self.notice.clear();
                    self.follow_tail();
                } else if matches!(op, "new" | "resume" | "fork" | "before")
                    && let Ok(n) = reply.parse()
                {
                    self.select(n)
                } else if op == "name" && !self.timed {
                    self.drafts.get_mut(&self.slot).unwrap().legacy_name = wire::label(arg.trim());
                    self.notice = "Named in this view · older host".into();
                } else if matches!(op, "name" | "restore" | "save") {
                    self.notice = reply;
                }
                true
            }
            Err(e) => {
                self.notice = e.to_string();
                false
            }
        }
    }
    fn edit_before(&mut self, turn: &str, prompt: String) {
        if self.command("before", turn) {
            let draft = self.drafts.get_mut(&self.slot).unwrap();
            draft.text = prompt.into_bytes();
            draft.caret = draft.text.len();
            draft.pasted = true;
            self.notice = "Editing in a new branch · original preserved".into();
        }
    }
    fn input(&mut self, input: Input) {
        // A late proposal must never turn the next draft keystroke into acceptance.
        for job in &mut self.jobs {
            if job.task == Task::Touchstone {
                job.deferred = true;
            }
        }
        if self.output_key(input) {
            return;
        }
        if self.find.is_some() {
            self.search_key(input);
            return;
        }
        if self.details.is_none()
            && self.reply.is_none()
            && self.find.is_none()
            && self.picker.is_none()
            && self.hits.is_empty()
            && self
                .drafts
                .get_mut(&self.slot)
                .unwrap()
                .select_key(&mut self.selection, input)
        {
            self.notice.clear();
            return;
        }
        if matches!(input, Input::Key(Key::F(5 | 9), _)) {
            self.selection.expire();
        }
        if !matches!(
            input,
            Input::Byte(25)
                | Input::Key(Key::F(2), _)
                | bindings::KEEP_TOUCHSTONE
                | bindings::LIST_TOUCHSTONES
        ) {
            self.selection.clear_draft();
        }
        if matches!(input, Input::Key(Key::Escape, _)) {
            self.selection = Default::default();
        }
        let count = self.meta.len();
        self.notice.clear();
        if matches!(input, Input::Key(Key::F(1), _)) {
            self.picker = None;
            self.palette = Some(palette::Palette::help(self));
            return;
        }
        if self.reply.is_some() && self.reply_key(input) {
            return;
        }
        // Losing a selection must never redirect copy, speech, edit, details
        // or fork to an unrelated item at the end of the conversation.
        if self
            .selected
            .is_some_and(|id| !self.messages.contains_key(&id))
            && self.details.is_none()
            && self.hits.is_empty()
            && self.find.is_none()
            && self.picker.is_none()
            && matches!(
                input,
                Input::Byte(2 | 12 | 24 | 25) | Input::Key(Key::F(2), _)
            )
            && !(matches!(input, Input::Key(Key::F(2), _))
                && self.jobs.iter().any(|j| j.task == Task::Read))
        {
            self.notice = "Selection expired · Esc clears it".into();
            return;
        }
        if self.detail_key(input) {
            return;
        }
        if self.picker_key(input) {
            return;
        }
        if matches!(input, Input::Byte(b'?' | b':'))
            && self.drafts[&self.slot].text.is_empty()
            && self.hits.is_empty()
            && self.reply.is_none()
            && !self.drafts[&self.slot].listening()
        {
            self.palette = Some(if input == Input::Byte(b':') {
                palette::Palette::open(self)
            } else {
                palette::Palette::help(self)
            });
            return;
        }
        if self.tool_key(input) || self.command_key(input) {
            return;
        }
        match input {
            Input::Key(Key::F(5), _) => self.fold_key(),
            bindings::TOOL_PREVIOUS => self.step(true),
            bindings::TOOL_NEXT => self.step(false),
            bindings::TOOL_RESULT => self.previous_result(),
            bindings::KEEP_TOUCHSTONE => {
                self.touchstone("keep");
            }
            bindings::LIST_TOUCHSTONES => {
                self.touchstone("");
            }
            Input::Key(Key::F(9), _) => {
                self.rich = !self.rich;
                for m in self.messages.values_mut() {
                    m.cols = 0;
                }
                self.notice = if self.rich { "Rich text" } else { "Plain text" }.into();
            }
            Input::Byte(24) => {
                let target = self
                    .selected
                    .and_then(|id| self.messages.get(&id))
                    .or_else(|| self.messages.values().rev().find(|m| m.kind == "you"));
                if let Some(m) = target
                    && m.kind == "you"
                    && !m.turn.is_empty()
                    && !m.body.ends_with("[item clipped]")
                {
                    let turn = m.turn.clone();
                    let prompt = m.text().into_owned();
                    self.edit_before(&turn, prompt);
                } else {
                    self.notice = "Select a complete user message with a turn ID".into();
                }
            }
            Input::Byte(2) => {
                let turn = self
                    .selected
                    .and_then(|id| self.messages.get(&id))
                    .map(|m| m.turn.clone())
                    .unwrap_or_default();
                if self.selected.is_some() && turn.is_empty() {
                    self.notice = "No provider turn ID for selection".into();
                } else {
                    self.command("fork", &turn);
                }
            }
            Input::Key(Key::Escape, _) => self.unfocus(),
            Input::Byte(6) => self.begin_search(),
            Input::Key(Key::F(10), _) => {
                self.start_job(Task::Recent, "");
            }
            Input::Byte(14) => {
                self.command("new", "");
            }
            Input::Byte(7) => {
                let waiting = (0..count)
                    .map(|i| (self.slot + i) % count)
                    .find(|&i| self.meta[i].state == "input");
                if let Some(i) = waiting {
                    self.select(i + 1);
                    self.reply = Some(reply::Reply::default());
                } else {
                    self.notice = "No requests waiting".into();
                }
            }
            Input::Byte(29) => {
                if let Some(n) = self.previous {
                    self.select(n)
                } else {
                    self.notice = "No previous conversation".into()
                }
            }
            Input::Byte(16) => self.picker = Some(Picker::live(self.slot, &self.provider)),
            Input::Byte(9) => self.select(self.slot % count + 1),
            Input::Key(Key::BackTab, _) => self.select((self.slot + count - 2) % count + 1),
            Input::Byte(10 | 13) => self.send(false),
            Input::Byte(17) => self.send(true),
            Input::Byte(11) => {
                self.toggle_record();
            }
            Input::Byte(19) => {
                self.notice = self.drafts.get_mut(&self.slot).unwrap().stash().into();
            }
            Input::Byte(3) => {
                self.command("interrupt", "");
            }
            // The oldest row, without measuring anything on the way there.
            Input::Key(Key::PageUp, mods) if mods.contains(Mods::SHIFT) => self.scroll = i64::MIN,
            Input::Key(Key::PageUp, _) => self.scroll = self.scroll.saturating_sub(self.page()),
            Input::Key(Key::PageDown, _) => self.scroll += self.page(),
            Input::Key(k @ (Key::Up | Key::Down), _)
                if self.drafts[&self.slot].text.contains(&b'\n') =>
            {
                self.drafts
                    .get_mut(&self.slot)
                    .unwrap()
                    .vertical(k == Key::Down);
            }
            Input::Key(Key::Up, _) => self.scroll -= 1,
            Input::Key(Key::Down, _) => self.scroll += 1,
            Input::Key(Key::End, _) => {
                self.follow_tail();
                let d = self.drafts.get_mut(&self.slot).unwrap();
                d.caret = d.text.len();
            }
            _ => self.drafts.get_mut(&self.slot).unwrap().edit(input),
        }
    }
    fn page(&self) -> i64 {
        self.page_rows.max(1) as i64
    }
}
mod paint;
fn plain(s: &str, width: usize) -> Line<'_> {
    Line::plain(s.as_bytes(), width, Label::Off).with_breaks()
}
struct Indent<'a, T>(&'a mut T, &'static [u8]);
impl<T: RowSink> RowSink for Indent<'_, T> {
    fn writer(&mut self, index: usize) -> io::Result<impl Write + '_> {
        let mut w = self.0.writer(index)?;
        w.write_all(self.1)?;
        Ok(w)
    }
}
fn field(
    rows: &mut impl RowSink,
    index: usize,
    width: usize,
    style: &str,
    text: &str,
) -> io::Result<()> {
    let mut row = rows.writer(index)?;
    row.write_all(style.as_bytes())?;
    cell(&mut row, text.as_bytes(), width, false)?;
    row.write_all(RESET.as_bytes())
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "initially empty stores for one terminal view"
)]
fn new_view(
    endpoint: Endpoint,
    mut conn: UnixStream,
    slot: usize,
    demo: bool,
    who: String,
    voice: crate::voice::Voice,
    keymap: bindings::Keymap,
) -> io::Result<View> {
    conn.set_read_timeout(Some(Duration::from_secs(10)))?;
    conn.set_write_timeout(Some(Duration::from_secs(5)))?;
    let mut view = View {
        keymap,
        voice,
        mic: None,
        provider: wire::request(&mut conn, "capabilities", 0, "").unwrap_or_default(),
        conn,
        endpoint,
        jump: None,
        demo,
        slot,
        previous: None,
        reply: None,
        rev: 0,
        meta: vec![],
        pulse_at: None,
        away: Default::default(),
        sample_away: false,
        messages: BTreeMap::new(),
        running: Default::default(),
        drafts: BTreeMap::new(),
        picker: None,
        find: None,
        output: None,
        note: None,
        notice: String::new(),
        offline: String::new(),
        closed: false,
        question: String::new(),
        clipped: false,
        files: true,
        reach: Default::default(),

        scroll: 0,
        refresh: true,
        refresh_on_switch: true,
        seen: 0,
        page_rows: 1,
        jobs: vec![],
        hits: vec![],
        hit: 0,
        selected: None,
        query: String::new(),
        targets: Vec::new(),
        keep: None,
        selection: Default::default(),
        catalog: None,
        menu: Default::default(),
        leader: Default::default(),
        palette: None,
        cursor: None,
        trace: Default::default(),
        hover: None,
        pointer: Default::default(),
        rich: true,
        fold: activity::Folds::new(std::env::var("ROOST_TOOLS").as_deref() != Ok("open")),
        activity: std::env::var("ROOST_ACTIVITY").as_deref() != Ok("off"),
        timed: true,
        project: String::new(),
        who,
        default_agent: identity::configured("ROOST_AGENT", "agent"),
        offset: identity::offset(),
        details: None,
        status: identity::Status::default(),
        styled_draft: Vec::new(),
    };
    view.select(slot);
    // Check the slot and the host before a terminal is taken, without the
    // items. The process that draws asks for those itself, so the one that
    // waits for it holds no copy of the conversation.
    view.rev = u64::MAX;
    view.fetch(false)?;
    (view.rev, view.seen) = (0, 0);
    (view.refresh, view.refresh_on_switch) = (true, true);
    Ok(view)
}
pub fn attach(
    endpoint: Endpoint,
    conn: UnixStream,
    slot: Option<usize>,
    demo: bool,
    voice: crate::voice::Voice,
    browse: bool,
) -> io::Result<()> {
    let keys = bindings::Keys::load()?;
    let terminal = probe()?;
    let view = initial_view(endpoint, conn, slot, demo, voice, browse, &keys)?;
    run_terminal(terminal, move |ctl| panes::run(ctl, view, keys, browse))
}

fn initial_view(
    endpoint: Endpoint,
    mut conn: UnixStream,
    slot: Option<usize>,
    demo: bool,
    voice: crate::voice::Voice,
    browse: bool,
    keys: &bindings::Keys,
) -> io::Result<View> {
    let slot = if let Some(i) = slot {
        i
    } else {
        wire::request(&mut conn, "ensure", 0, if browse { "browse" } else { "" })?
            .parse()
            .map_err(io::Error::other)?
    };
    new_view(
        endpoint,
        conn,
        slot,
        demo,
        identity::configured("ROOST_USER", "you"),
        voice,
        keys.keymap(),
    )
}

pub fn welcome(voice: crate::voice::Voice) -> io::Result<()> {
    let keys = bindings::Keys::load()?;
    run_terminal(probe()?, move |ctl| {
        let Some((view, browse)) = palette::welcome(ctl, &keys, voice)? else {
            return Ok(false);
        };
        panes::run(ctl, view, keys, browse)
    })
}

fn probe() -> io::Result<qat_terminal::Terminal<Terminal>> {
    qat_terminal::probe_with::<Terminal>()?
        .ok_or_else(|| io::Error::other("attach needs a foreground terminal at least 20 × 6"))
}

fn run_terminal(
    terminal: qat_terminal::Terminal<Terminal>,
    run: impl FnOnce(&mut Control<Terminal>) -> io::Result<bool>,
) -> io::Result<()> {
    // SAFETY: only the terminal worker creates helper threads, after fork.
    // The calling CLI is single-threaded with no outstanding stdout lock.
    let failed =
        unsafe { terminal.run(run) }?.ok_or_else(|| io::Error::other("terminal unavailable"))?;
    if failed {
        return Err(io::Error::other("view disconnected"));
    }
    Ok(())
}
