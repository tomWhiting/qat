//! A leading slash is reserved for typed commands. Only this table can
//! dispatch actions. Tab fills the draft. Enter runs the same validated command.
use super::*;

use Arg::{Bare, Optional, Required};

#[derive(Clone, Copy)]
enum Arg {
    Bare,
    Unavailable,
    Optional(&'static str),
    Required(&'static str),
}

struct Command(&'static str, Arg, &'static str);

const COMMANDS: &[Command] = &[
    Command(
        "resume",
        Optional("ID"),
        "Browse saved threads or open by ID",
    ),
    Command("name", Required("AGENT"), "Name this conversation's agent"),
    Command("model", Optional("ID [EFFORT]"), "Choose a provider model"),
    Command(
        "effort",
        Optional("LEVEL"),
        "Reasoning for the selected model",
    ),
    Command("permissions", Bare, "Review access and approval policy"),
    Command("keys", Bare, "Edit keybindings"),
    Command("skills", Bare, "Browse provider skills"),
    Command(
        "longhand",
        Optional("ACTION"),
        "Keep or review a Touchstone",
    ),
    Command(
        "note",
        Optional("selection"),
        "New Markdown note · blank or copy highlighted text",
    ),
    Command(
        "comment",
        Required("TEXT"),
        "Keep a Markdown note with highlighted text without sending",
    ),
    Command(
        "comments",
        Optional("TEXT"),
        "Find comments by literal text, or on the exact selection",
    ),
    Command("touchstone", Optional("ACTION"), "Keep or review a passage"),
    Command("subagents", Bare, "Show subagents and background tasks"),
    Command(
        "voice",
        Optional("MODE"),
        "Choose dictation and read-aloud services",
    ),
    Command(
        "protocol",
        Optional("FILTER"),
        "Inspect this provider’s native methods",
    ),
    Command(
        "call",
        Required("METHOD [JSON]"),
        "Run a native request · may change provider state",
    ),
    Command("away", Bare, "Start or finish an away summary"),
    Command("record", Bare, "Start or stop timing capture"),
    Command("reload", Bare, "Reload keybindings"),
    Command("help", Bare, "Show keyboard shortcuts"),
    Command("new", Bare, "Start a conversation"),
    Command("go", Required("N"), "Switch to slot N"),
    Command("me", Required("NAME"), "Set your display name"),
    Command("skill", Required("NAME [TEXT]"), "Run a provider skill"),
    Command("find", Required("TEXT"), "Search conversation history"),
    Command("fork", Optional("TURN"), "Branch from here or a turn"),
    Command("queue", Required("TEXT"), "Send when ready"),
    Command("dequeue", Bare, "Resume a paused queue"),
    Command("unqueue", Bare, "Clear waiting messages"),
    Command("save", Bare, "Save workspace"),
    Command("restore", Bare, "Restore saved workspace"),
    Command("allow", Required("N"), "Approve request N once"),
    Command("deny", Required("N"), "Decline request N"),
    Command("answer", Required("N TEXT"), "Answer request N"),
];

pub(super) fn help_entries(mut add: impl FnMut(&str, &str)) {
    for Command(name, _, doc) in COMMANDS {
        add(name, doc);
    }
}

/// A missing, malformed or misspelt command must never fall through to send.
fn parse(d: &Draft, queue: bool) -> Result<(&'static str, &str), &'static str> {
    if d.overflow {
        return Err("Paste too large · Ctrl-U to clear");
    }
    let text = std::str::from_utf8(&d.text).map_err(|_| "Invalid UTF-8 in draft")?;
    if text.trim().is_empty() {
        return Err("");
    }
    let send = if queue { "queue" } else { "send" };
    if d.pasted
        && matches!(
            text.split_whitespace().next(),
            Some(
                "/call"
                    | "/protocol"
                    | "/touchstone"
                    | "/longhand"
                    | "/note"
                    | "/comment"
                    | "/comments"
            )
        )
    {
        return Err("Type native commands directly · use // for literal text");
    }
    if d.pasted && !(d.resume_id && text.starts_with("/resume ")) {
        return Ok((send, text));
    }
    let Some(body) = text.strip_prefix('/') else {
        return Ok((send, text));
    };
    if body.starts_with('/') {
        return Ok((send, body));
    }
    if queue {
        return Err("Only messages can be queued · // sends a literal slash");
    }
    let (name, arg) = body.split_once(' ').unwrap_or((body, ""));
    // A Markdown note can end in two spaces (a hard line break).
    let arg = if name == "comment" && !arg.trim().is_empty() {
        arg
    } else {
        arg.trim()
    };
    let Command(op, args, _) = COMMANDS
        .iter()
        .find(|c| c.0 == name)
        .ok_or("Unknown command · type / to browse or // for text")?;
    match args {
        Bare if !arg.is_empty() => return Err("This command takes no arguments"),
        Required(_) if arg.is_empty() => return Err("Missing argument"),
        _ => {}
    }
    match *op {
        "note" if !matches!(arg, "" | "selection") => Err("Use /note or /note selection"),
        "allow" | "deny" | "answer" => Ok(("answer", body)),
        "resume" if d.pasted && arg.is_empty() => Err("Expected a thread ID"),
        "resume" | "fork" if arg.chars().any(char::is_whitespace) => Err("Expected one ID"),
        _ => Ok((op, arg)),
    }
}

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "one provider listing and up to 256 unavailable command labels"
)]
pub(super) struct Menu {
    shortcuts: Vec<(String, String)>,
    index: usize,
    dismissed: bool,
    drawn: bool,
    browsing: Option<&'static str>,
    pub(super) entries: Option<Vec<(String, String)>>,
    pub(super) failure: Option<String>,
    pub(super) unavailable: Vec<(String, String)>,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Topic {
    #[default]
    Hidden,
    Commands,
    Models,
    Skills,
}

struct Choice<'a> {
    name: &'a str,
    args: Arg,
    about: &'a str,
}

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "borrowed matches from one bounded command or provider table"
)]
pub(super) struct Matches<'a> {
    index: usize,
    topic: Topic,
    empty: &'a str,
    choices: Vec<Choice<'a>>,
}

