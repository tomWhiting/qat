use std::io::{self, Read, Write};
use std::ops::Range;
use std::os::fd::AsRawFd;
use std::path::Path;
use std::time::{Duration, Instant};

use kks_reader::source::{ClipboardCommand, Source};
use qat_terminal::input::{Button, Decoder, Input, Key, MouseKind};
use qat_terminal::{Control, Event, Size, Watch};
use qat_view::rows::{Label, Line, RowSink};
use qat_view::screen::Screen;
use qat_view::viewport::Viewport;

use crate::audio::{Mic, Player, Recognition};
use crate::keep::{self, Link};
use crate::messages::{Action, Browser, Message};
use crate::realtime::{Backend, Event as VoiceEvent, Live};
use crate::signals::{self, Item};
use voicecore::ears::transcribe::Substitutions;
use crate::timeline::{History, RATE};
use crate::{Host, Options};

// Match clicks to the frame the listener saw. The next transcript or a
// moving retention window may already have changed the live word indices.
#[derive(Default)]
struct Drawn {
    body: String,
    words: Vec<(Range<usize>, u64)>,
    skip: usize,
    track: Range<u64>,
}

impl Drawn {
    fn hit(&self, size: Size, row: usize, column: usize) -> Option<u64> {
        let col = column.checked_sub(1).filter(|c| *c < size.cols)?;
        if row == size.rows {
            let length = self.track.end - self.track.start;
            return Some(self.track.start + length * col as u64 / (size.cols - 1) as u64);
        }
        if !(2..size.rows - 1).contains(&row) {
            return None;
        }
        let line = Line::plain(self.body.as_bytes(), size.cols, Label::Off);
        let hit = line.hit(self.skip + row - 2, col)?;
        let i = self.words.partition_point(|(bytes, _)| bytes.end <= hit.start);
        let (bytes, at) = self.words.get(i)?;
        bytes.contains(&hit.start).then_some(*at)
    }
}

struct Pane {
    history: History,
    mic: Option<Mic>,
    player: Option<Player>,
    speech: Option<Recognition>,
    live: Option<Live>,
    rules: Substitutions,
    inspect: Option<usize>,
    connecting: bool,
    link: Option<Link>,
    browser: Option<Browser>,
    replying: bool,
    cursor: u64,
    follow: bool,
    start: Option<u64>,
    end: Option<u64>,
    note: String,
    help: bool,
    quit: Option<Instant>,
    options: Options,
}

impl Pane {
    fn reply(&self) -> Option<&Message> {
        self.browser.as_ref().filter(|_| self.replying)?.message.as_ref()
    }

    fn record(&mut self) -> Result<(), String> {
        if self.live.is_some() {
            return Err("Finishing previous transcription".into());
        }
        self.player = None;
        self.inspect = None;
        self.follow = true;
        if self.options.backend != Backend::Offline {
            self.rules = signals::replacements().map_err(|e| format!("Replacements · {e}"))?;
            self.connect(self.history.end)?;
            self.connecting = true;
            return Ok(());
        }
        self.mic = Some(Mic::start()?);
        if self.speech.is_none() {
            self.speech = self.options.model.as_ref().and_then(|model| {
                match Recognition::new(model.clone(), self.history.end) {
                    Ok(speech) => Some(speech),
                    Err(e) => {
                        self.note = format!("Audio only · {e}");
                        None
                    }
                }
            });
        }
        Ok(())
    }

    fn stop(&mut self) {
        if self.connecting {
            self.live = None;
            self.connecting = false;
            if self.replying {
                self.replying = false;
                self.start = None;
                self.end = None;
            }
        }
        if self.mic.take().is_some() {
            if self.history.breaks.back() != Some(&self.history.end) {
                self.history.breaks.push_back(self.history.end);
            }
            if self.replying {
                self.end = Some(self.history.end);
            }
        }
    }

    fn connect(&mut self, base: u64) -> Result<(), String> {
        self.live = Some(Live::new(self.options.backend, base, self.options.minutes)
            .map_err(|e| e.to_string())?);
        Ok(())
    }

