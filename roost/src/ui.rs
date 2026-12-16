//! A disposable view. Drafts, scroll anchors and paint policy belong here.
mod actions;
mod message;
mod panes;
mod picker;
use crate::{
    job::{Job, Task},
    model::PROMPT,
    wire,
};
use picker::Picker;
use qat_terminal::{
    Control, Event, Profile, Size, Watch,
    input::{Button, Decoder, Input, Key},
};
use qat_view::{
    rows::{Label, Line, RowSink, cell},
    screen::CachedScreen,
    viewport::Viewport,
};
use std::{
    collections::BTreeMap,
    io::{self, Write},
    os::unix::{io::AsRawFd, net::UnixStream},
    time::{Duration, Instant},
};

struct Terminal;
impl Profile for Terminal {
    const ENTER: &'static [u8] = b"\x1b[?1049h\x1b[?25l\x1b[?1000h\x1b[?1006h\x1b[?2004h";
    const LEAVE: &'static [u8] = b"\x1b[0m\x1b[?2004l\x1b[?1006l\x1b[?1000l\x1b[?25h\x1b[?1049l";
    const END: &'static [u8] = &[28];
    const SUSPEND: Option<u8> = Some(26);
    const MIN: Size = Size { rows: 6, cols: 20 };
    const DEADLINE_MS: u32 = 2000;
}
const TEAL: &str = "\x1b[1;38;5;79m";
const GOLD: &str = "\x1b[1;38;5;215m";
const BLUE: &str = "\x1b[1;38;5;111m";
const DIM: &str = "\x1b[38;5;245m";
const RESET: &str = "\x1b[0m";
const HELP: &[&str] = &[
    "Roost    /    keys",
    "Enter     send or steer          Ctrl-O    newline",
    "Ctrl-N    new draft              Ctrl-P    conversations",
    "Tab       next                   Shift-Tab   previous",
    "PgUp/Dn   scroll                 End       follow again",
    "Ctrl-A/E  draft start/end        Ctrl-U    clear draft",
    "Ctrl-C    interrupt turn         Ctrl-D    detach",
    "Ctrl-R/T  older/newer prompt     Esc       close panel",
    "/go N     jump to slot N         Ctrl-G    next waiting",
    "/resume THREAD_ID     open a saved Codex conversation",
    "/allow N    /deny N   answer request N once",
    "/answer N TEXT        separate answers with |",
    "//text                send a literal leading slash",
    "Shift-drag to select in terminals with mouse override.",
    "F2 read/stop     F3 dictate/finish    F4 auto-read",
    "Ctrl-Y copy      Ctrl-F search history",
    "/find TEXT      /name TITLE     /fork [TURN_ID]",
    "/save           /restore        Esc cancel helper",
    "F5 tool folds    F6 split layout    F7 focus pane",
    "F8 native mouse  F9 plain/rich      Ctrl-B fork selection",
    "F10 saved threads   Ctrl-P filter live conversations",
    "Ctrl-X edit earlier prompt on a new branch",
    "F1    close help",
];