#[expect(
    clippy::disallowed_macros,
    reason = "one draft completion and at most six clipped menu rows"
)]
impl Matches<'_> {
    pub(super) fn height(&self, available: usize) -> usize {
        if self.topic == Topic::Hidden {
            return 0;
        }
        available.min(1 + self.choices.len().clamp(1, 5))
    }

    fn start(&self, height: usize) -> usize {
        (self.index + 1).saturating_sub(height.saturating_sub(1).max(1))
    }

    pub(super) fn draw(
        &self,
        rows: &mut impl RowSink,
        w: usize,
        top: usize,
        height: usize,
    ) -> io::Result<()> {
        if height == 0 {
            return Ok(());
        }
        let header = usize::from(height > 1);
        if header > 0 {
            let count = self.choices.len();
            let at = (self.index + 1).min(count);
            let controls = if self
                .choices
                .get(self.index)
                .is_some_and(|c| matches!(c.args, Arg::Unavailable))
            {
                "Unavailable   Esc close"
            } else {
                "↑ ↓ choose   Tab fill   Enter accept   Esc close"
            };
            field(
                rows,
                top,
                w,
                DIM,
                &format!(
                    "  {} {at}/{count}   {controls}",
                    match self.topic {
                        Topic::Commands => "Commands",
                        Topic::Skills => "Skills",
                        Topic::Models => "Models",
                        Topic::Hidden => return Ok(()),
                    }
                ),
            )?;
        }
        if self.choices.is_empty() {
            return field(rows, top + header, w, GOLD, self.empty);
        }
        let start = self.start(height);
        for (i, item) in self
            .choices
            .iter()
            .enumerate()
            .skip(start)
            .take(height - header)
        {
            let (mark, style) = if i == self.index {
                ("›", TEAL)
            } else {
                (" ", RESET)
            };
            let slash = if self.topic == Topic::Commands {
                "/"
            } else {
                ""
            };
            let name = item.name;
            let usage = match item.args {
                Bare => format!("{slash}{name}"),
                Arg::Unavailable => format!("{name} · unavailable"),
                Optional(arg) => format!("/{name} [{arg}]"),
                Required(arg) => format!("/{name} {arg}"),
            };
            let pad = if w < 45 { 0 } else { 18 };
            field(
                rows,
                top + header + i - start,
                w,
                style,
                &format!(" {mark} {usage:<pad$}  {}", item.about),
            )?;
        }
        Ok(())
    }

    fn complete(&self, draft: &mut Draft) -> bool {
        let Some(c) = self.choices.get(self.index) else {
            return false;
        };
        if matches!(c.args, Arg::Unavailable) {
            return false;
        }
        let text = match self.topic {
            Topic::Skills => format!("/skill {} ", c.name),
            Topic::Models => format!("/model {}", c.name),
            _ if matches!(c.args, Bare) => format!("/{}", c.name),
            _ => format!("/{} ", c.name),
        };
        draft.replace_command(&text)
    }
}

