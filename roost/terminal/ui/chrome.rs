//! Ordered, named fields. Only the renderer can associate a field with an action.
use super::*;
use std::sync::OnceLock;

const TOP: &[&str] = &[
    "app", "slot", "voice", "name", "state", "activity", "model", "effort", "title",
];
const QUIET_TOP: &[&str] = &[
    "state", "slot", "name", "waiting", "failed", "new", "voice", "pulse", "running", "model",
    "effort", "title",
];
const QUIET_BOTTOM: &[&str] = &["mic", "results", "find", "shortcuts", "directory", "usage"];
const WIDE: &[&str] = &[
    "pick", "find", "read", "dictate", "split", "detach", "commands", "help",
];
const COMPACT: &[&str] = &["pick", "detach", "commands", "focus", "help"];
const COUNTS: &[&str] = &["active", "waiting", "queued", "failed", "new"];
const EXTRA: &[&str] = &[
    "mic",
    "directory",
    "provider",
    "shortcuts",
    "user",
    "usage",
    "status",
    "keys",
    "results",
    "pulse",
    "running",
    "copy",
    "permissions",
];

#[expect(
    clippy::disallowed_types,
    reason = "at most 16 known field names per row, read once per terminal"
)]
struct Layout {
    quiet: bool,
    top: Option<Vec<&'static str>>,
    bottom: Option<Vec<&'static str>>,
}

#[expect(
    clippy::disallowed_types,
    reason = "at most 16 references to static field names"
)]
fn parse(s: &str) -> Option<Vec<&'static str>> {
    if s.len() > 256 {
        return None;
    }
    let mut fields = Vec::new();
    if s.trim() == "off" {
        return Some(fields);
    }
    for token in s
        .split(|c: char| c == ',' || c.is_ascii_whitespace())
        .filter(|s| !s.is_empty())
    {
        let &name = TOP
            .iter()
            .chain(EXTRA)
            .chain(COUNTS)
            .chain(WIDE)
            .chain(COMPACT)
            .find(|&&k| k == token)?;
        if fields.len() == 16 || fields.contains(&name) {
            return None;
        }
        fields.push(name);
    }
    (!fields.is_empty()).then_some(fields)
}

fn layout() -> &'static Layout {
    static LAYOUT: OnceLock<Layout> = OnceLock::new();
    LAYOUT.get_or_init(|| Layout {
        quiet: std::env::var("ROOST_LAYOUT").as_deref() != Ok("classic"),
        top: std::env::var("ROOST_TOP").ok().and_then(|s| parse(&s)),
        bottom: std::env::var("ROOST_BOTTOM").ok().and_then(|s| parse(&s)),
    })
}

pub(super) fn quiet() -> bool {
    layout().quiet
}

pub(super) fn shows_running() -> bool {
    layout().fields(true, false).contains(&"running")
}

pub(super) fn show_pulse(width: usize) -> bool {
    quiet() && width >= 58 && layout().fields(true, false).contains(&"pulse")
}

impl Layout {
    fn fields(&self, top: bool, has_status: bool) -> &[&'static str] {
        let head = self
            .top
            .as_deref()
            .unwrap_or(if self.quiet { QUIET_TOP } else { TOP });
        if top {
            head
        } else if let Some(fields) = self.bottom.as_deref() {
            fields
        } else if has_status && !head.contains(&"status") {
            &["mic", "status", "provider", "directory"]
        } else if self.quiet {
            QUIET_BOTTOM
        } else {
            &["mic", "provider", "directory", "shortcuts", "usage"]
        }
    }
}