    fn advance_voice(&mut self) -> Result<(), String> {
        let Some(live) = &mut self.live else { return Ok(()) };
        if live.base < self.history.first() {
            return Err("Voice item expired".into());
        }
        let end = live.end(&self.history);
        if live.ready && let Some(item) = self.history.items.back_mut() {
            item.end = end;
        }
        loop {
            let event = match live.events.try_recv() {
                Ok(result) => result.map_err(|e| e.to_string())?,
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(_) => return Err("Voicecore disconnected".into()),
            };
            match event {
                VoiceEvent::Ready(model) => {
                    if self.connecting {
                        self.mic = Some(Mic::start()?);
                        self.connecting = false;
                    }
                    live.ready = true;
                    let mut item = Item::new(live.base);
                    item.model = model;
                    item.end = end;
                    self.history.items.push_back(item);
                }
                VoiceEvent::Message(message) => {
                    let item = self.history.items.back_mut().filter(|i| i.base == live.base)
                        .ok_or("Voice item expired")?;
                    item.accept(&message, live.sealed, &mut self.history.words, &self.rules)?;
                    if item.done {
                        self.live = None;
                        if self.mic.is_some() || end < self.history.end {
                            self.connect(end)?;
                        }
                        return Ok(());
                    }
                }
            }
        }
        live.feed(&self.history, self.mic.is_some())
    }

    fn update(&mut self) {
        if let Some(mic) = &mut self.mic {
            if let Err(error) = mic.drain(&mut self.history) {
                self.stop();
                self.note = error;
            }
        }
        self.history.expire();
        let first = self.history.first();
        if let Err(error) = self.advance_voice() {
            self.live = None;
            self.stop();
            if self.history.items.back().is_some_and(|i| i.base == i.end) {
                self.history.items.pop_back();
            }
            self.note = format!("Voice · {error}");
        }
        if self.start.is_some_and(|at| at < first) || self.end.is_some_and(|at| at < first) {
            if self.replying {
                self.stop();
                self.replying = false;
            }
            self.start = None;
            self.end = None;
            self.note = "Selection expired".into();
        }
        if let Some(speech) = &mut self.speech {
            if let Err(error) = speech.advance(&mut self.history, self.mic.is_some()) {
                self.speech = None;
                self.note = format!("Audio only · {error}");
            }
        }
        if let Some(player) = &mut self.player {
            match player.advance(&self.history) {
                Ok((position, done)) => {
                    self.cursor = position;
                    if done {
                        self.player = None;
                    }
                }
                Err(error) => {
                    self.player = None;
                    self.note = error;
                }
            }
        }
        if self.follow {
            self.cursor = self.history.end;
        }
        self.cursor = self.cursor.max(first);
        if self.quit.is_some_and(|t| t.elapsed().as_secs() >= 3) {
            self.quit = None;
            self.note.clear();
        }
    }

    fn seek(&mut self, at: u64) {
        self.player = None;
        self.follow = false;
        let first = if self.replying { self.start.unwrap_or(self.history.first()) }
            else { self.history.first() };
        self.cursor = at.clamp(first, self.history.end);
    }

    fn play(&mut self) -> Result<(), String> {
        if self.player.take().is_some() {
            return Ok(());
        }
        if self.mic.is_some() {
            return Err("m stops the mic before replay".into());
        }
        let end = self.end.unwrap_or(self.history.end);
        if self.cursor >= end {
            self.seek(self.start.unwrap_or(end.saturating_sub(10 * RATE)));
        }
        if self.cursor >= end {
            return Err("No audio here".into());
        }
        self.follow = false;
        let until = self.history.breaks.iter().copied()
            .find(|at| *at > self.cursor).unwrap_or(end).min(end);
        self.player = Some(Player::start(&self.history, self.cursor..until)?);
        Ok(())
    }