pub(super) fn shortcut(id: &str) -> bool {
    !id.is_empty() && !id.starts_with('/') && !COMMANDS.iter().any(|c| c.0 == id)
}
impl Menu {
    pub(super) fn browsing(topic: &'static str) -> Self {
        Self {
            browsing: Some(topic),
            ..Self::default()
        }
    }

    pub(super) fn shortcuts(&mut self, data: &str) {
        let mut menu = Self::browsing("skills");
        menu.catalog(data);
        self.shortcuts = menu.entries.unwrap_or_default();
        self.shortcuts.retain(|(id, _)| shortcut(id));
    }
    pub(super) fn failed(&mut self) {
        *self = Self::default();
    }

    #[expect(clippy::disallowed_methods, reason = "one provider catalogue")]
    pub(super) fn catalog(&mut self, data: &str) {
        let Some(topic) = self.browsing else { return };
        let kind = if topic == "skills" { "skill" } else { "model" };
        self.failure = data.lines().find_map(|line| {
            let (topic, why) = line.strip_prefix("error\t")?.split_once('\t')?;
            (topic == kind && !why.is_empty()).then(|| wire::label(why))
        });
        let rows = |tag: &str| {
            data.lines()
                .filter_map(|line| {
                    let mut row = line.splitn(3, '\t');
                    if row.next()? != tag {
                        return None;
                    }
                    let name = row.next()?;
                    let about = row.next()?;
                    if name.is_empty()
                        || name.chars().any(|c| c.is_control() || c.is_whitespace())
                        || about.chars().any(char::is_control)
                    {
                        return None;
                    }
                    Some((name.to_owned(), about.to_owned()))
                })
                .collect()
        };
        self.entries = Some(rows(kind));
        self.unavailable = if topic == "skills" {
            rows("unavailable-skill")
        } else {
            rows("unavailable-model")
        };
        self.index = 0;
        self.drawn = false;
    }