pub(super) fn uses_status() -> bool {
    [true, false]
        .iter()
        .any(|&top| layout().fields(top, true).contains(&"status"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Key(Input),
    Command(&'static str),
}

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "two bars, each with at most 16 fields and two bounded groups"
)]
pub(super) struct Hits(
    Vec<(usize, std::ops::Range<usize>, Action)>,
    pub(super) Option<(usize, usize)>,
);
impl Hits {
    fn at(&self, row: usize, col: usize) -> Option<Action> {
        self.0
            .iter()
            .find(|(y, x, _)| *y == row && x.contains(&col))
            .map(|entry| entry.2)
    }
}
impl View {
    pub(super) fn chrome_click(&mut self, row: usize, col: usize) -> Option<Input> {
        if self.find.is_some() || self.reply.is_some() {
            return None;
        }
        match self.pointer.chrome.at(row, col)? {
            Action::Key(input) => Some(input),
            Action::Command(field) => {
                self.palette = palette::Palette::field(self, field);
                None
            }
        }
    }
}

// Resolve labels once per successful reload. Clicks always dispatch
// the action itself, even when every shortcut to it is unbound.
const SHORTCUTS: [(&str, &str, &str); 11] = [
    ("pick", "picker", "^P"),
    ("find", "search", "^F"),
    ("read", "read", "F2"),
    ("dictate", "dictate", "F3"),
    ("split", "split", "F6"),
    ("focus", "focus", "F7"),
    ("detach", "detach", "^D"),
    ("commands", "palette", "^W c"),
    ("help", "help", "F1"),
    ("results", "tool-result", "^W b"),
    ("copy", "copy", "^Y"),
];

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "cache shortcut labels and both microphone states per keymap"
)]
pub(super) struct Toolbar([String; SHORTCUTS.len()], [String; 2]);

#[expect(
    clippy::disallowed_macros,
    clippy::disallowed_types,
    reason = "build once per keymap"
)]
impl Toolbar {
    pub(super) fn build(hints: &[(Input, String)], defaults: bool) -> Self {
        let shortcut = hints
            .iter()
            .find(|(key, _)| Some(*key) == bindings::action("dictate"));
        let mic = ["Dictate", "Finish"].map(|label| match shortcut {
            Some((_, key)) => format!("{label}  {key}"),
            None => label.into(),
        });
        Self(
            std::array::from_fn(|i| {
                let (field, action, compact) = SHORTCUTS[i];
                let label = if field == "commands" {
                    "Commands"
                } else {
                    field
                };
                match hints
                    .iter()
                    .find(|(key, _)| Some(*key) == bindings::action(action))
                {
                    None => label.into(),
                    Some(_) if defaults => format!("{compact} {label}"),
                    Some((_, k)) => format!("{} {label}", k.replace("Ctrl-", "^")),
                }
            }),
            mic,
        )
    }
}

pub(super) struct Bars<'a> {
    pub toolbar: &'a Toolbar,
    pub running: Option<(usize, &'a str)>,
    pub selected: bool,
    pub meta: &'a [Meta],
    pub slot: usize,
    pub agent: &'a str,
    pub who: &'a str,
    pub status: &'a str,
    pub directory: &'a str,
    pub provider: &'a str,
    pub empty: bool,
    pub demo: bool,
    pub auto: bool,
    pub voice: crate::voice::Voice,
    pub recording: bool,
    pub activity: bool,
    pub online: bool,
    pub focus: bool,
    pub interactive: bool,
}

struct Bar<'a, W> {
    out: W,
    hits: &'a mut Hits,
    row: usize,
    used: usize,
    width: usize,
    style: &'static str,
    interactive: bool,
}