    fn key(&mut self, input: Input, size: Size, drawn: &Drawn) -> Result<bool, String> {
        if self.connecting {
            if matches!(input, Input::Byte(b'm' | b'q' | b'x') | Input::Key(Key::Escape, _)) {
                self.stop();
            }
            return Ok(false);
        }
        if let Input::Byte(key @ (b'\t' | b'R')) = input {
            if self.mic.is_some() || self.live.is_some() || self.replying
                || self.speech.as_ref().is_some_and(|s| s.through < self.history.end) {
                return Err("Finish dictation first".into());
            }
            self.speech = None;
            self.options.backend = match (key, self.options.backend) {
                (b'R', Backend::Remote) => Backend::Local,
                (b'R', _) => Backend::Remote,
                (_, Backend::Local) => Backend::Offline,
                _ => Backend::Local,
            };
            self.note = format!("{} · m dictate", self.options.backend.label());
            return Ok(false);
        }
        if !self.replying && let Some(browser) = &mut self.browser {
            self.note.clear();
            match browser.key(input, size).map_err(|e| e.to_string())? {
                Action::Stay => {}
                Action::Back => self.browser = None,
                Action::Copied => self.note = "Draft copied".into(),
                Action::Record => {
                    self.record()?;
                    self.replying = true;
                    self.start = Some(self.history.end);
                    self.end = None;
                    self.help = false;
                }
            }
            return Ok(false);
        }
        let key = match input {
            Input::Byte(byte) => byte,
            Input::Key(k, mods) if mods.is_empty() => match k {
                Key::Left => b'[',
                Key::Right => b']',
                Key::Home => b'g',
                Key::End => b'f',
                Key::PageUp => b'K',
                Key::PageDown => b'J',
                _ => return Ok(false),
            },
            Input::Mouse(m) if matches!(m.kind, MouseKind::Press | MouseKind::Motion) => match m.button {
                Button::Left if m.kind == MouseKind::Press || usize::from(m.row) == size.rows => {
                    if let Some(at) = drawn.hit(size, usize::from(m.row), usize::from(m.col)) {
                        if at < self.history.first() {
                            return Err("That position expired".into());
                        }
                        self.seek(at);
                    }
                    return Ok(false);
                }
                Button::WheelUp => b'[',
                Button::WheelDown => b']',
                _ => return Ok(false),
            },
            _ => return Ok(false),
        };
        if key != b'q' {
            self.quit = None;
        }
        self.note.clear();
        match key {
            b'y' => {
                if self.mic.is_some() { return Err("m stop · y copy".into()); }
                let span = if let Some(start) = self.start {
                    start..self.end.unwrap_or(self.history.end)
                } else {
                    let end = self.history.breaks.iter().copied().find(|at| *at > self.cursor)
                        .unwrap_or(self.history.end);
                    let start = self.history.breaks.iter().rev().copied().find(|at| *at < end)
                        .unwrap_or(self.history.first());
                    start..end
                };
                let transcript = self.history.transcript(span);
                if transcript.text.trim().is_empty() { return Err("No text here".into()) }
                crate::messages::copy(&transcript.text).map_err(|e| e.to_string())?;
                self.note = if transcript.pending { "Draft copied" } else { "Text copied" }.into();
            }
            b'q' if self.replying => {
                self.stop();
                self.player = None;
                self.note = "w keep · x back to message".into();
            }
            b'q' => {
                self.stop();
                self.player = None;
                if self.history.first() == self.history.end
                    || self.quit.is_some_and(|t| t.elapsed().as_secs() < 3) {
                    return Ok(true);
                }
                self.quit = Some(Instant::now());
                self.note = "q again · clear unkept audio".into();
            }
            b'?' => self.help = !self.help,
            b'i' => {
                self.help = false;
                self.inspect = if self.inspect.is_some() { None } else { Some(0) };
            }
            b'n' | b'N' if self.inspect.is_some() => {
                let page = self.inspect.unwrap_or_default();
                self.inspect = Some(if key == b'n' { page + 1 } else { page.saturating_sub(1) });
            }
            b'e' => {
                let item = self.history.items.iter_mut().rev()
                    .find(|i| i.base <= self.cursor && self.cursor <= i.end)
                    .ok_or("No signals here")?;
                item.dismiss();
                self.note = "Emotion dismissed".into();
            }
            b'r' => {
                self.rules = signals::replacements().map_err(|e| e.to_string())?;
                for item in &mut self.history.items { item.revise(&self.rules, &self.history.words); }
                self.note = "Replacements reloaded".into();
            }
            b'h' if !self.replying => {
                if self.mic.is_some() || self.start.is_some() {
                    return Err("Stop mic and finish marked clip first".into());
                }
                self.player = None;
                self.browser = Some(Browser::new(None).map_err(|e| e.to_string())?);
            }
            b'm' if self.mic.is_some() => self.stop(),
            b'm' | b'a' | b'b' | b'l' | b'h' if self.replying =>
                return Err("Finish this reply · w keep · x back".into()),
            b'm' => self.record()?,
            b' ' => self.play()?,
            b'[' => self.seek(self.cursor.saturating_sub(5 * RATE)),
            b']' => self.seek(self.cursor + 5 * RATE),
            b'k' => self.seek(self.cursor.saturating_sub(RATE)),
            b'j' => self.seek(self.cursor + RATE),
            b'K' => self.seek(self.cursor.saturating_sub(30 * RATE)),
            b'J' => self.seek(self.cursor + 30 * RATE),
            b'g' => self.seek(self.history.first()),
            b'f' => {
                self.player = None;
                self.follow = true;
            }
            b'a' => {
                self.start = Some(self.cursor);
                self.end = None;
            }
            b'b' => {
                if self.start.is_none_or(|from| from >= self.cursor) {
                    return Err("Mark a before b".into());
                }
                self.end = Some(self.cursor);
            }
            b'x' => {
                if self.replying {
                    self.stop();
                    self.player = None;
                    self.replying = false;
                    self.note = "Audio still in rolling history".into();
                }
                self.start = None;
                self.end = None;
            }
            b'l' => {
                self.link = None;
                let mut source = ClipboardCommand::default();
                if let Ok(cmd) = std::env::var("KKS_CLIPBOARD_CMD") {
                    source.program = cmd;
                }
                let bytes = source.read().map_err(|e| e.to_string())?;
                let path = std::str::from_utf8(&bytes).map_err(|_| "Copy a file path")?;
                self.link = Some(Link::new(Path::new(path.trim_end_matches(['\r', '\n'])))
                    .map_err(|e| format!("Link failed · {e}"))?);
            }
            b'w' | b'W' => {
                let reply = self.browser.as_ref().filter(|_| self.replying)
                    .and_then(|b| b.message.as_ref());
                let link = reply.map(|m| &m.link).or(self.link.as_ref())
                    .ok_or("l · link a copied file path")?;
                if self.replying && self.mic.is_some() {
                    return Err("m stops dictation".into());
                }
                let span = self.start.zip(self.end).ok_or("Mark a start and b end")?;
                let transcript = self.history.transcript(span.0..span.1);
                let pending = transcript.pending || (!transcript.live &&
                    self.speech.as_ref().is_none_or(|s| s.through < span.1));
                if (self.replying || transcript.live) && pending && key == b'w' {
                    return Err("Text incomplete · W keep anyway".into());
                }
                let id = keep::save(&mut self.history, span.0..span.1, link, reply, pending)
                    .map_err(|e| e.to_string())?;
                self.note = if pending {
                    "Kept · text incomplete".into()
                } else if self.replying {
                    "Kept · v review replies".into()
                } else {
                    format!("Kept · {id}")
                };
                if self.replying {
                    self.replying = false;
                    self.player = None;
                }
                self.start = None;
                self.end = None;
            }
            _ => {}
        }
        Ok(false)
    }