#[expect(
    clippy::disallowed_types,
    reason = "move the draft out of the editor while browsing submitted prompts"
)]
struct Scratch {
    text: Vec<u8>,
    caret: usize,
    overflow: bool,
    pasted: bool,
    resume_id: bool,
}
#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "draft, scratch and up to 32 history entries per visited slot, each group capped at 128 KiB"
)]
struct Draft {
    text: Vec<u8>,
    caret: usize,
    anchor: Option<(u64, usize)>,
    history: Vec<Vec<u8>>,
    recall: usize,
    scratch: Option<Scratch>,
    pasted: bool,
    resume_id: bool,
    overflow: bool,
    auto: bool,
}
impl Draft {
    fn restore_scratch(&mut self) {
        self.recall = 0;
        if let Some(s) = self.scratch.take() {
            self.text = s.text;
            self.caret = s.caret;
            self.overflow = s.overflow;
            self.pasted = s.pasted;
            self.resume_id = s.resume_id;
        } else {
            self.caret = 0;
            self.pasted = false;
            self.resume_id = false;
            self.overflow = false;
        }
    }
    fn remember(&mut self) {
        let sent = std::mem::take(&mut self.text);
        self.restore_scratch();
        if self.history.last() == Some(&sent) {
            return;
        }
        while self.history.len() >= 32
            || self.history.iter().map(|s| s.len()).sum::<usize>() + sent.len() > PROMPT
        {
            self.history.remove(0);
        }
        self.history.push(sent);
    }
    fn recall(&mut self, older: bool) {
        if older && self.recall < self.history.len() {
            if self.recall == 0 {
                self.scratch = Some(Scratch {
                    text: std::mem::take(&mut self.text),
                    caret: self.caret,
                    overflow: self.overflow,
                    pasted: self.pasted,
                    resume_id: self.resume_id,
                });
            }
            self.recall += 1;
        } else if !older && self.recall > 0 {
            self.recall -= 1;
        } else {
            return;
        }
        if self.recall == 0 {
            self.restore_scratch();
            return;
        } else {
            self.text
                .clone_from(&self.history[self.history.len() - self.recall]);
        }
        self.caret = self.text.len();
        self.overflow = false;
        self.pasted = true;
        self.resume_id = false;
    }
    fn vertical(&mut self, down: bool) {
        let line_start = |pos| {
            self.text[..pos]
                .iter()
                .rposition(|&b| b == b'\n')
                .map_or(0, |n| n + 1)
        };
        let line_end = |pos| {
            self.text[pos..]
                .iter()
                .position(|&b| b == b'\n')
                .map_or(self.text.len(), |n| n + pos)
        };
        let start = line_start(self.caret);
        let column = self.text[start..self.caret]
            .iter()
            .filter(|b| **b & 0xc0 != 0x80)
            .count();
        let to = if down {
            let end = line_end(self.caret);
            if end == self.text.len() {
                return;
            }
            end + 1
        } else {
            if start == 0 {
                return;
            }
            line_start(start - 1)
        };
        let end = line_end(to);
        self.caret = (to..end)
            .filter(|i| self.text[*i] & 0xc0 != 0x80)
            .nth(column)
            .unwrap_or(end);
    }