impl<W: Write> Bar<'_, W> {
    fn put(&mut self, text: &str, action: Option<Action>) -> io::Result<()> {
        if text.is_empty() || self.used >= self.width {
            return Ok(());
        }
        let gap = match (self.row, self.used) {
            (1, 0) => 1,
            (1, _) | (_, 0) => 2,
            _ => 3,
        }
        .min(self.width - self.used);
        self.out.write_all(&b"   "[..gap])?;
        self.used += gap;
        let room = self.width - self.used;
        // Line and cell otherwise disagree on tabs, SGR and Unicode line
        // separators. Treat all fields, including helper output, as one label.
        let unsafe_char = |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}');
        let clean;
        let text = if text.contains(unsafe_char) {
            clean = text.replace(unsafe_char, " ");
            &clean
        } else {
            text
        };
        // Two spare cells distinguish an exact fit from a wide glyph
        // wrapping just beyond the right margin.
        let width = table::width(text.as_bytes(), room + 2);
        let painted = width.min(room);
        self.out.write_all(self.style.as_bytes())?;
        if let Some(action) = action.filter(|_| self.interactive && width <= room) {
            let hover = self.hits.1.is_some_and(|(row, col)| {
                row == self.row && (self.used + 1..self.used + 1 + painted).contains(&col)
            });
            self.out
                .write_all(if hover { b"\x1b[4;7m" } else { b"\x1b[4m" })?;
            self.hits
                .0
                .push((self.row, self.used + 1..self.used + 1 + painted, action));
        }
        cell(&mut self.out, text.as_bytes(), painted, false)?;
        self.used += painted;
        self.out.write_all(RESET.as_bytes())
    }
}