    fn paint(&self, out: &mut impl RowSink, size: Size, drawn: &mut Drawn) -> io::Result<()> {
        let Size { rows, cols } = size;
        drawn.body.clear();
        drawn.words.clear();
        drawn.skip = 0;
        if !self.replying && let Some(browser) = &self.browser {
            return browser.paint(out, size, &self.note, self.options.backend.label());
        }
        let first = if self.replying { self.start.unwrap_or(self.history.first()) }
            else { self.history.first() };
        drawn.track = first..self.history.end;
        let length = self.history.end - first;
        let state = if self.connecting { "Connecting" } else if self.mic.is_some() { "● MIC" }
            else if self.player.is_some() { "▶" } else { "○ off" };
        let state = format!("{} {state}", self.options.backend.label());
        let label = self.link.as_ref().map_or_else(|| "l link".to_owned(), |link| {
            link.path.file_name().unwrap_or_default().to_string_lossy().into_owned()
        });
        let header = if let Some(target) = self.reply() {
            format!("{state} {}  ↳ {}", time(self.cursor - first),
                target.quote().chars().take(cols).collect::<String>())
        } else {
            format!("{state}  {} / {}  {label}", time(self.cursor - first), time(length))
        };
        Line::plain(header.as_bytes(), cols, Label::Off).paint_rows(out, 0, 0, 1)?;

        let height = rows - 3;
        let lower = self.history.words.partition_point(|w| w.start < first);
        let current = self.history.at(self.cursor).or_else(|| {
            if self.follow && self.live.is_some() { self.history.items.back() } else { None }
        }).filter(|i| i.base >= first);
        if self.help {
            let keys = "m mic on/off · h messages\nTab local/offline · R remote\ni signals · n/N details\ne dismiss emotion\nr reload replacements\ny copy take or selection\n[ ] 5s · k j 1s\nPgUp/Dn 30s\nclick word or track\ng oldest · f live\nSpace replay/pause\na start · b end\nx clear marks\nl link copied path\nw keep · W incomplete · q quit";
            Line::plain(keys.as_bytes(), cols, Label::Off).with_breaks().paint_rows(out, 0, 1, height)?;
        } else if let Some(page) = self.inspect {
            let signals = current.map_or_else(|| "Waiting for signals".into(),
                |item| item.inspect(self.cursor, page));
            Line::plain(signals.as_bytes(), cols, Label::Off).with_breaks().paint_rows(out, 0, 1, height)?;
        } else if let Some(item) = current && !item.text.is_empty() {
            // Follow the changing hypothesis. Only words actually measured
            // within this item can be click targets, even after a rewrite.
            let body = &mut drawn.body;
            let limit = height.saturating_mul(cols).clamp(256, 8192);
            let at = item.anchors.partition_point(|(_,lo,_)| *lo <= self.cursor).saturating_sub(1);
            let focus = if self.follow { item.text.len() }
                else { item.anchors.get(at).map_or(0, |(r,_,_)| r.start) };
            let tail = item.text.floor_char_boundary(focus.saturating_sub(limit));
            let until = item.text.floor_char_boundary((focus + limit).min(item.text.len()));
            body.push_str(&item.text[tail..until]);
            let mut selected = None;
            for (range, lo, hi) in &item.anchors {
                if range.start >= tail && range.end <= until {
                    let bytes = range.start-tail..range.end-tail;
                    if (*lo..*hi).contains(&self.cursor) { selected = Some(bytes.clone()); }
                    drawn.words.push((bytes, *lo));
                }
            }
            let mut line = Line::plain(body.as_bytes(), cols, Label::Off);
            let bottom = line.count().saturating_sub(height);
            drawn.skip = if self.follow { bottom } else {
                line.row(focus-tail).saturating_sub(height/2).min(bottom)
            };
            if let Some(bytes) = selected { line.select(bytes); }
            line.paint_rows(out, drawn.skip, 1, height)?;
        } else if self.history.words.len() == lower || (self.follow && self.live.is_some()) {
            let body = if self.mic.is_some() {
                if self.speech.is_some() || self.live.is_some() { "Listening…" } else { "Audio only" }
            } else if length == 0 {
                "m start mic · ? keys"
            } else {
                "Space replay · [ ] seek"
            };
            Line::plain(body.as_bytes(), cols, Label::Off).paint_rows(out, 0, 1, height)?;
        } else {
            // Lay out only a window around the playhead, even after an hour.
            let words = &self.history.words;
            let at = words.partition_point(|w| w.start <= self.cursor).saturating_sub(1).max(lower);
            let count = height.saturating_mul(cols).clamp(32, 2048);
            let body = &mut drawn.body;
            let mut selected = 0..0;
            for i in at.saturating_sub(count).max(lower)..(at + count).min(words.len()) {
                let word = &words[i];
                if !body.is_empty() {
                    body.push(' ');
                }
                let start = body.len();
                body.push_str(word.text.trim());
                drawn.words.push((start..body.len(), word.start));
                if i == at {
                    selected = start..body.len();
                }
            }
            let mut line = Line::plain(body.as_bytes(), cols, Label::Off);
            let row = line.row(selected.start);
            if words[at].start <= self.cursor && self.cursor < words[at].end {
                line.select(selected);
            }
            let view = Viewport { starts: &[0], total: line.count(), height };
            drawn.skip = row.saturating_sub(height / 2).min(view.bottom());
            line.paint_rows(out, drawn.skip, 1, height)?;
        }

        let mark = |p: u64| time(p.saturating_sub(first));
        let info = if !self.note.is_empty() {
            self.note.clone()
        } else if self.connecting {
            "m cancel · mic off".into()
        } else if self.inspect.is_some() {
            "n/N details · e dismiss emotion · i back".into()
        } else if self.live.is_some() && self.mic.is_none() {
            "Finishing… · W keep draft".into()
        } else if self.live.is_some() {
            "m stop · i signals".into()
        } else if self.replying {
            if self.mic.is_some() { "m stop dictation" }
            else if self.history.at(self.cursor).is_some_and(|i| i.done && !i.text.is_empty()) {
                "w keep reply · Space play · x back"
            }
            else if current.is_some_and(|i| !i.done && !i.text.is_empty()) {
                "Draft · W keep · y copy · x back"
            }
            else if self.speech.is_none() { "Audio only · W keep · x back" }
            else if self.speech.as_ref().is_some_and(|s| s.through < self.history.end) {
                "Transcribing… · W keep now"
            } else if lower == self.history.words.len() {
                "No text · W keep audio · x back"
            } else { "w keep reply · Space play · x back" }.into()
        } else if let Some(b) = self.end
            && self.speech.as_ref().is_some_and(|s| s.through < b) {
            "Text pending · w keeps audio now".into()
        } else if let Some(a) = self.start {
            format!("a {}  b {}  w keep", mark(a), self.end.map_or_else(|| "…".into(), mark))
        } else {
            "m mic  h messages  Space play  ?".into()
        };
        Line::plain(info.as_bytes(), cols, Label::Off).paint_rows(out, 0, rows - 2, 1)?;
        let cell = |s: u64| ((s - first) * (cols - 1) as u64 / length.max(1)) as usize;
        let a = self.start.map(cell);
        let b = self.end.map(cell);
        let mut track = String::new();
        for x in 0..cols {
            track.push(if x == cell(self.cursor) { '●' }
                else if Some(x) == a { '│' }
                else if Some(x) == b { '│' }
                else if a.is_some_and(|lo| x > lo) && b.is_some_and(|hi| x < hi) { '━' }
                else { '─' });
        }
        out.writer(rows - 1)?.write_all(track.as_bytes())
    }
}