    pub(super) fn visible(&mut self, d: &Draft, focus: bool) -> Matches<'_> {
        self.drawn = focus;
        if focus {
            self.matches(d)
        } else {
            Matches::default()
        }
    }

    fn matches(&self, d: &Draft) -> Matches<'_> {
        let mut list = Matches::default();
        if self.dismissed || d.pasted || d.overflow || d.listening() {
            return list;
        }
        let Some(body) = d
            .text
            .strip_prefix(b"/")
            .and_then(|s| std::str::from_utf8(s).ok())
        else {
            return list;
        };
        if let Some((name, filter)) = body.split_once(' ') {
            if Some(name) != self.browsing {
                return list;
            }
            list.topic = if name == "skills" {
                Topic::Skills
            } else {
                Topic::Models
            };
            let Some(entries) = &self.entries else {
                list.empty = "  Reading provider catalog…";
                return list;
            };
            list.empty = if entries.is_empty() && self.unavailable.is_empty() {
                self.failure
                    .as_deref()
                    .unwrap_or("  None reported by this provider")
            } else {
                "  No matches"
            };
            list.choices
                .extend(
                    entries
                        .iter()
                        .filter(|(id, _)| id.contains(filter))
                        .map(|(id, desc)| Choice {
                            name: id,
                            args: Bare,
                            about: desc,
                        }),
                );
            list.choices.extend(
                self.unavailable
                    .iter()
                    .filter(|(id, _)| id.contains(filter))
                    .map(|(id, desc)| Choice {
                        name: id,
                        args: Arg::Unavailable,
                        about: desc,
                    }),
            );
        } else if !body.starts_with('/') && !body.contains('\n') {
            list.topic = Topic::Commands;
            list.empty = "  Unknown command · // for literal text";
            list.choices
                .extend(
                    COMMANDS
                        .iter()
                        .filter(|c| c.0.starts_with(body))
                        .map(|c| Choice {
                            name: c.0,
                            args: c.1,
                            about: c.2,
                        }),
                );
            list.choices.extend(
                self.shortcuts
                    .iter()
                    .filter(|(id, _)| id.starts_with(body))
                    .map(|(id, desc)| Choice {
                        name: id,
                        args: Bare,
                        about: desc,
                    }),
            );
        }
        let needle = body.split_once(' ').map_or(body, |(_, arg)| arg);
        if let Some(i) = list.choices.iter().position(|c| c.name == needle) {
            list.choices.swap(0, i);
        }
        list.index = self.index.min(list.choices.len().saturating_sub(1));
        list
    }

    fn key(&mut self, d: &mut Draft, input: Input) -> bool {
        self.drawn = false;
        match input {
            Input::Byte(18..=21) | Input::PasteStart => {
                *self = Menu::default();
                return false;
            }
            Input::Byte(8 | 15 | 32..=255)
            | bindings::BACKSPACE_WORD
            | Input::Key(Key::Delete, _) => {
                self.index = 0;
                self.dismissed = false;
                return false;
            }
            Input::Key(
                Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::BackTab | Key::Escape,
                _,
            )
            | Input::Byte(9 | 10 | 13) => {}
            _ => return false,
        }
        let list = self.matches(d);
        let len = list.choices.len();
        if list.topic == Topic::Hidden {
            return false;
        }
        match input {
            Input::Key(Key::Escape, _) => {
                *self = Menu {
                    dismissed: true,
                    ..Menu::default()
                };
            }
            Input::Key(Key::Up | Key::BackTab, _) => {
                self.index = (list.index + len.saturating_sub(1)) % len.max(1);
            }
            Input::Key(Key::PageUp, _) => self.index = list.index.saturating_sub(5),
            Input::Key(Key::PageDown, _) => {
                self.index = (list.index + 5).min(len.saturating_sub(1))
            }
            Input::Key(Key::Down, _) => self.index = (list.index + 1) % len.max(1),
            Input::Byte(9 | 10 | 13) => {
                let Some(choice) = list.choices.get(list.index) else {
                    // An unknown slash command should still get the parser's
                    // diagnostic. An empty provider search must never run.
                    return input == Input::Byte(9) || list.topic != Topic::Commands;
                };
                let submit = input != Input::Byte(9) && !matches!(choice.args, Required(_));
                if list.complete(d) {
                    *self = Menu {
                        shortcuts: std::mem::take(&mut self.shortcuts),
                        ..Menu::default()
                    };
                    // Let the original Enter reach View::send exactly once.
                    return !submit;
                }
            }
            _ => return false,
        }
        true
    }

    // Terminal rows are one-based. The status line sits directly above the draft.
    pub(super) fn click(&mut self, draft: &Draft, row: usize, first: usize) -> Option<Input> {
        if !self.drawn {
            return None;
        }
        let list = self.matches(draft);
        let height = list.height(first.saturating_sub(3));
        let bottom = first.checked_sub(1)?;
        let top = bottom - height + usize::from(height > 1);
        if !(top..bottom).contains(&row) || list.choices.is_empty() {
            return None;
        }
        self.index = list.start(height) + row - top;
        Some(Input::Byte(13))
    }
}