impl Bars<'_> {
    pub(super) fn paint(
        &self,
        rows: &mut impl RowSink,
        index: usize,
        width: usize,
        hits: &mut Hits,
    ) -> io::Result<()> {
        let fields = if index != 0
            && self.selected
            && self.interactive
            && quiet()
            && layout().bottom.is_none()
            && self.status.is_empty()
            && !self.recording
        {
            &["copy", "read", "mic", "results", "find"][..]
        } else {
            layout().fields(index == 0, !self.status.is_empty())
        };
        let style = if index != 0 || !self.focus {
            DIM
        } else if self.meta.iter().any(|m| m.state == "input") {
            GOLD
        } else {
            identity::accent(self.slot)
        };
        let mut bar = Bar {
            out: rows.writer(index)?,
            hits,
            row: index + 1,
            used: 0,
            width,
            style,
            interactive: self.interactive,
        };
        self.paint_fields(fields, &mut bar)?;
        cell(&mut bar.out, b"", width - bar.used, false)
    }

    #[expect(
        clippy::disallowed_macros,
        reason = "short counters, auto-read indicator and one bounded live tool heading"
    )]
    fn paint_fields(&self, fields: &[&str], bar: &mut Bar<'_, impl Write>) -> io::Result<()> {
        let m = &self.meta[self.slot - 1];
        let pick = Some(Action::Key(Input::Byte(16)));
        let compact = quiet() && bar.row == 1 && layout().top.is_none();
        for &field in fields {
            if bar.used == bar.width {
                break;
            }
            if quiet() {
                bar.style = match field {
                    "state"
                        if !self.online
                            || matches!(m.state.as_str(), "input" | "error" | "paused") =>
                    {
                        GOLD
                    }
                    "state" if matches!(m.state.as_str(), "working" | "sending") => TEAL,
                    "waiting" | "failed" => GOLD,
                    "mic" if self.recording => GOLD,
                    "name" | "slot" if self.focus => identity::accent(self.slot),
                    "model" | "state" | "mic" | "results" | "running" | "copy" | "read"
                        if self.focus =>
                    {
                        RESET
                    }
                    _ => DIM,
                };
            }
            match field {
                "app" => {
                    let name = if self.demo { "demo" } else { "roost" };
                    let voice = if self.auto { " ♪" } else { "" };
                    bar.put(&format!("{name}{voice}"), pick)?;
                }
                "slot" if compact && (self.auto || self.demo) => {
                    let demo = if self.demo { "demo " } else { "" };
                    let voice = if self.auto { " ♪" } else { "" };
                    bar.put(
                        &format!("{demo}{}/{}{voice}", self.slot, self.meta.len()),
                        pick,
                    )?;
                }
                "slot" if compact && self.meta.len() == 1 => bar.put("#1", pick)?,
                "slot" => bar.put(&format!("{}/{}", self.slot, self.meta.len()), pick)?,
                "mic" => {
                    let label = &self.toolbar.1[usize::from(self.recording)];
                    let reserve = if quiet()
                        && layout().bottom.is_none()
                        && bar.row != 1
                        && fields.contains(&"results")
                    {
                        10
                    } else {
                        0
                    };
                    let text = if label.len() + 3 + reserve <= bar.width.saturating_sub(bar.used) {
                        label.as_str()
                    } else if self.recording {
                        "Finish"
                    } else {
                        "Dictate"
                    };
                    bar.put(text, Some(Action::Key(Input::Key(Key::F(3), Mods::NONE))))?;
                }
                "voice" => bar.put(self.voice.badge(), Some(Action::Command("voice")))?,
                "name" => bar.put(self.agent, Some(Action::Command("name")))?,
                "user" => bar.put(self.who, Some(Action::Command("me")))?,
                "pulse" if bar.row == 1 && self.online && show_pulse(bar.width) => {
                    if let Some(label) = m.pulse.label(Instant::now())
                        && table::width(label.as_bytes(), bar.width) + 2 <= bar.width - bar.used
                    {
                        bar.put(&label, None)?;
                    }
                }
                "running" if self.online && bar.row == 1 => {
                    if let Some((count, label)) = self.running {
                        let headline = if count > 1 {
                            format!("{count} running · {label}")
                        } else {
                            format!("running · {label}")
                        };
                        bar.put(&headline, None)?;
                    }
                }
                "state" if quiet() => {
                    let state = if self.online {
                        m.state.as_str()
                    } else {
                        "offline"
                    };
                    let marker = match state {
                        "working" | "sending" | "background" => "●",
                        "input" | "error" | "paused" | "offline" => "!",
                        _ => "○",
                    };
                    bar.put(&format!("{marker} {state}"), None)?;
                }
                "state" => bar.put(if self.online { &m.state } else { "offline" }, None)?,
                "effort" if m.settings.effort.is_empty() && m.settings.next_effort.is_empty() => {}
                // On resume the bridge uses its wire key until a model is
                // known. Show the same provider name here as in Browse.
                "model"
                    if self.provider == "longhand"
                        && m.model == "touchstone"
                        && m.settings.resolved.is_empty()
                        && m.settings.next_model.is_empty() =>
                {
                    bar.put(self.provider, Some(Action::Command("model")))?;
                }
                "model" | "effort" | "permissions" => bar.put(
                    &m.setting_label(field),
                    Some(Action::Command(match field {
                        "permissions" => "permissions",
                        "model" => "model",
                        _ => "effort",
                    })),
                )?,
                "title" if m.title != self.agent => bar.put(&m.title, None)?,
                "usage" => bar.put(&m.usage, None)?,
                "status" => bar.put(self.status, None)?,
                "directory"
                    if quiet()
                        && layout().bottom.is_none()
                        && bar.row != 1
                        && table::width(self.directory.as_bytes(), bar.width + 2) + 3
                            > bar.width - bar.used => {}
                "directory" => bar.put(self.directory, None)?,
                "provider" => bar.put(self.provider, None)?,
                "shortcuts" if self.empty && self.focus => {
                    if bar.width.saturating_sub(bar.used) < 9 {
                        continue;
                    }
                    bar.put(
                        "? help",
                        Some(Action::Key(Input::Key(Key::F(1), Mods::NONE))),
                    )?;
                    if bar.width.saturating_sub(bar.used) >= 13 {
                        bar.put(
                            ": commands",
                            Some(Action::Key(Input::Key(Key::F(11), Mods::NONE))),
                        )?;
                    }
                }
                "activity" => self.paint_fields(COUNTS, bar)?,
                "waiting" | "failed" | "new" if compact && self.meta.len() == 1 => {}
                "active" | "waiting" | "queued" | "new" | "failed" => {
                    let n = match field {
                        "active" => self
                            .meta
                            .iter()
                            .filter(|r| matches!(r.state.as_str(), "working" | "sending"))
                            .count(),
                        "waiting" => self.meta.iter().filter(|r| r.state == "input").count(),
                        "queued" => m.queued,
                        "new" if self.activity => self.meta.iter().filter(|r| r.unread()).count(),
                        "failed" if self.activity => {
                            self.meta.iter().filter(|r| r.state == "error").count()
                        }
                        _ => 0,
                    };
                    if n != 0 {
                        bar.put(&format!("{n} {field}"), pick)?;
                    }
                }
                "keys" => self.paint_fields(
                    if bar.width < 37 {
                        &["commands", "pick"]
                    } else if bar.width < 83 {
                        COMPACT
                    } else {
                        WIDE
                    },
                    bar,
                )?,
                _ => {
                    if let Some((i, (_, name, _))) = SHORTCUTS
                        .iter()
                        .enumerate()
                        .find(|(_, (key, _, _))| *key == field)
                    {
                        let action =
                            bindings::action(name).filter(|_| field != "focus" || self.focus);
                        let label = &self.toolbar.0[i];
                        if quiet() && bar.row != 1 && label.len() + 3 > bar.width - bar.used {
                            if field == "results" && bar.width - bar.used >= 10 {
                                bar.put("results", action.map(Action::Key))?;
                            }
                            continue;
                        }
                        bar.put(label, action.map(Action::Key))?;
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    reason = "capture one short test bar at a time"
)]
mod tests {
    use super::*;

    #[test]
    fn custom_order_and_failures_are_local_to_each_row() {
        let mut layout = Layout {
            quiet: false,
            top: parse("slot,name model status"),
            bottom: parse("detach unknown"),
        };
        assert_eq!(
            layout.fields(true, true),
            ["slot", "name", "model", "status"]
        );
        assert_eq!(
            layout.fields(false, true),
            ["mic", "provider", "directory", "shortcuts", "usage"]
        );
        layout.top = parse("model model");
        assert_eq!(layout.fields(true, true), TOP);
        assert_eq!(
            layout.fields(false, true),
            ["mic", "status", "provider", "directory"]
        );
        assert_eq!(
            layout.fields(false, false),
            ["mic", "provider", "directory", "shortcuts", "usage"]
        );
        layout.quiet = true;
        assert_eq!(layout.fields(true, false), QUIET_TOP);
        assert_eq!(layout.fields(false, false), QUIET_BOTTOM);
        layout.top = parse("slot results");
        assert_eq!(layout.fields(true, false), ["slot", "results"]);
        layout.bottom = parse("off");
        assert!(layout.fields(false, true).is_empty());
        assert!(parse(&" ".repeat(257)).is_none());
        assert!(parse("app slot name state activity model title user usage status keys pick find read dictate split help").is_none());
        assert!(parse("status $(echo hello)").is_none());
    }

    #[test]
    fn a_reply_can_be_unread_while_a_task_keeps_running() {
        let mut slot = Meta {
            state: "working".into(),
            thread: String::new(),
            model: String::new(),
            title: String::new(),
            usage: String::new(),
            agent: String::new(),
            revision: 1,
            queued: 0,
            settings: Default::default(),
            read: 0,
            pulse: Default::default(),
        };
        assert!(!slot.attention());
        slot.state = "background".into();
        assert!(slot.attention());
        slot.read = slot.revision;
        assert!(!slot.attention());
    }

    #[test]
    fn removing_all_picker_keys_drops_the_hint_but_keeps_the_action() {
        let map = bindings::Keys::parse("Ctrl-P = ignore").unwrap().keymap();
        assert_eq!(map.toolbar().0[0], "pick");
        assert_eq!(bindings::action(SHORTCUTS[0].1), Some(Input::Byte(16)));
    }

    #[test]
    fn default_shortcut_positions_and_custom_fields_use_the_same_actions() {
        let meta = [Meta {
            state: "working".into(),
            thread: String::new(),
            model: "fixture".into(),
            title: String::new(),
            usage: String::new(),
            agent: "青".into(),
            revision: 0,
            queued: 2,
            settings: Default::default(),
            read: 0,
            pulse: Default::default(),
        }];
        let map = bindings::Keys::parse("").unwrap().keymap();
        let bars = Bars {
            toolbar: &map.toolbar(),
            running: None,
            selected: false,
            meta: &meta,
            slot: 1,
            agent: &meta[0].agent,
            who: "you",
            status: "^D detach",
            directory: "project",
            provider: "test",
            empty: true,
            demo: false,
            auto: false,
            voice: Default::default(),
            recording: false,
            activity: true,
            online: true,
            focus: true,
            interactive: true,
        };
        let mut hits = Hits::default();
        let mut bar = Bar {
            out: Vec::new(),
            hits: &mut hits,
            row: 22,
            used: 0,
            width: 90,
            style: DIM,
            interactive: true,
        };
        bars.paint_fields(&["keys"], &mut bar).unwrap();
        for (col, key) in [
            (6, Input::Byte(16)),
            (48, Input::Key(Key::F(6), Mods::NONE)),
            (60, Input::Byte(4)),
        ] {
            assert_eq!(bar.hits.at(22, col), Some(Action::Key(key)));
        }
        bar.row = 1;
        bar.used = 0;
        bar.out.clear();
        bars.paint_fields(&["name", "model", "status", "queued"], &mut bar)
            .unwrap();
        assert_eq!(bar.hits.at(1, 3), Some(Action::Command("name")));
        assert_eq!(bar.hits.at(1, 6), Some(Action::Command("model")));
        assert_eq!(bar.hits.at(1, 15), None);
        assert_eq!(bar.hits.at(1, 26), Some(Action::Key(Input::Byte(16))));
        assert!(String::from_utf8(bar.out).unwrap().contains("2 queued"));
    }

    #[test]
    fn wide_name_and_untrusted_status_do_not_shift_the_next_button() {
        let mut hits = Hits::default();
        let mut bar = Bar {
            out: Vec::new(),
            hits: &mut hits,
            row: 1,
            used: 0,
            width: 26,
            style: TEAL,
            interactive: true,
        };
        let name = Some(Action::Command("name"));
        let model = Some(Action::Command("model"));
        bar.put("青e\u{301}", name).unwrap();
        bar.put("^D detach\u{2028}🙂", None).unwrap();
        bar.put("test", model).unwrap();
        for col in 1..=26 {
            let expected = match col {
                2..=4 => name,
                21..=24 => model,
                _ => None,
            };
            assert_eq!(bar.hits.at(1, col), expected, "column {col}");
            assert_eq!(bar.hits.at(2, col), None);
        }
        let s = String::from_utf8(bar.out).unwrap();
        assert!(s.contains("^D detach 🙂"));
        assert_eq!(s.matches("\x1b[4m").count(), 2);
    }

    #[test]
    fn exact_fit_is_clickable_but_clipped_actions_are_inert() {
        for width in [8, 9, 10] {
            let mut hits = Hits::default();
            let mut bar = Bar {
                out: Vec::new(),
                hits: &mut hits,
                row: 6,
                used: 0,
                width,
                style: DIM,
                interactive: true,
            };
            let action = Action::Command("name");
            bar.put("abcdef青", Some(action)).unwrap();
            assert_eq!(bar.hits.at(6, 3), (width == 10).then_some(action));
            let text = String::from_utf8(bar.out).unwrap();
            assert_eq!(text.contains('…'), width < 10);
            assert_eq!(text.contains("\x1b[4m"), width == 10);
        }
    }
}
