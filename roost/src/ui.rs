//! A disposable view. Drafts, scroll anchors and paint policy belong here.
mod actions;
mod bindings;
mod blocks;
mod chrome;
mod commands;
mod identity;
mod mermaid;
mod message;
mod panes;
mod picker;
mod pointer;
mod reply;
mod selection;
mod table;
mod trace;
mod window;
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
    const ENTER: &'static [u8] = b"\x1b[?1049h\x1b[?25l\x1b[?1002h\x1b[?1006h\x1b[?2004h\x1b[>1u";
    const LEAVE: &'static [u8] =
        b"\x1b[<u\x1b[0m\x1b[?2004l\x1b[?1006l\x1b[?1002l\x1b[?25h\x1b[?1049l";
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
    "Roost    /    keys",
    "Enter  send or steer      Shift/Option-Enter or Ctrl-O  newline",
    "Ctrl-S stash/recover draft    Ctrl-Q queue    / for commands",
    "Ctrl-K record timings     Ctrl-W h help     Drag then Ctrl-Y copy",
    "Ctrl-N    new draft              Ctrl-P    conversations",
    "Tab       next                   Shift-Tab   previous",
    "PgUp/Dn   scroll                 End       follow again",
    "Ctrl-A/E  draft start/end        Ctrl-U    clear draft",
    "Ctrl-C    interrupt turn         Ctrl-D    detach",
    "Ctrl-R/T  older/newer prompt     Esc       close panel",
    "/go N     jump to slot N         Ctrl-]    switch back",
    "Ctrl-G    reply to waiting request   Esc cancel reply",
    "/resume THREAD_ID     open a saved Codex conversation",
    "/allow N    /deny N   answer request N once",
    "/answer N TEXT        separate answers with |",
    "//text                send a literal leading slash",
    "Click slot to pick, name to rename, model for choices",
    "Right-click message for details. F8 for native selection.",
    "Ctrl-W r read/stop · d dictate/finish · a auto-read",
    "F2 / F3 / F4 also work · /voice selects helpers",
    "Ctrl-Y copy      Ctrl-F search history",
    "/find TEXT      /fork [TURN_ID]",
    "/save           /restore        Esc cancel helper",
    "F5 tool folds    F6 split layout    F7 focus pane",
    "F8 native mouse  F9 plain/rich      Ctrl-B fork selection",
    "Ctrl-W l saved threads  Ctrl-P live  Tab attention",
    "Shift-arrows select · Ctrl-W e select entire draft",
    "Ctrl-X edit earlier prompt on a new branch",
    "/me NAME   /name AGENT   Ctrl-L message details",
    "F1    close help",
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
    title: String,
    usage: String,
    agent: String,
    revision: u64,
    queued: usize,
    read: u64,
}
impl Meta {
    fn unread(&self) -> bool {
        self.state == "ready" && self.revision > self.read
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
}
#[expect(
    clippy::disallowed_types,
    reason = "one active transcript plus at most 128 drafts and labels"
)]
struct View {
    voice: crate::voice::Voice,
    mic: Option<(usize, &'static str)>,
    conn: UnixStream,
    demo: bool,
    slot: usize,
    previous: Option<usize>,
    reply: Option<reply::Reply>,
    rev: u64,
    meta: Vec<Meta>,
    messages: BTreeMap<u64, Message>,
    drafts: BTreeMap<usize, Draft>,
    picker: Option<Picker>,
    find: Option<Draft>,
    help: bool,
    notice: String,
    offline: String,
    question: String,
    clipped: bool,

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
    selection: selection::Selection,
    menu: commands::Menu,
    cursor: Option<(usize, usize)>,
    trace: trace::Recorder,
    pointer: pointer::Frame,
    rich: bool,
    fold: bool,
    activity: bool,
    timed: bool,
    who: String,
    default_agent: String,
    offset: i64,
    details: Option<(u64, usize)>,
    status: identity::Status,
    styled_draft: Vec<u8>,
}
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "decode one bounded frame and index at most 512 display items"
)]
impl View {
    fn fetch(&mut self, allow_read: bool) -> io::Result<()> {
        // A legacy host reads the first 0/2 as zero. Use its original format thereafter.
        let started = self.trace.start();
        let mut since = self.rev.to_string();
        if self.timed {
            since.push_str("/2");
        }
        let reply = wire::request(&mut self.conn, "view", self.slot, &since)?;
        let mut parts = reply.split('\0');
        let hdr: Vec<_> = parts.next().unwrap_or("").split('\t').collect();
        self.timed = hdr.get(5) == Some(&"2");
        if hdr.len() != 5 && !self.timed {
            return Err(io::Error::other("invalid view"));
        }
        self.rev = hdr[0].parse().map_err(io::Error::other)?;
        let first: u64 = hdr[1].parse().map_err(io::Error::other)?;
        self.clipped = hdr[2] == "true";
        self.question = hdr[3].to_string();
        self.offline = hdr[4].to_string();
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
                read: 0,
            };
            if let Some(old) = self.meta.get_mut(count) {
                meta.read = old.read;
                *old = meta;
            } else {
                if initial {
                    meta.read = meta.revision;
                }
                self.meta.push(meta);
            }
            count += 1;
        }
        self.meta.truncate(count);
        if self.slot > self.meta.len() {
            return Err(io::Error::other("missing slot"));
        }
        if !self.timed {
            let alias = &self.drafts[&self.slot].legacy_name;
            self.meta[self.slot - 1].agent.clone_from(alias);
        }
        while self
            .messages
            .first_key_value()
            .is_some_and(|(&id, _)| id < first)
        {
            self.messages.pop_first();
        }
        self.selection.retain_from(first);
        if let Some(reply) = &mut self.reply
            && reply.token.is_empty()
        {
            reply.token.clone_from(&self.question);
        }
        let parked = &mut self.drafts.get_mut(&self.slot).unwrap().fold_exceptions;
        for row in parts.filter(|x| !x.is_empty()) {
            let mut fields = row.splitn(if self.timed { 6 } else { 5 }, '\t');
            let observed = if self.timed {
                fields.next().and_then(|s| s.parse().ok()).unwrap_or(0)
            } else {
                0
            };
            let id = fields
                .next()
                .unwrap_or("")
                .parse()
                .map_err(io::Error::other)?;
            let kind = fields.next().unwrap_or("").to_owned();
            let turn = fields.next().unwrap_or("").to_owned();
            let key = fields.next().unwrap_or("").to_owned();
            let body = fields.next().unwrap_or("").to_owned();
            let folded = self.messages.get(&id).map_or_else(
                || {
                    matches!(kind.as_str(), "tool" | "command" | "files" | "web")
                        && (self.fold ^ parked.binary_search(&id).is_ok())
                },
                |m| m.folded,
            );
            self.selection.invalidate(id);
            self.trace.source(self.slot, id, &kind, &body);
            self.messages.insert(
                id,
                Message {
                    observed,
                    kind,
                    key,
                    turn,
                    body,
                    cols: 0,
                    height: 0,
                    styled: Vec::new(),
                    folded,
                },
            );
        }
        parked.clear();
        if self.meta[self.slot - 1].state == "ready" {
            if allow_read
                && !self.refresh_on_switch
                && self.drafts[&self.slot].auto
                && self.hits.is_empty()
                && self.jobs.is_empty()
                && self
                    .messages
                    .last_key_value()
                    .is_some_and(|(&id, m)| m.kind == "agent" && id > self.seen)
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
        if let Some(old) = self.drafts.get_mut(&self.slot) {
            if self.slot != n {
                self.previous = Some(self.slot);
            }
            old.selection = self.selected;
            old.fold_exceptions.clear();
            old.fold_exceptions.extend(
                self.messages
                    .iter()
                    .filter(|(_, m)| m.tool() && m.folded != self.fold)
                    .map(|(&id, _)| id),
            );
        }
        self.scroll = 0;
        self.menu = Default::default();
        self.selection = Default::default();
        self.targets.clear();
        self.pointer = Default::default();
        self.picker = None;
        self.help = false;
        self.selected = self.drafts.entry(n).or_default().selection;
        self.details = None;
        self.find = None;
        self.hits.clear();
        self.jobs
            .retain(|j| !matches!(j.task, Task::Search | Task::Catalog | Task::Recent));
        self.messages.clear();
        self.slot = n;
        self.rev = 0;
        self.seen = 0;
        self.refresh_on_switch = true;
        self.refresh = true;
    }
    fn command(&mut self, op: &str, arg: &str) -> bool {
        self.refresh = true;
        match wire::request(
            &mut self.conn,
            if op == "resume" { "open" } else { op },
            self.slot,
            arg,
        ) {
            Ok(reply) => {
                if matches!(op, "new" | "resume" | "fork" | "before")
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
        if !self.help
            && self.details.is_none()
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
        if !matches!(input, Input::Byte(25) | Input::Key(Key::F(2), _)) {
            self.selection.clear_draft();
        }
        if matches!(input, Input::Key(Key::Escape, _)) {
            self.selection = Default::default();
        }
        let count = self.meta.len();
        self.notice.clear();
        if matches!(input, Input::Key(Key::F(1), _)) {
            self.help = !self.help;
            self.picker = None;
            return;
        }
        if self.help {
            if matches!(input, Input::Key(Key::Escape, _) | Input::Byte(10 | 13)) {
                self.help = false
            }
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
        if self.tool_key(input) || self.command_key(input) {
            return;
        }
        match input {
            Input::Key(Key::F(5), _) => {
                self.fold = !self.fold;
                for d in self.drafts.values_mut() {
                    d.fold_exceptions.clear();
                }
                for m in self.messages.values_mut() {
                    if m.tool() && m.folded != self.fold {
                        m.toggle();
                    }
                }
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
                    let prompt = m.body.clone();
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
            Input::Key(Key::Escape, _) => {
                self.selected = None;
            }
            Input::Byte(6) => self.find = Some(Draft::default()),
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
            Input::Byte(16) => self.picker = Some(Picker::live(self.slot)),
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
            Input::Key(Key::PageUp, _) => self.scroll -= self.page(),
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
                let d = self.drafts.get_mut(&self.slot).unwrap();
                d.anchor = None;
                d.caret = d.text.len();
                self.scroll = 0
            }
            _ => self.drafts.get_mut(&self.slot).unwrap().edit(input),
        }
    }
    fn page(&self) -> i64 {
        self.page_rows.max(1) as i64
    }

    fn paint(&mut self, mut rows: impl RowSink, size: Size, focus: bool) -> io::Result<()> {
        self.targets.clear();
        let h = size.rows.max(1);
        let w = size.cols.clamp(1, 1024);
        let old_skip = self.pointer.skip;
        if self.pointer.w != w {
            self.selection.expire();
        }
        self.cursor = None;
        self.pointer = pointer::Frame {
            w,
            h,
            ..Default::default()
        };

        if h < 6 || w < 20 {
            field(&mut rows, 0, w, GOLD, "Resize terminal")?
        } else if self.help {
            for (i, line) in HELP.iter().take(h).enumerate() {
                field(&mut rows, i, w, if i == 0 { TEAL } else { RESET }, line)?;
            }
        } else if let Some((id, offset)) = self.details {
            self.draw_details(&mut rows, id, offset, w, h)?;
        } else if !self.hits.is_empty() {
            self.render_hit(&mut rows, w, h)?;
        } else if let Some(p) = &mut self.picker {
            p.draw(&self.meta, &self.drafts, &mut rows, w, h, self.activity)?;
        } else {
            let d = self.drafts.get_mut(&self.slot).unwrap();
            if focus
                && d.anchor.is_none()
                && self.scroll >= 0
                && self.find.is_none()
                && self.reply.is_none()
            {
                let current = &mut self.meta[self.slot - 1];
                current.read = current.revision;
            }
            let m = &self.meta[self.slot - 1];
            let agent = m.recipient(&self.default_agent);
            let observing = matches!(m.state.as_str(), "following" | "ended");
            let accent = identity::accent(self.slot);
            let bars = chrome::Bars {
                meta: &self.meta,
                slot: self.slot,
                agent,
                who: &self.who,
                status: &self.status.line,
                demo: self.demo,
                auto: d.auto,
                voice: self.voice,
                activity: self.activity,
                online: self.offline.is_empty(),
                focus,
                interactive: self.find.is_none() && self.reply.is_none(),
            };
            bars.paint(&mut rows, 0, w, &mut self.pointer.chrome)?;
            let finding = self.find.is_some();
            let replying = self.reply.is_some();
            let stale = self
                .reply
                .as_ref()
                .is_some_and(|r| r.token != self.question || self.question == "0");
            let stashed = d.stash_len();
            let menu = self.menu.visible(d, focus && !finding && !replying);
            let active = self.reply.as_mut().map_or(d, |r| &mut r.editor);
            let mut anchor = active.anchor;
            let editor = self.find.as_mut().unwrap_or(active);
            let selected_draft = self.selection.draft(&editor.text);
            editor.text.push(b' ');
            let (mut draft, range) = message::editable(
                &editor.text,
                w - 3,
                selected_draft
                    .clone()
                    .unwrap_or(editor.caret..editor.caret + 1),
                self.rich,
                &mut self.styled_draft,
            );
            let (caret_row, caret_col) = Draft::cursor(&draft, range.start, w - 3);
            let dh = draft.count().min((h / 3).clamp(1, 6));
            let skip = if self.selection.dragging() || selected_draft.is_some() {
                old_skip.min(draft.count() - dh)
            } else {
                (caret_row + 1).saturating_sub(dh)
            };
            if selected_draft.is_some() {
                draft.select(range);
            } else if focus && (skip..skip + dh).contains(&caret_row) {
                self.cursor = Some((h - dh + caret_row - skip, 4 + caret_col));
            }
            self.pointer.first = h - dh;
            self.pointer.skip = skip;
            let visible = h - 3 - dh;
            let menu_height = menu.height(visible);
            let visible = visible - menu_height;
            self.page_rows = visible;
            if visible == 0 {
                // Only the menu fits above the composer.
            } else if self.messages.is_empty() {
                field(
                    &mut rows,
                    2.min(visible),
                    w,
                    DIM,
                    if observing {
                        "   Read only · waiting for recorded messages"
                    } else {
                        "   Write a message to begin.  F1 for keys."
                    },
                )?;
            } else {
                let mut page =
                    window::Page::new(&mut self.messages, w - 2, self.rich, &mut self.trace);
                let (first, offset, following) = page.locate(anchor, self.scroll, visible);
                anchor = (!following).then_some((first, offset));
                {
                    let mut row = 1;
                    for (&id, msg) in self.messages.range(first..) {
                        let start = row;
                        let skip = if id == first { offset } else { 0 };
                        if skip == 0 {
                            let style = match msg.kind.as_str() {
                                "you" => BLUE,
                                "agent" => accent,
                                "error" | "request" => GOLD,
                                _ => DIM,
                            };
                            let marker = if self.selected == Some(id) {
                                "›"
                            } else {
                                " "
                            };
                            let speaker = match msg.kind.as_str() {
                                "you" => &self.who,
                                "agent" => agent,
                                _ => &msg.kind,
                            };
                            let clock = identity::clock(msg.observed, self.offset);
                            let heading = if msg.folded {
                                format!(
                                    "{marker} ▸ {speaker}  {clock}  folded  {}",
                                    msg.body.lines().next().unwrap_or("")
                                )
                            } else {
                                let icon = if msg.tool() { " ▾" } else { "" };
                                format!("{marker} {speaker}{icon}  {clock}")
                            };
                            field(&mut rows, row, w, style, &heading)?;
                            row += 1;
                        }
                        if msg.folded || row > visible {
                            self.targets.push((start + 1, row, id, skip));
                            if row > visible {
                                break;
                            }
                            continue;
                        }
                        let off = skip.saturating_sub(1);
                        if off < msg.height {
                            row += self.selection.line(id, msg).paint_rows(
                                &mut Indent(&mut rows, b"  "),
                                off,
                                row,
                                (visible + 1 - row).min(msg.height - off),
                            )?;
                        }
                        self.targets.push((start + 1, row, id, skip));
                        row += 1;
                        if row > visible {
                            break;
                        }
                    }
                }
            }
            menu.draw(&mut rows, w, visible + 1, menu_height)?;
            self.scroll = 0;
            let status = if !self.offline.is_empty() {
                self.offline.clone()
            } else if !self.notice.is_empty() {
                self.notice.clone()
            } else if stale {
                "Request closed · Esc back".into()
            } else if finding {
                "Find in history · Enter search · Esc back".into()
            } else if replying {
                format!("Request {} waiting", self.question)
            } else if let Some(j) = self.jobs.last() {
                j.label().into()
            } else if editor.overflow {
                "Draft too large · Ctrl-U to clear".into()
            } else if self.question != "0" {
                format!("Request {} waiting · see instructions above", self.question)
            } else if anchor.is_some() {
                "Reading history · End to follow".into()
            } else if self.clipped {
                "Recent items only · older entries evicted".into()
            } else if m.thread.is_empty() {
                "New conversation".into()
            } else {
                m.usage.clone()
            };
            let status = if let Some((slot, label)) = self.mic {
                if self.notice.is_empty() {
                    format!("Mic #{slot} · {label}")
                } else {
                    format!("Mic #{slot} · {status}")
                }
            } else {
                status
            };
            let status = if stashed > 0 {
                format!("{stashed} stashed  {status}")
            } else {
                status
            };
            let status = if self.trace.active() {
                format!("● REC  {status}")
            } else {
                status
            };
            field(
                &mut rows,
                h - dh - 2,
                w,
                if !self.notice.is_empty() || self.question != "0" {
                    GOLD
                } else if focus {
                    accent
                } else {
                    DIM
                },
                &if finding {
                    format!("  Find  ─  {status}")
                } else {
                    let target = if observing {
                        format!("  Read only · {agent}")
                    } else if replying {
                        format!("  Reply #{0} {agent}", self.slot)
                    } else if w < 45 {
                        format!(" #{} {agent}", self.slot)
                    } else {
                        format!("  Message {agent}  · #{}", self.slot)
                    };
                    let target = if !observing && !status.is_empty() && target.len() > w / 2 {
                        let mut label = Vec::new();
                        cell(
                            &mut label,
                            format!(" #{} {agent}", self.slot).as_bytes(),
                            w / 2,
                            false,
                        )?;
                        String::from_utf8(label).map_err(io::Error::other)?
                    } else {
                        target
                    };
                    if status.is_empty() {
                        target
                    } else {
                        format!("{target}  ─  {status}")
                    }
                },
            )?;
            draft.paint_rows(
                &mut Indent(
                    &mut rows,
                    if focus {
                        " ▌ ".as_bytes()
                    } else {
                        " │ ".as_bytes()
                    },
                ),
                skip,
                h - 1 - dh,
                dh,
            )?;
            editor.text.pop();
            active.anchor = anchor;
            self.pointer.bar = if !focus {
                "  F7 focus   F6 layout"
            } else if finding {
                "  Esc cancel search"
            } else if replying {
                "  Esc cancel reply   ·   Your message draft is separate"
            } else {
                ""
            };
            if self.pointer.bar.is_empty() {
                bars.paint(&mut rows, h - 1, w, &mut self.pointer.chrome)?;
            } else {
                field(&mut rows, h - 1, w, DIM, self.pointer.bar)?;
            }
        }
        Ok(())
    }
}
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
    conn: UnixStream,
    slot: usize,
    demo: bool,
    who: String,
    voice: crate::voice::Voice,
) -> io::Result<View> {
    conn.set_read_timeout(Some(Duration::from_secs(10)))?;
    conn.set_write_timeout(Some(Duration::from_secs(5)))?;
    let mut view = View {
        voice,
        mic: None,
        conn,
        demo,
        slot,
        previous: None,
        reply: None,
        rev: 0,
        meta: vec![],
        messages: BTreeMap::new(),
        drafts: BTreeMap::new(),
        picker: None,
        find: None,
        help: false,
        notice: String::new(),
        offline: String::new(),
        question: String::new(),
        clipped: false,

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
        selection: Default::default(),
        menu: Default::default(),
        cursor: None,
        trace: Default::default(),
        pointer: Default::default(),
        rich: true,
        fold: std::env::var("ROOST_TOOLS").as_deref() != Ok("open"),
        activity: std::env::var("ROOST_ACTIVITY").as_deref() != Ok("off"),
        timed: true,
        who,
        default_agent: identity::configured("ROOST_AGENT", "agent"),
        offset: identity::offset(),
        details: None,
        status: identity::Status::default(),
        styled_draft: Vec::new(),
    };
    view.select(slot);
    view.fetch(false)?;
    Ok(view)
}
pub fn attach(
    mut conn: UnixStream,
    slot: Option<usize>,
    demo: bool,
    voice: crate::voice::Voice,
) -> io::Result<()> {
    let keys = bindings::Keys::load()?;
    let terminal = qat_terminal::probe_with::<Terminal>()?
        .ok_or_else(|| io::Error::other("attach needs a foreground terminal at least 20 × 6"))?;
    let slot = if let Some(i) = slot {
        i
    } else {
        wire::request(&mut conn, "ensure", 0, "")?
            .parse()
            .map_err(io::Error::other)?
    };
    let view = new_view(
        conn,
        slot,
        demo,
        identity::configured("ROOST_USER", "you"),
        voice,
    )?;
    // SAFETY: only the terminal worker creates helper threads, after fork.
    // The calling CLI is single-threaded with no outstanding stdout lock.
    let failed = unsafe { terminal.run(move |ctl| panes::run(ctl, view, keys)) }?
        .ok_or_else(|| io::Error::other("terminal unavailable"))?;
    if failed {
        return Err(io::Error::other("view disconnected"));
    }
    Ok(())
}