impl View {
    pub(super) fn request_catalog(&mut self) -> bool {
        self.jobs.iter().any(|job| job.task == Task::Catalog) || self.start_job(Task::Catalog, "")
    }

    fn browse(&mut self, op: &'static str) {
        if self.request_catalog() {
            self.menu = Menu::browsing(op);
            self.drafts
                .get_mut(&self.slot)
                .unwrap()
                .replace_command(if op == "model" { "/model " } else { "/skills " });
        }
    }

    pub(super) fn command_key(&mut self, input: Input) -> bool {
        if input == Input::Byte(b'/')
            && self.drafts[&self.slot].text.is_empty()
            && self
                .provider
                .split_whitespace()
                .skip(1)
                .any(|cap| cap == "skills")
        {
            if let Some((at, data)) = &self.catalog
                && at.elapsed() < Duration::from_secs(30)
            {
                self.menu.shortcuts(data);
            } else {
                self.request_catalog();
            }
        }
        self.menu
            .key(self.drafts.get_mut(&self.slot).unwrap(), input)
    }

    // A palette send must never execute a slash command in the draft.
    pub(super) fn send_message_only(&mut self, queue: bool) -> bool {
        let expected = if queue { "queue" } else { "send" };
        if self.drafts[&self.slot].listening()
            || parse(&self.drafts[&self.slot], queue).is_ok_and(|(op, _)| op == expected)
        {
            self.send(queue);
            true
        } else {
            false
        }
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "one validated prompt or command argument across a view change"
    )]
    pub(super) fn send(&mut self, queue: bool) {
        let slot = self.slot;
        if self.drafts[&slot].listening() {
            if let Some(job) = self
                .jobs
                .iter_mut()
                .find(|j| j.task == Task::Dictate && j.slot == slot)
            {
                self.drafts
                    .get_mut(&slot)
                    .unwrap()
                    .set_after_speech(if queue {
                        editor::AfterSpeech::Queue
                    } else {
                        editor::AfterSpeech::Send
                    });
                job.finish();
            }
            return;
        }
        let (op, value) = match parse(&self.drafts[&slot], queue) {
            Ok((op, value)) => (op, value.to_owned()),
            Err(why) => match self.direct_skill().filter(|_| !queue) {
                Some(command) => ("skill", command.to_owned()),
                None => {
                    self.notice = why.into();
                    return;
                }
            },
        };
        if matches!(op, "send" | "queue" | "skill")
            && self
                .jobs
                .iter()
                .any(|j| j.task == Task::Setting && j.slot == slot)
        {
            self.notice = "Wait for the pending setting before sending".into();
            return;
        }
        let accepted = self.execute(op, &value);
        // A rejected or cancelled private write must leave the note editable.
        if accepted && op == "comment" {
            self.jobs.last_mut().unwrap().comment = Some(self.drafts[&slot].text.clone());
            return;
        }
        if accepted {
            self.menu = Menu::default();
            let d = self.drafts.get_mut(&slot).unwrap();
            if matches!(op, "send" | "queue") {
                // Recall exactly the message body, including a literal leading slash.
                d.text = value.into_bytes();
                d.remember();
            } else {
                d.accepted();
            }
        }
    }
    fn direct_skill(&self) -> Option<&str> {
        let d = &self.drafts[&self.slot];
        if d.pasted || d.overflow {
            return None;
        }
        let value = std::str::from_utf8(&d.text).ok()?.strip_prefix('/')?;
        let name = value.split_once(' ').map_or(value, |(id, _)| id);
        self.menu
            .shortcuts
            .iter()
            .any(|(id, _)| id == name)
            .then_some(value)
    }
    // Run a validated operation. Only the composer owns its draft and history.
    #[expect(
        clippy::disallowed_macros,
        reason = "bounded provider setting and local keymap error"
    )]
    pub(super) fn execute(&mut self, op: &'static str, value: &str) -> bool {
        match op {
            "help" => {
                self.palette = Some(palette::Palette::help(self));
                true
            }
            "reload" => {
                self.notice = match self.keymap.reload() {
                    Ok(()) => "Keybindings reloaded".into(),
                    Err(e) => format!("Kept previous bindings · {}", wire::label(&format!("{e}"))),
                };
                true
            }
            "keys" => self.start_job(Task::Keys, ""),
            "note" => self.new_note(value == "selection"),
            "selection-note" => self.new_note(true),
            "comments" if value.is_empty() => self.touchstone("comments"),
            "comments" => self.touchstone(&format!("find-comments {value}")),
            "comment" => self.touchstone(&format!("comment {value}")),
            "keep-touchstone" => self.touchstone("keep"),
            "review-touchstone" => self.touchstone("preview"),
            "touchstone" | "longhand" => self.touchstone(value),
            "subagents" => self.start_job(Task::Activity, ""),
            "protocol" => self.inspect_protocol(value),
            "call" => self.start_job(Task::Call, value),
            "away" => {
                if self.closed || !self.offline.is_empty() {
                    self.notice = "Away summary needs a connected host".into();
                    return false;
                }
                self.sample_away = true;
                self.refresh = true;
                true
            }
            "record" => self.toggle_record(),
            "voice" if matches!(value, "" | "mic" | "mic voicecore" | "read") => {
                self.palette = palette::Palette::field(self, op);
                self.palette.is_some()
            }
            "voice" => {
                let mut reset = false;
                if value != "status" {
                    let Some(mode) = self.voice.parse(value) else {
                        self.notice = crate::voice::USAGE.into();
                        return false;
                    };
                    if self
                        .jobs
                        .iter()
                        .any(|j| matches!(j.task, Task::Read | Task::Dictate))
                    {
                        self.notice =
                            "Stop speech or finish dictation before changing voice".into();
                        return false;
                    }
                    // Never carry permission to auto-read local replies
                    // into a remote speech service, even on a hidden slot.
                    if self.voice.starts_shared(mode) && !value.ends_with(" confirm") {
                        self.notice = crate::voice::SHARED_WARNING.into();
                        return false;
                    }
                    if self.voice.starts_remote_read(mode) {
                        for draft in self.drafts.values_mut() {
                            reset |= std::mem::take(&mut draft.auto);
                        }
                    }
                    self.voice = mode;
                }
                self.notice.clear();
                self.notice.extend(self.voice.labels());
                if reset {
                    self.notice.push_str(" · auto-read off");
                } else {
                    self.notice.push_str(" · /voice to change");
                }
                true
            }
            "me" => {
                self.who = wire::label(value);
                self.refresh = true;
                true
            }
            "go" => {
                let Ok(target) = value.parse::<usize>() else {
                    self.notice = "Expected /go SLOT".into();
                    return false;
                };
                if !(1..=self.meta.len()).contains(&target) {
                    self.notice = "No such slot".into();
                    return false;
                }
                self.select(target);
                true
            }
            "find" if value.len() > 4096 => {
                self.notice = "Query exceeds 4096 bytes".into();
                false
            }
            "find" => self.start_job(Task::Search, value),
            "resume" if value.is_empty() => self.start_job(Task::Recent, ""),
            "model" | "skills" if value.is_empty() => {
                self.browse(op);
                false
            }
            "permissions" | "effort" if value.is_empty() => {
                self.palette = palette::Palette::field(self, op);
                self.palette.is_some()
            }
            "permission" | "effort" | "model" => {
                if self.jobs.iter().any(|j| j.task == Task::Setting) {
                    self.notice = "A settings change is already pending".into();
                    return false;
                }
                self.start_job(Task::Setting, &format!("{op} {value}"))
            }
            _ => self.command(op, value),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(text: &str) -> Draft {
        let mut d = Draft::default();
        for b in text.bytes() {
            d.edit(Input::Byte(b));
        }
        d
    }

    #[test]
    fn slash_typos_and_bad_arguments_stay_in_the_editor() {
        for text in [
            "/",
            "/resum",
            "/name",
            "/save now",
            "/note unwanted",
            "/modelx ai",
            "/resume x y",
            "/allow ",
        ] {
            let d = typed(text);
            assert!(parse(&d, false).is_err(), "{text}");
            assert!(parse(&d, true).is_err(), "{text}");
        }
        let mut d = typed("/save");
        d.overflow = true;
        assert!(parse(&d, false).is_err());
        d.overflow = false;
        d.text.push(255);
        assert!(parse(&d, false).is_err());
        assert_eq!(parse(&typed("//save"), false), Ok(("send", "/save")));
        assert_eq!(parse(&typed("//queue"), true), Ok(("queue", "/queue")));
        assert_eq!(parse(&typed("ordinary"), true), Ok(("queue", "ordinary")));
        assert_eq!(
            parse(&typed("/allow 23"), false),
            Ok(("answer", "allow 23"))
        );
        assert_eq!(parse(&typed("/resume"), false), Ok(("resume", "")));
    }

    #[test]
    fn comments_with_words_is_never_a_chat_or_a_queue_operation() {
        assert_eq!(parse(&typed("/comments"), false), Ok(("comments", "")));
        let search = typed("/comments first  /new");
        assert_eq!(parse(&search, false), Ok(("comments", "first  /new")));
        assert!(parse(&search, true).is_err());
    }

    #[test]
    fn pasted_native_commands_neither_execute_nor_leak_into_chat() {
        for text in [
            "/call get_usage",
            "/protocol auth",
            "/touchstone keep",
            "/longhand keep",
            "/note",
            "/note selection",
            "/comment never send this",
            "/comments",
            "/comments private words",
        ] {
            let mut d = typed(text);
            d.pasted = true;
            assert!(parse(&d, false).is_err());
            assert!(parse(&d, true).is_err());
        }
    }

    #[test]
    fn pasted_slashes_are_literal_except_an_explicit_resume_id() {
        for (prefix, paste, op, value) in [
            ("", "/record", "send", "/record"),
            ("/allow ", "7", "send", "/allow 7"),
            ("", "/resume id", "send", "/resume id"),
            ("/resume ", "id", "resume", "id"),
        ] {
            let mut d = typed(prefix);
            d.edit(Input::PasteStart);
            for b in paste.bytes() {
                d.edit(Input::Pasted(b));
            }
            assert_eq!(Menu::default().matches(&d).height(5), 0);
            assert_eq!(parse(&d, false), Ok((op, value)));
        }
    }

    #[test]
    fn exact_name_wins_over_longer_prefix_and_tab_only_fills() {
        let menu = Menu::default();
        let mut d = typed("/skill");
        assert!(menu.matches(&d).complete(&mut d));
        assert_eq!(d.text, b"/skill ");
        assert_eq!(d.caret, d.text.len());
        for c in COMMANDS {
            let mut d = typed("/");
            d.text.extend_from_slice(c.0.as_bytes());
            let list = menu.matches(&d);
            assert_eq!(list.choices.first().unwrap().name, c.0);
            assert_eq!(list.choices.iter().filter(|v| v.name == c.0).count(), 1);
        }
    }

    #[test]
    fn enter_dispatches_the_selected_command_and_tab_only_fills() {
        let mut menu = Menu::default();
        let mut d = typed("/re");
        assert!(menu.key(&mut d, Input::Key(Key::Down, Mods::NONE)));
        assert!(!menu.key(&mut d, Input::Byte(13)));
        assert_eq!(d.text, b"/record");
        assert_eq!(parse(&d, false), Ok(("record", "")));
        let mut d = typed("/mo");
        assert!(!menu.key(&mut d, Input::Byte(13)));
        assert_eq!(parse(&d, false), Ok(("model", "")));
        let mut d = typed("/mo");
        assert!(menu.key(&mut d, Input::Byte(9)));
        assert_eq!(d.text, b"/model ");
        let mut d = typed("/na");
        assert!(menu.key(&mut d, Input::Byte(13)));
        assert_eq!(d.text, b"/name ");
        let mut d = typed("/m");
        assert!(menu.key(&mut d, Input::Key(Key::Escape, Mods::NONE)));
        assert_eq!(menu.matches(&d).height(20), 0);
        assert_eq!(d.text, b"/m");
        assert!(!menu.key(&mut d, Input::Byte(13)));
        assert!(parse(&d, false).is_err());
    }

    #[test]
    fn click_targets_only_visible_rows_even_in_a_six_line_pane() {
        let d = typed("/");
        let mut menu = Menu {
            index: 7,
            ..Menu::default()
        };
        assert_eq!(menu.visible(&d, false).height(2), 0);
        assert_eq!(menu.click(&d, 3, 5), None);
        assert_eq!(menu.visible(&d, true).height(2), 2);
        assert_eq!(menu.click(&d, 2, 5), None);
        assert_eq!(menu.click(&d, 3, 5), Some(Input::Byte(13)));
        assert_eq!(menu.index, 7);
        assert_eq!(menu.click(&d, 4, 5), None);
        assert_eq!(menu.visible(&d, true).height(20), 6);
        assert_eq!(menu.click(&d, 17, 23), Some(Input::Byte(13)));
        assert_eq!(menu.index, 3);
    }

    #[test]
    fn provider_names_cannot_dispatch_local_commands() {
        let data = "provider\tdemo\nskill\tsave\tdocument\nmodel\tfast\tquick\nskill\tbad name\tx\nskill\tbad\t\x1b[1m";
        for (op, query, expected) in [
            ("skills", "/skills av", "/skill save "),
            ("model", "/model ast", "/model fast"),
        ] {
            let mut menu = Menu {
                browsing: Some(op),
                ..Menu::default()
            };
            let mut d = typed(query);
            assert!(!menu.matches(&d).complete(&mut d));
            menu.catalog(data);
            let list = menu.matches(&d);
            assert_eq!(list.choices.len(), 1);
            assert!(list.complete(&mut d));
            assert_eq!(d.text, expected.as_bytes());
            menu.failed();
            menu.catalog(data);
            assert!(menu.entries.is_none());
        }
    }

    #[test]
    fn malformed_rows_are_skipped_without_clipping_catalogues() {
        let mut menu = Menu {
            browsing: Some("skills"),
            ..Menu::default()
        };
        menu.catalog("model\tfast\tquick\nerror\tskill\tUnavailable here");
        assert_eq!(menu.matches(&typed("/skills ")).empty, "Unavailable here");
        menu.catalog("skill\tx\tbad\tfield\nskill\tbad name\ty\nskill\t\tx\nskill\tbad\t\x1b");
        assert_eq!(menu.entries.as_ref().unwrap().len(), 0);
        menu.catalog(&"skill\tgood\tdescription\n".repeat(257));
        assert_eq!(menu.entries.as_ref().unwrap().len(), 257);
    }
}