    fn previous(&self) -> usize {
        let mut i = self.caret.saturating_sub(1);
        while i > 0 && self.text[i] & 0xc0 == 0x80 {
            i -= 1
        }
        i
    }
    fn next(&self) -> usize {
        let mut i = (self.caret + 1).min(self.text.len());
        while i < self.text.len() && self.text[i] & 0xc0 == 0x80 {
            i += 1
        }
        i
    }
    fn edit(&mut self, input: Input) {
        match input {
            Input::Key(Key::Left, _) => self.caret = self.previous(),
            Input::Key(Key::Right, _) => self.caret = self.next(),
            Input::Key(Key::Home, _) | Input::Byte(1) => self.caret = 0,
            Input::Byte(5) => self.caret = self.text.len(),
            Input::Byte(18) => self.recall(true),
            Input::Byte(20) => self.recall(false),
            Input::Byte(21) => {
                self.recall = 0;
                self.scratch = None;
                self.text.clear();
                self.caret = 0;
                self.overflow = false;
                self.pasted = false
            }
            Input::Byte(8 | 127) if self.caret > 0 => {
                let prev = self.previous();
                self.text.drain(prev..self.caret);
                self.caret = prev;
            }
            Input::Key(Key::Delete, _) => {
                let next = self.next();
                self.text.drain(self.caret..next);
            }
            Input::PasteStart => {
                // Pasting an ID after an explicitly typed /resume is useful.
                // Never execute approvals supplied through a paste.
                self.pasted = true;
                self.resume_id = self.text == b"/resume " && self.caret == self.text.len();
            }
            Input::Pasted(13) => self.insert(b'\n'),
            Input::Byte(15) => self.insert(b'\n'),
            Input::Byte(b @ 32..=255) | Input::Pasted(b @ (32..=255 | 9 | 10)) => self.insert(b),
            _ => {}
        }
        if self.text.is_empty() && input != Input::PasteStart {
            self.pasted = false
        }
    }
    fn insert(&mut self, b: u8) {
        if self.text.len() == PROMPT {
            self.overflow = true;
            return;
        }
        self.text.insert(self.caret, b);
        self.caret += 1;
    }
}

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
}
#[expect(
    clippy::disallowed_types,
    reason = "visible slot only, host bounds its history and item size"
)]
struct Message {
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
    conn: UnixStream,
    demo: bool,
    slot: usize,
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
    targets: Vec<(usize, usize, u64)>,
    rich: bool,
    fold: bool,
}
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "decode one bounded frame and index at most 512 display items"
)]
impl View {
    fn fetch(&mut self) -> io::Result<()> {
        let reply = wire::request(&mut self.conn, "view", self.slot, &self.rev.to_string())?;
        let mut parts = reply.split('\0');
        let hdr: Vec<_> = parts.next().unwrap_or("").split('\t').collect();
        if hdr.len() != 5 {
            return Err(io::Error::other("invalid view"));
        }
        self.rev = hdr[0].parse().map_err(io::Error::other)?;
        let first: u64 = hdr[1].parse().map_err(io::Error::other)?;
        self.clipped = hdr[2] == "true";
        self.question = hdr[3].to_string();
        self.offline = hdr[4].to_string();
        self.meta.clear();
        for row in parts.by_ref() {
            if row.is_empty() {
                break;
            }
            let mut fields = row.split('\t').map(str::to_owned);
            let mut field = || fields.next().unwrap_or_default();
            self.meta.push(Meta {
                state: field(),
                thread: field(),
                model: field(),
                title: field(),
                usage: field(),
            });
        }
        if self.slot > self.meta.len() {
            return Err(io::Error::other("missing slot"));
        }
        self.messages.retain(|id, _| *id >= first);
        for row in parts.filter(|x| !x.is_empty()) {
            let mut fields = row.splitn(5, '\t');
            let id = fields
                .next()
                .unwrap_or("")
                .parse()
                .map_err(io::Error::other)?;
            let kind = fields.next().unwrap_or("").to_owned();
            let turn = fields.next().unwrap_or("").to_owned();
            let key = fields.next().unwrap_or("").to_owned();
            let body = fields.next().unwrap_or("").to_owned();
            let folded = self.messages.get(&id).map_or(
                self.fold && matches!(kind.as_str(), "tool" | "command" | "files" | "web"),
                |m| m.folded,
            );
            self.messages.insert(
                id,
                Message {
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
        if self.meta[self.slot - 1].state == "ready" {
            if !self.refresh_on_switch
                && self.drafts[&self.slot].auto
                && self.hits.is_empty()
                && self.jobs.is_empty()
                && self
                    .messages
                    .last_key_value()
                    .is_some_and(|(&id, m)| m.kind == "agent" && id > self.seen)
            {
                let selected = self.selected.take();
                self.start_job(Task::Read, "");
                self.selected = selected;
            }
            self.seen = self.rev;
        }
        self.refresh = false;
        self.refresh_on_switch = false;
        Ok(())
    }
    fn select(&mut self, n: usize) {
        self.picker = None;
        self.help = false;
        self.selected = None;
        self.find = None;
        self.hits.clear();
        self.jobs.retain(|j| j.task != Task::Search);
        self.messages.clear();
        self.slot = n;
        self.rev = 0;
        self.seen = 0;
        self.refresh_on_switch = true;
        self.refresh = true;
        self.drafts.entry(n).or_default();
    }
    fn command(&mut self, op: &str, arg: &str) -> bool {
        self.refresh = true;
        match wire::request(&mut self.conn, op, self.slot, arg) {
            Ok(reply) => {
                if matches!(op, "new" | "resume" | "fork" | "before")
                    && let Ok(n) = reply.parse()
                {
                    self.select(n)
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
    fn send(&mut self) {
        let slot = self.slot;
        let d = &self.drafts[&slot];
        if d.overflow {
            self.notice = "Paste too large · Ctrl-U to clear".into();
            return;
        }
        let Ok(s) = std::str::from_utf8(&d.text) else {
            self.notice = "Invalid UTF-8 in draft".into();
            return;
        };
        if s.trim().is_empty() {
            return;
        }
        let mut op = "send";
        let mut value = s;
        if !d.pasted
            && let Some(n) = s.strip_prefix("/go ")
        {
            let Ok(target) = n.trim().parse::<usize>() else {
                self.notice = "Expected /go SLOT".into();
                return;
            };
            if !(1..=self.meta.len()).contains(&target) {
                self.notice = "No such slot".into();
                return;
            }
            let d = self.drafts.get_mut(&slot).unwrap();
            d.text.clear();
            d.caret = 0;
            self.select(target);
            return;
        }
        if !d.pasted && matches!(s, "/save" | "/restore" | "/fork") {
            op = &s[1..];
            value = "";
        } else if !d.pasted
            && let Some((cmd, arg)) = s.split_once(' ')
            && matches!(cmd, "/find" | "/name" | "/fork")
        {
            op = &cmd[1..];
            value = arg.trim();
            if value.is_empty() {
                self.notice = "Missing argument".into();
                return;
            }
        } else if !d.pasted && s.starts_with("//") {
            value = &s[1..]
        } else if (!d.pasted || d.resume_id)
            && let Some(id) = s.strip_prefix("/resume ")
        {
            op = "resume";
            value = id.trim()
        } else if !d.pasted
            && ["/allow ", "/deny ", "/answer "]
                .iter()
                .any(|p| s.starts_with(p))
        {
            op = "answer";
            value = &s[1..]
        }
        let value = value.to_owned();
        let op = op.to_owned();
        let accepted = if op == "find" {
            self.start_job(Task::Search, &value)
        } else {
            self.command(&op, &value)
        };
        if accepted {
            let d = self.drafts.get_mut(&slot).unwrap();
            if op == "send" {
                d.remember()
            } else {
                d.text.clear();
                d.restore_scratch();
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
        if self.picker_key(input) {
            return;
        }
        if self.tool_key(input) {
            return;
        }
        match input {
            Input::Key(Key::F(5), _) => {
                self.fold = !self.fold;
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
                    self.drafts.get_mut(&self.slot).unwrap().anchor = None;
                } else {
                    self.notice = "No requests waiting".into();
                }
            }
            Input::Byte(16) => self.picker = Some(Picker::live(self.slot)),
            Input::Byte(9) => self.select(self.slot % count + 1),
            Input::Key(Key::BackTab, _) => self.select((self.slot + count - 2) % count + 1),
            Input::Byte(10 | 13) => self.send(),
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
            Input::Mouse(m) => match m.button {
                Button::Left if m.kind == qat_terminal::input::MouseKind::Press => {
                    let row = usize::from(m.row);
                    if let Some(&(_, _, id)) = self
                        .targets
                        .iter()
                        .find(|(a, b, _)| (*a..=*b).contains(&row))
                    {
                        self.selected = Some(id);
                        if let Some(msg) = self.messages.get_mut(&id) {
                            msg.toggle();
                            self.notice = format!("{}  ·  ^Y copy  F2 read  ^B fork", msg.key);
                        }
                    }
                }
                Button::WheelUp => self.scroll -= 3,
                Button::WheelDown => self.scroll += 3,
                _ => {}
            },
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

        if h < 6 || w < 20 {
            field(&mut rows, 0, w, GOLD, "Resize terminal")?
        } else if self.help {
            for (i, line) in HELP.iter().take(h).enumerate() {
                field(&mut rows, i, w, if i == 0 { TEAL } else { RESET }, line)?;
            }
        } else if !self.hits.is_empty() {
            self.render_hit(&mut rows, w, h)?;
        } else if let Some(p) = &self.picker {
            p.draw(&self.meta, &mut rows, w, h)?;
        } else {
            let m = &self.meta[self.slot - 1];
            let d = self.drafts.get_mut(&self.slot).unwrap();
            let name = if self.demo { "demo" } else { "roost" };
            let voice = if d.auto { " ♪" } else { "" };
            let working = self
                .meta
                .iter()
                .filter(|r| matches!(r.state.as_str(), "working" | "sending"))
                .count();
            let waiting = self.meta.iter().filter(|r| r.state == "input").count();
            let label = if self.offline.is_empty() {
                &m.state
            } else {
                "offline"
            };
            let head = format!(
                " {name}{voice}  {}/{}  ·  {label}  ·  {working} active  {waiting} waiting    {}  {}",
                self.slot,
                self.meta.len(),
                m.model,
                m.title
            );
            field(
                &mut rows,
                0,
                w,
                if !focus {
                    DIM
                } else if waiting > 0 {
                    GOLD
                } else {
                    TEAL
                },
                &head,
            )?;
            let finding = self.find.is_some();
            let mut anchor = d.anchor;
            let editor = self.find.as_mut().unwrap_or(d);
            editor.text.push(b' ');
            let mut draft = Line::plain(&editor.text, w - 3, Label::Off).with_breaks();
            if focus {
                draft.select(editor.caret..editor.caret + 1);
            }
            let dh = draft.count().min((h / 3).clamp(1, 6));
            let skip = (draft.row(editor.caret) + 1).saturating_sub(dh);
            let visible = h - 3 - dh;
            self.page_rows = visible;
            if self.messages.is_empty() {
                field(
                    &mut rows,
                    2,
                    w,
                    DIM,
                    "   Write a message to begin.  F1 for keys.",
                )?;
            } else {
                let mut total = 0;
                let mut starts = Vec::with_capacity(self.messages.len());
                let mut anchored = 0;
                for (&id, msg) in &mut self.messages {
                    starts.push(total);
                    msg.prepare(w - 2, self.rich);
                    if let Some((at, row)) = anchor
                        && at == id
                    {
                        anchored = total + row.min(msg.height + 1)
                    }
                    total += msg.height + 2;
                }
                let viewport = Viewport {
                    starts: &starts,
                    total,
                    height: visible,
                };
                let at = if anchor.is_some() {
                    anchored
                } else {
                    viewport.bottom()
                };
                let top = viewport.scroll(at, self.scroll).min(viewport.bottom());
                if let Some((first, offset)) = viewport.locate(top) {
                    anchor = if top < viewport.bottom() {
                        Some((*self.messages.keys().nth(first).unwrap(), offset))
                    } else {
                        None
                    };
                    let mut row = 1;
                    for (index, (&id, msg)) in self.messages.iter().enumerate().skip(first) {
                        let start = row;
                        let skip = top.saturating_sub(starts[index]);
                        if skip == 0 {
                            let style = match msg.kind.as_str() {
                                "you" => BLUE,
                                "agent" => TEAL,
                                "error" | "request" => GOLD,
                                _ => DIM,
                            };
                            let marker = if self.selected == Some(id) {
                                "›"
                            } else {
                                " "
                            };
                            let fold = if msg.folded {
                                "  ▸ folded"
                            } else if msg.tool() {
                                "  ▾"
                            } else {
                                ""
                            };
                            field(
                                &mut rows,
                                row,
                                w,
                                style,
                                &format!("{marker} {}{fold}", msg.kind),
                            )?;
                            row += 1;
                        }
                        if row > visible {
                            break;
                        }
                        let off = skip.saturating_sub(1);
                        if off < msg.height {
                            row += msg.line().paint_rows(
                                &mut Indent(&mut rows, b"  "),
                                off,
                                row,
                                (visible + 1 - row).min(msg.height - off),
                            )?;
                        }
                        self.targets.push((start + 1, row, id));
                        row += 1;
                        if row > visible {
                            break;
                        }
                    }
                }
            }
            self.scroll = 0;
            let status = if !self.offline.is_empty() {
                self.offline.clone()
            } else if !self.notice.is_empty() {
                self.notice.clone()
            } else if finding {
                "Find in history · Enter search · Esc back".into()
            } else if let Some(j) = self.jobs.last() {
                j.task.name().into()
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
                if m.usage.is_empty() {
                    m.thread.clone()
                } else {
                    format!("{}   {}", m.usage, m.thread)
                }
            };
            field(
                &mut rows,
                h - dh - 2,
                w,
                if !self.notice.is_empty() || self.question != "0" {
                    GOLD
                } else {
                    DIM
                },
                &format!("  ─  {status}"),
            )?;
            draft.paint_rows(
                &mut Indent(&mut rows, " › ".as_bytes()),
                skip,
                h - 1 - dh,
                dh,
            )?;
            editor.text.pop();
            self.drafts.get_mut(&self.slot).unwrap().anchor = anchor;
            field(
                &mut rows,
                h - 1,
                w,
                DIM,
                if !focus {
                    "  F7 focus · F6 layout"
                } else if w < 83 {
                    "  ^P pick   ^D detach   F7 focus   F1 help"
                } else {
                    "  ^P pick   ^N new   ^D detach   ^G waiting   ^F find   F2 read   F3 dictate   F6 split   F1 help"
                },
            )?;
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
fn new_view(conn: UnixStream, slot: usize, demo: bool) -> io::Result<View> {
    conn.set_read_timeout(Some(Duration::from_secs(10)))?;
    conn.set_write_timeout(Some(Duration::from_secs(5)))?;
    let mut view = View {
        conn,
        demo,
        slot,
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
        rich: true,
        fold: false,
    };
    view.select(slot);
    view.fetch()?;
    Ok(view)
}
pub fn attach(mut conn: UnixStream, slot: Option<usize>, demo: bool) -> io::Result<()> {
    let terminal = qat_terminal::probe_with::<Terminal>()?
        .ok_or_else(|| io::Error::other("attach needs a foreground terminal at least 20 × 6"))?;
    let slot = if let Some(i) = slot {
        i
    } else {
        wire::request(&mut conn, "ensure", 0, "")?
            .parse()
            .map_err(io::Error::other)?
    };
    let view = new_view(conn, slot, demo)?;
    // SAFETY: only the terminal worker creates helper threads, after fork.
    // The calling CLI is single-threaded with no outstanding stdout lock.
    let failed = unsafe { terminal.run(move |ctl| panes::run(ctl, view)) }?
        .ok_or_else(|| io::Error::other("terminal unavailable"))?;
    if failed {
        return Err(io::Error::other("view disconnected"));
    }
    Ok(())
}