fn time(samples: u64) -> String {
    let seconds = samples / RATE;
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

pub fn run(control: &mut Control<Host>, options: Options) -> io::Result<bool> {
    let mut pane = Pane {
        link: None, note: String::new(), history: History::new(options.minutes),
        browser: None, replying: false, live: None, connecting: false,
        inspect: None, rules: Substitutions::default(),
        mic: None, player: None, speech: None, cursor: 0, follow: true,
        start: None, end: None, help: false, quit: None, options,
    };
    if pane.options.messages {
        match Browser::new(pane.options.file.as_deref()) {
            Ok(browser) => pane.browser = Some(browser),
            Err(e) => pane.note = format!("Messages · {e}"),
        }
    } else if let Some(path) = &pane.options.file {
        match Link::new(path) {
            Ok(link) => pane.link = Some(link),
            Err(e) => pane.note = format!("Link failed · {e}"),
        }
    }
    let mut screen = Screen::default();
    let mut decoder = Decoder::default();
    let mut drawn = Drawn::default();
    loop {
        pane.update();
        let size = control.size();
        {
            let mut out = io::stdout().lock();
            let mut frame = screen.begin_region(&mut out, size.rows, 1..size.rows - 2)?.into_rows()?;
            pane.paint(&mut frame, size, &mut drawn)?;
            frame.finish()?;
        }
        // Only device queues need a periodic tick. Recognition signals its
        // own completion, including after the microphone has been closed.
        let timeout = if pane.mic.is_some() || pane.player.is_some() { 40 }
            else if pane.live.as_ref().is_some_and(|l| l.ready && !l.sealed) { 100 }
            else if pane.quit.is_some() { 250 }
            else { pane.history.timeout() };
        let deadline = (timeout >= 0).then(|| Instant::now() + Duration::from_millis(timeout as u64));
        let fd = pane.live.as_ref().map(|l| l.wake.as_raw_fd())
            .or_else(|| pane.speech.as_ref().map(|s| s.wake.as_raw_fd())).unwrap_or(-1);
        let mut watches = [Watch::CONTROL, Watch::read(fd)];
        // A mouse report spans several bytes. Keep the deadline through
        // partial input and never redraw a half-decoded click.
        loop {
            let left = deadline.map_or(-1, |due| {
                let wait = due.saturating_duration_since(Instant::now());
                wait.as_nanos().div_ceil(1_000_000) as i32
            });
            if left == 0 {
                break;
            }
            let event = control.poll_many(&mut watches, left)?;
            let ready = watches[1].ready();
            if ready {
                if let Some(live) = &mut pane.live {
                    let _ = live.wake.read(&mut [0; 64])?;
                } else if let Some(speech) = &mut pane.speech {
                    let _ = speech.wake.read(&mut [0; 16])?;
                }
            }
            match event {
                Event::Key(byte) => {
                    let mut actions = decoder.feed(byte).peekable();
                    if actions.peek().is_none() && !ready {
                        continue;
                    }
                    pane.update();
                    for action in actions {
                        match pane.key(action, size, &drawn) {
                            Ok(true) => return Ok(false),
                            Ok(false) => {}
                            Err(e) => pane.note = e,
                        }
                    }
                }
                Event::Resize(_) => screen.invalidate(),
                Event::Document | Event::Timeout => {}
            }
            break;
        }
    }
}
