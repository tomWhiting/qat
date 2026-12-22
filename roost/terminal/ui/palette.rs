//! One modal above the terminal frame. Its editor never borrows the conversation draft.
use super::*;
use crate::json::Json;
use crate::protocol;
use protocol::{Method, quick};
use roost_client::launch;

pub(super) struct Jump {
    pub host: Endpoint,
    pub beside: bool,
    pub goal: Goal,
}
#[derive(Clone, Copy)]
pub(super) enum Goal {
    New,
    Saved,
    Live(usize),
}

#[derive(Clone, Copy)]
enum Action {
    Shortcut(&'static str),
    Prompt(&'static str),
    Browse(&'static str),
    Launch(Goal, bool),
    Start(&'static str, Goal, bool),
    Live(usize, usize),
    Link(bool),
    Attention,
    Document,
    CommentMatch(&'static str),
    OlderComments,
    Assign(&'static str),
    Run(&'static str),
    Info,
    Binding(&'static str),
    Unavailable,
    Permission,
    Effort,
    Model,
    Skill,
    Voice(&'static str),
    Native(&'static Method),
}
use Action::*;

#[path = "links.rs"]
mod links;
pub(crate) use links::open_command;
pub(super) mod guide;
mod local;
use local::LOCAL;
#[path = "palette/settings.rs"]
mod choices;
mod overlay;
mod welcome;
pub(super) use welcome::welcome;

#[expect(
    clippy::disallowed_types,
    reason = "one bounded label and search string per local or generated action"
)]
struct Entry {
    title: String,
    hint: String,
    terms: String,
    action: Action,
}

#[expect(
    clippy::disallowed_types,
    reason = "local actions plus one compiled catalogue, or up to 256 provider choices"
)]
pub(super) struct Palette {
    group: usize,
    options: choices::Options,
    link: Option<String>,
    entries: Vec<Entry>,
    hosts: Vec<Endpoint>,
    routing: Option<(Goal, bool)>,
    results: Vec<(usize, usize)>,
    selected: usize,
    editor: Draft,
    prompt: bool,
    loading: Option<&'static str>,
    heading: &'static str,
    empty: String,
    error: String,
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "bounded catalogue labels, 128-byte query and one 4096-byte argument"
)]
impl Palette {
    fn empty() -> Self {
        Self {
            group: 0,
            options: Default::default(),
            link: None,
            entries: Vec::new(),
            hosts: Vec::new(),
            routing: None,
            results: Vec::new(),
            selected: 0,
            editor: Draft::default(),
            prompt: false,
            loading: None,
            heading: "Commands",
            empty: "No matches".into(),
            error: String::new(),
        }
    }
    pub(super) fn new(provider: &str) -> Self {
        let mut p = Self::empty();
        let name = provider.split_whitespace().next().unwrap_or("");
        let has = |cap| provider.split_whitespace().skip(1).any(|word| word == cap);
        for &(title, hint, terms, action) in LOCAL {
            let available = match action {
                Browse("model") => has("models") || protocol::legacy_models(provider),
                Browse("permissions" | "effort") => {
                    !has("observe") && (has("models") || has("permissions") || has("effort"))
                }
                Browse("skills") => has("skills"),
                Run("review-touchstone" | "touchstone") => true,
                Run("subagents") => has("tasks"),
                Launch(..) | Browse("device") => launch::can_route(provider),
                Shortcut("fork" | "edit") => has("fork"),
                Shortcut("recent") => has("recent"),
                Prompt("resume") => has("resume") && !has("observe"),
                Shortcut("reply") => has("approval") || has("approvals") || has("questions"),
                Run("interrupt") => has("interrupt"),
                Run("keys" | "reload") | Prompt("me") => true,
                Run(_) | Prompt(_) | Shortcut("new") => !has("observe"),
                _ => true,
            };
            if !available {
                continue;
            }
            if name == "touchstone" && matches!(action, Run("touchstone")) {
                p.local(
                    "Open notes · Touchstone history",
                    "/longhand",
                    "documents work assignments edit existing note",
                    action,
                );
            } else {
                p.local(title, hint, terms, action);
            }
        }
        if name == "touchstone" && has("references") && !has("observe") {
            p.add(
                "New Markdown note".into(),
                "/note",
                "blank document editor",
                Run("note"),
            );
            p.add(
                "Copy selection to new note".into(),
                "/note selection",
                "highlight Markdown document editor",
                Run("selection-note"),
            );
        }
        if name == "touchstone" {
            p.add(
                "Search comments".into(),
                "Text",
                "find notes longhand",
                Prompt("comments"),
            );
        }
        if let Some((_, methods)) = protocol::catalog(name) {
            p.add(
                "Inspect provider protocol".into(),
                "Filter",
                "protocol api catalogue methods",
                Prompt("protocol"),
            );
            for m in methods
                .iter()
                .filter(|m| has("control") && protocol::call_route(name, m))
            {
                let (label, hint) = if let Some(label) = quick(m.name) {
                    (String::from(label), "Read")
                } else {
                    let mut title = String::new();
                    for c in m.name.chars() {
                        if c.is_ascii_alphanumeric() {
                            if c.is_ascii_uppercase() && !title.is_empty() {
                                title.push(' ');
                            }
                            title.push(if title.is_empty() {
                                c.to_ascii_uppercase()
                            } else {
                                c.to_ascii_lowercase()
                            });
                        } else {
                            title.push(' ');
                        }
                    }
                    (title, "Review")
                };
                p.add(
                    label,
                    hint,
                    &format!("{name} {} native call", m.name),
                    Native(m),
                );
            }
        }
        p.filter();
        p
    }

    pub(super) fn open(v: &mut View) -> Self {
        let mut p = Self::new(&v.provider);
        for entry in &mut p.entries {
            if let Shortcut(name) = entry.action {
                entry.hint = v.keymap.hint(name);
                entry.terms.push(' ');
                entry.terms.push_str(&entry.hint.to_lowercase());
            }
        }
        p.voice_choices(v, false);
        p.filter();
        if v.provider.split_whitespace().skip(1).any(|c| c == "skills") {
            if let Some((at, data)) = &v.catalog
                && at.elapsed() < Duration::from_secs(30)
            {
                p.loading = Some("shortcuts");
                p.catalog(data);
            } else if v.request_catalog() {
                p.loading = Some("shortcuts");
            }
        }
        p
    }
    pub(super) fn help(v: &View) -> Self {
        let mut p = Self::empty();
        p.heading = "Help";
        for &(name, description) in guide::GUIDE {
            let hint = v.keymap.hint(name);
            let aliases = LOCAL
                .iter()
                .find(|(_, _, _, a)| matches!(a, Shortcut(n) if *n == name))
                .map_or(String::new(), |(title, _, terms, _)| {
                    format!("{title} {terms}")
                });
            p.add(
                format!("{name}   {description}"),
                &hint,
                &format!("{hint} {aliases}"),
                Binding(name),
            );
        }
        if let Some(byte) = v.keymap.leader() {
            let key = if byte == b' ' {
                "Space".into()
            } else {
                String::from(char::from(byte))
            };
            p.add(
                format!("Leader   {key} on an empty draft · press twice for literal text"),
                &key,
                "leader",
                Info,
            );
            for &(letter, title, action) in leader::choices(&v.provider) {
                let chord = format!("{key} {}", char::from(letter));
                p.add(
                    format!("{title}   {action} on an empty draft"),
                    &chord,
                    &format!("leader {chord}"),
                    Info,
                );
            }
        }
        for &line in HELP {
            p.add(v.keymap.help(line), "", "", Info);
        }
        commands::help_entries(|name, doc| p.add(format!("/{name}   {doc}"), "", "", Info));
        p.filter();
        p
    }
    pub(super) fn documents(page: &str, provider: &str) -> Self {
        let mut panel = Self::empty();
        if page.lines().next() == Some("Touchstones · Comment search") {
            panel.heading = "Comments · Enter to read";
            panel.empty = "No matching comments".into();
            for line in page.lines().skip(1) {
                panel.comment_row(line);
            }
            panel.filter();
            return panel;
        }
        if page.lines().next() == Some("Touchstones · Comments on selection") {
            panel.heading = "Comments on selection";
            panel.empty = "No matching comments · /comments TEXT searches by words".into();
        } else {
            panel.heading = "Touchstones";
            panel.empty = if provider.split_whitespace().next() == Some("touchstone") {
                "No matching documents · /comments TEXT searches by words".into()
            } else {
                "No matching documents".into()
            };
        }
        let scoped = provider.split_whitespace().any(|c| c == "scoped");
        let interactive = provider.split_whitespace().any(|c| c == "worktree-agent");
        for line in page.lines().skip(1) {
            let Some((id, row)) = line.trim_start().split_once(char::is_whitespace) else {
                continue;
            };
            let Some((status, rest)) = row.trim_start().split_once(char::is_whitespace) else {
                continue;
            };
            let Some(path) = rest.split_whitespace().next() else {
                continue;
            };
            if !id.bytes().all(|c| c.is_ascii_hexdigit()) {
                continue;
            }
            // A pinned row ends in a label, not a single path token. Only
            // the ID is actionable, including when the name contains '/'.
            let path = if status == "pinned" {
                rest.trim_start()
            } else {
                path
            };
            panel.add(format!("{status} · {path}"), id, id, Document);
            if matches!(status, "accepted" | "pinned" | "proposed" | "declined") {
                if scoped {
                    panel.add(
                        format!("Assign from {status} · {path}"),
                        id,
                        id,
                        Assign("work"),
                    );
                }
                if interactive {
                    panel.add(
                        format!("Start agent from {status} · {path}"),
                        id,
                        id,
                        Assign("agent"),
                    );
                }
            }
        }
        panel.filter();
        panel
    }
    // Excerpts can contain spaces, slashes, and text that looks like an ID.
    // Only a separate continuation row can ask for the next read-only page.
    fn comment_row(&mut self, line: &str) {
        if let Some(warning) = line.strip_prefix("! ") {
            self.add(warning.into(), "", "", Info);
            return;
        }
        let mut fields = line.splitn(3, "  ");
        let (Some(id), Some(kind), Some(text)) = (fields.next(), fields.next(), fields.next())
        else {
            return;
        };
        if id.len() != 40 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
            return;
        }
        match kind {
            "older" => self.add(
                "Search older comments".into(),
                &format!("{id} {text}"),
                "",
                OlderComments,
            ),
            "passage" | "note" | "original" | "current" => {
                let read = if kind == "current" {
                    "read-note"
                } else {
                    "preview"
                };
                self.add(format!("{kind} · {text}"), id, id, CommentMatch(read));
            }
            _ => (),
        }
    }
    fn local(&mut self, title: &str, hint: &str, terms: &str, action: Action) {
        if let Launch(goal, path) = action {
            for b in launch::BUILTINS {
                self.add(
                    title.replace("{}", b.name),
                    hint,
                    &format!("{terms} {}", b.key),
                    Start(b.key, goal, path),
                );
            }
        } else {
            self.add(title.into(), hint, terms, action);
        }
    }
    fn grouped(&self) -> bool {
        self.heading == "Commands" && self.link.is_none() && !self.prompt
    }
    fn add(&mut self, title: String, hint: &str, aliases: &str, action: Action) {
        let terms = format!("{title} {aliases}").to_lowercase();
        self.entries.push(Entry {
            title,
            hint: hint.into(),
            terms,
            action,
        });
    }
    // A toolbar click enters the same prompt as a palette selection.
    pub(super) fn field(v: &mut View, field: &str) -> Option<Self> {
        let mut panel = Self::new(&v.provider);
        let Some(index) = panel.results.iter().position(|&(_, i)| {
            matches!(
                panel.entries[i].action, Browse(op)|Prompt(op) if op==field
            )
        }) else {
            v.notice = "This provider does not offer that action".into();
            return None;
        };
        panel.selected = index;
        match panel.entry()?.action {
            Browse(topic) => {
                if !panel.browse(topic, v) {
                    return None;
                }
            }
            Prompt(_) => panel.prompt = true,
            _ => return None,
        }
        Some(panel)
    }
    fn filter(&mut self) {
        self.selected = 0;
        self.results.clear();
        let Ok(text) = std::str::from_utf8(&self.editor.text) else {
            return;
        };
        let query = text.trim().trim_start_matches('/').to_lowercase();
        for (i, e) in self.entries.iter().enumerate() {
            if self.group != 0
                && self.group
                    != match e.action {
                        Skill | Unavailable => 2,
                        Native(_) => 3,
                        _ => 1,
                    }
            {
                continue;
            }
            if query.split_whitespace().all(|word| e.terms.contains(word)) {
                // Stable declaration order for ties. Prefer titles over aliases.
                let rank = if e.terms.starts_with(&query) {
                    0
                } else if e.terms.contains(&query) {
                    1
                } else {
                    2
                };
                let group = match e.action {
                    Native(m) if query.eq_ignore_ascii_case(m.name) => 0,
                    Native(m) if quick(m.name).is_none() => 6,
                    Native(_) => 3,
                    _ => 0,
                };
                self.results.push((rank + group, i));
            }
        }
        self.results.sort_unstable();
    }
    fn entry(&self) -> Option<&Entry> {
        self.results
            .get(self.selected)
            .map(|&(_, i)| &self.entries[i])
    }
    pub(super) fn catalog(&mut self, data: &str) -> bool {
        if self.loading == Some("device") {
            return false;
        }
        let Some(topic) = self.loading.take() else {
            return false;
        };
        if self.settings_catalog(topic, data) {
            return true;
        }
        let direct = topic == "shortcuts";
        if direct && (self.prompt || self.heading != "Commands") {
            return true;
        }
        let mut menu = commands::Menu::browsing(if direct { "skills" } else { topic });
        menu.catalog(data);
        let entries = menu.entries.unwrap_or_default();
        if direct {
            for (id, desc) in entries {
                if commands::shortcut(&id) {
                    self.add(
                        format!("/{id}"),
                        if desc.is_empty() { "Skill" } else { &desc },
                        &desc,
                        Skill,
                    );
                }
            }
            for (id, detail) in menu.unavailable {
                if commands::shortcut(&id) {
                    self.add(format!("/{id}"), &detail, &detail, Unavailable);
                }
            }
            let selected = self.results.get(self.selected).map(|p| p.1);
            self.filter();
            if let Some(index) = selected.and_then(|id| self.results.iter().position(|p| p.1 == id))
            {
                self.selected = index;
            }
            return true;
        }
        self.empty = if entries.is_empty() && menu.unavailable.is_empty() {
            menu.failure
                .unwrap_or_else(|| "No choices available".into())
        } else {
            "No matches".into()
        };
        for (id, about) in entries {
            if topic == "model" {
                self.add(id, &about, &about, Model);
            } else {
                self.add(id, &about, &about, Skill);
            }
        }
        for (id, detail) in menu.unavailable {
            self.add(id, &detail, &detail, Unavailable);
        }
        if topic == "skills" {
            self.definitions(data);
        }
        self.filter();
        true
    }

    // Definitions, installed plugins and servers describe the provider.
    // None are skill invocations or running tasks.
    fn definitions(&mut self, data: &str) {
        for (key, name, detail, action) in data
            .lines()
            .filter_map(|line| {
                let (tag, row) = line.split_once('\t')?;
                let kind = match tag {
                    "agent" => "Agent definition",
                    "unavailable-agent" => "Agent definition",
                    "server" => "Server",
                    "plugin" => "Plugin",
                    _ => return None,
                };
                let (id, detail) = row.split_once('\t')?;
                if id.is_empty()
                    || id.len() > 128
                    || detail.chars().count() > 128
                    || row.chars().any(|c| c != '\t' && c.is_control())
                    || detail.contains('\t')
                {
                    return None;
                }
                Some((
                    kind,
                    id,
                    detail,
                    if tag == "unavailable-agent" {
                        Unavailable
                    } else {
                        Info
                    },
                ))
            })
            .take(256)
        {
            self.add(format!("{key} · {name}"), detail, detail, action);
        }
    }
    fn voice_choices(&mut self, v: &View, include_overrides: bool) {
        for choice in v.voice.choices() {
            if choice.id.is_empty() && !include_overrides {
                continue;
            }
            let title = if choice.active {
                format!("✓ {}", choice.title)
            } else {
                choice.title.into()
            };
            let action = if choice.id.is_empty() {
                Info
            } else {
                Voice(choice.id)
            };
            self.add(title, choice.about, choice.id, action);
        }
    }
    fn browse(&mut self, topic: &'static str, v: &mut View) -> bool {
        self.entries.clear();
        self.group = 0;
        self.loading = None;
        self.editor = Draft::default();
        self.capture(v);
        self.heading = match topic {
            "device" => {
                if !v.start_job(Task::Device, "") {
                    return false;
                }
                self.loading = Some(topic);
                self.empty = "Looking up live sessions…".into();
                "Finding sessions…"
            }
            "voice" => {
                self.voice_choices(v, true);
                "Choose voice mode"
            }
            _ => {
                if !v.request_catalog() {
                    return false;
                }
                self.loading = Some(topic);
                self.empty = "Loading…".into();
                match topic {
                    "model" => "Choose model",
                    "permissions" => {
                        self.permission_summary();
                        "Permissions"
                    }
                    "effort" => "Reasoning effort",
                    _ => "Choose skill",
                }
            }
        };
        self.filter();
        true
    }

    pub(super) fn pending(&self, task: Task) -> bool {
        match task {
            Task::Device => self.loading == Some("device"),
            Task::Route => self.routing.is_some(),
            _ => false,
        }
    }
    pub(super) fn devices(&mut self, text: &str) {
        self.heading = "Device sessions";
        self.loading = None;
        self.empty = "No live sessions found".into();
        let Some(root) = roost_client::device::parse(text) else {
            return;
        };
        let Some(hosts) = root.get("hosts") else {
            return;
        };
        for h in hosts.children().take(256) {
            let Some(endpoint) = Endpoint::from_record(h.value) else {
                continue;
            };
            self.roster(endpoint, h.value);
        }
        if !self.entries.is_empty() {
            self.empty = "No matches".into();
        }
        self.filter();
    }
    fn roster(&mut self, endpoint: Endpoint, host: lodestone_json::Value<'_>) {
        let Some(slots) = host.get("slots") else {
            return;
        };
        let provider = host.text("provider");
        let folder = wire::label(
            endpoint
                .cwd
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("/"),
        );
        let project = format!("{}", endpoint.cwd.display());
        let key = self.hosts.len();
        self.hosts.push(endpoint);
        for item in slots.children() {
            let row = item.value;
            let Some(n) = row
                .get("slot")
                .and_then(|v| v.raw_id().parse::<usize>().ok())
                .filter(|i| *i > 0)
            else {
                continue;
            };
            let agent = row.text("agent");
            let title = row.text("title");
            let name = if agent.is_empty() { &title } else { &agent };
            let state = row.text("state");
            self.add(
                format!(
                    "{} #{n}  {}  · {folder}",
                    launch::display_key(&provider),
                    wire::label(name)
                ),
                &wire::label(&state),
                &format!(
                    "{project} {title} {provider} {} {}",
                    row.text("model"),
                    row.text("thread")
                ),
                Live(key, n),
            );
        }
    }
    fn start(
        &mut self,
        v: &mut View,
        provider: &str,
        folder: &str,
        goal: Goal,
        beside: bool,
    ) -> bool {
        if !v.start_job(Task::Route, &format!("{provider}\t{folder}")) {
            return false;
        }
        self.entries.clear();
        self.results.clear();
        self.editor = Draft::default();
        self.prompt = false;
        self.heading = "Opening project";
        self.empty = "Connecting…".into();
        self.routing = Some((goal, beside));
        true
    }
    pub(super) fn routed(&self, data: &str) -> Option<Jump> {
        let (goal, beside) = self.routing?;
        Some(Jump {
            host: Endpoint::from_record(roost_client::device::parse(data)?)?,
            goal,
            beside,
        })
    }

    // None closes the panel, true activates its selection.
    fn navigate(&mut self, input: Input, size: Size, provider: &str) -> Option<bool> {
        let area = self.area(size);
        let mut accept = false;
        match input {
            Input::Key(Key::F(1), _) if self.heading == "Help" => return None,
            Input::Byte(9) | Input::Key(Key::BackTab, _) if self.grouped() => {
                self.group = (self.group + if input == Input::Byte(9) { 1 } else { 3 }) % 4;
                self.filter();
            }
            Input::Mouse(m)
                if m.kind == MouseKind::Motion && m.button == Button::None && !self.prompt =>
            {
                let (x, y) = (
                    usize::from(m.col).saturating_sub(1),
                    usize::from(m.row).saturating_sub(1),
                );
                if (area.x + 1..area.x + area.width - 1).contains(&x)
                    && (area.y + 2..area.y + 2 + area.count).contains(&y)
                {
                    let index = area.start + y - area.y - 2;
                    if index < self.results.len() {
                        self.selected = index;
                    }
                }
            }
            Input::Key(Key::Escape | Key::F(11), _) | Input::Byte(3 | 4 | 31) => return None,
            Input::Mouse(m) if m.kind == MouseKind::Press && m.mods.is_empty() => {
                let x = usize::from(m.col).saturating_sub(1);
                let y = usize::from(m.row).saturating_sub(1);
                if m.button == Button::Left {
                    if !(area.x..area.x + area.width).contains(&x)
                        || !(area.y..area.y + area.height).contains(&y)
                    {
                        return None;
                    }
                    if !self.prompt
                        && x > area.x
                        && x + 1 < area.x + area.width
                        && (area.y + 2..area.y + 2 + area.count).contains(&y)
                    {
                        let index = area.start + y - area.y - 2;
                        if index < self.results.len() {
                            self.selected = index;
                            accept = true;
                        }
                    }
                } else if !self.prompt {
                    match m.button {
                        Button::WheelUp => self.move_by(-1),
                        Button::WheelDown => self.move_by(1),
                        _ => {}
                    }
                }
            }
            Input::Key(Key::Up | Key::BackTab, _) if !self.prompt => self.move_by(-1),
            Input::Key(Key::Down, _) | Input::Byte(9) if !self.prompt => self.move_by(1),
            Input::Key(Key::PageUp, _) if !self.prompt => self.move_by(-(area.count as isize)),
            Input::Key(Key::PageDown, _) if !self.prompt => self.move_by(area.count as isize),
            Input::Byte(13 | 10) => accept = true,
            Input::Key(Key::Right, Mods::NONE)
                if !self.prompt
                    && self.editor.caret == self.editor.text.len()
                    && !self.editor.overflow =>
            {
                // Optional arguments never stand between a choice and Enter.
                match self.entry().map(|e| e.action) {
                    Some(Skill) => {
                        self.prompt = true;
                        self.editor = Draft::default();
                    }
                    Some(Model) if provider.split_whitespace().any(|c| c == "stage-effort") => {
                        let id = self.entry().unwrap().title.clone();
                        self.efforts(&id, true);
                    }
                    _ => {}
                }
            }
            Input::Byte(15)
                if self
                    .entry()
                    .is_some_and(|e| matches!(e.action, Live(..) | Start(..))) =>
            {
                accept = true
            }
            Input::Byte(15) | Input::Mouse(_) => {}
            Input::Key(Key::End, _) => self.editor.edit(Input::Byte(5)),
            Input::Pasted(0..=31 | 127) => {
                self.editor.overflow = true;
            }
            _ => {
                let limit = if self.prompt { 4096 } else { 128 };
                if self.editor.text.len() >= limit
                    && matches!(input, Input::Byte(32..=126 | 128..=255) | Input::Pasted(_))
                {
                    self.editor.overflow = true;
                } else {
                    // This single-line editor only inserts or deletes. A caret
                    // move must never change the action that Enter will run.
                    let len = self.editor.text.len();
                    self.editor.edit(input);
                    if !self.prompt && self.editor.text.len() != len {
                        self.filter();
                    }
                    self.error.clear();
                }
            }
        }
        Some(accept && !self.editor.overflow)
    }

    // Return a key only after closing. Reuse the regular pane dispatch including
    // voice ownership, loading a different slot and unsaved-draft protection.
    pub(super) fn input(mut self, input: Input, size: Size, v: &mut View) -> Option<Input> {
        if let Input::Byte(ch @ (b'?' | b':')) = input
            && ((ch == b'?' && self.heading == "Help") || (ch == b':' && self.grouped()))
            && self.editor.text.is_empty()
            && v.drafts[&v.slot].text.is_empty()
        {
            v.drafts.get_mut(&v.slot).unwrap().edit(input);
            return None;
        }
        if self.navigate(input, size, &v.provider)?
            && let Some(entry) = self.entry()
        {
            let beside = input == Input::Byte(15);
            match entry.action {
                Link(open) if !beside => {
                    self.follow_link(v, open);
                    return None;
                }
                Live(i, n) => {
                    v.jump = Some(Jump {
                        host: self.hosts[i].clone(),
                        goal: Goal::Live(n),
                        beside,
                    });
                    return None;
                }
                Start(provider, goal, path) => {
                    if path && !self.prompt {
                        self.prompt = true;
                        self.editor = Draft::default();
                    } else {
                        let folder = String::from_utf8_lossy(&self.editor.text);
                        let cwd = if path { folder.trim() } else { "" };
                        if path && !std::path::Path::new(cwd).is_absolute() {
                            self.error = "Enter an absolute directory path".into();
                        } else if !self.start(v, provider, &String::from(cwd), goal, beside) {
                            return None;
                        }
                    }
                    v.palette = Some(self);
                    return None;
                }
                _ => {}
            }
            if self.prompt {
                let Ok(text) = std::str::from_utf8(&self.editor.text) else {
                    v.palette = Some(self);
                    return None;
                };
                let value = text.trim();
                let (op, arg) = match entry.action {
                    Prompt(op @ ("name" | "me")) if !value.is_empty() => (op, String::from(value)),
                    Prompt("name" | "me") => {
                        self.error = "Name required".into();
                        ("", "".into())
                    }
                    Prompt("resume") => {
                        if value.is_empty()
                            || value.len() > 128
                            || !value
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                        {
                            self.error = "Enter a session ID".into();
                            ("", "".into())
                        } else {
                            ("resume", String::from(value))
                        }
                    }
                    Prompt("comments") if value.is_empty() => {
                        self.error = "Enter text to find in comments".into();
                        ("", "".into())
                    }
                    Prompt(op @ ("protocol" | "comments")) => (op, String::from(value)),
                    Assign(mode) if !value.is_empty() => {
                        ("touchstone", format!("{mode} {} {value}", entry.hint))
                    }
                    Assign(_) => {
                        self.error = "Enter a task".into();
                        ("", "".into())
                    }
                    Skill => (
                        "skill",
                        format!("{} {value}", entry.title.trim_start_matches('/')),
                    ),
                    Native(m) => {
                        let json = if value.is_empty() { "{}" } else { value };
                        if lodestone_json::Value::parse(json.as_bytes())
                            .is_ok_and(|v| v.raw()[0] == b'{')
                        {
                            ("call", format!("{} {json}", m.name))
                        } else {
                            self.error = "Expected a JSON object".into();
                            ("", "".into())
                        }
                    }
                    _ => ("", "".into()),
                };
                if !op.is_empty() {
                    v.execute(op, &arg);
                    return None;
                }
            } else {
                match entry.action {
                    Attention => {
                        v.picker = Some(Picker::live(v.slot, &v.provider));
                        v.picker_key(Input::Byte(9));
                        return None;
                    }
                    Shortcut(name) => return bindings::action(name),
                    Browse(topic) => {
                        if !self.browse(topic, v) {
                            return None;
                        }
                    }
                    Run(op @ ("send" | "queue")) => {
                        if !v.send_message_only(op == "queue") {
                            v.notice = "Type a message in the draft first".into();
                        }
                        return None;
                    }
                    OlderComments => {
                        v.touchstone(&format!("older-comments {}", entry.hint));
                        return None;
                    }
                    CommentMatch(read) => {
                        v.touchstone(&format!("{read} {}", entry.hint));
                        return None;
                    }
                    Document => {
                        v.touchstone(&format!("preview {}", entry.hint));
                        return None;
                    }
                    Run(op) => {
                        v.execute(op, "");
                        return None;
                    }
                    Info | Binding(_) | Unavailable => {}
                    Effort => {
                        if self.options.combined {
                            v.execute("model", &format!("{} {}", self.options.model, entry.title));
                        } else {
                            v.execute("effort", &entry.title);
                        }
                        return None;
                    }
                    Model => {
                        if protocol::legacy_models(&v.provider) {
                            v.execute("model", &entry.title);
                        } else {
                            // Apply before returning to the draft so the next
                            // Enter can send it with the selected model.
                            v.command("model", &entry.title);
                        }
                        return None;
                    }
                    Permission => {
                        v.execute("permission", &entry.title);
                        return None;
                    }
                    Skill => {
                        v.execute("skill", entry.title.trim_start_matches('/'));
                        return None;
                    }
                    Voice("mic shared") => {
                        v.execute("voice", "mic shared confirm");
                        return None;
                    }
                    Voice(id) => {
                        v.execute("voice", id);
                        return None;
                    }
                    Native(m) if quick(m.name).is_some() => {
                        v.execute("call", protocol::read_request(m));
                        return None;
                    }
                    _ => {
                        self.prompt = true;
                        self.editor = Draft::default();
                    }
                }
            }
        }
        v.palette = Some(self);
        None
    }

    fn move_by(&mut self, delta: isize) {
        self.selected = self
            .selected
            .saturating_add_signed(delta)
            .min(self.results.len().saturating_sub(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_titles_are_searchable_beyond_the_first_word() {
        let id = "1000000000000000000000000000000000000000";
        let rows = format!(
            "Touchstones · open ID\n{id}  pinned  Note abc123\n{id}  pinned  Two  words /new"
        );
        let panel = Palette::documents(&rows, "touchstone references");
        assert_eq!(panel.entries[0].title, "pinned · Note abc123");
        assert!(panel.entries[1].terms.contains("two  words /new"));
        assert_eq!(panel.entries[1].hint, id);
        assert!(matches!(panel.entries[1].action, Document));
    }

    #[test]
    fn comments_keep_the_entire_excerpt_and_a_separate_continuation() {
        let id = "1000000000000000000000000000000000000000";
        let rows = format!(
            "Touchstones · Comment search\n{id}  current  please  /new here\n{id}  older  /new here\n! Current files unavailable: 2"
        );
        let panel = Palette::documents(&rows, "touchstone references");
        assert_eq!(panel.entries.len(), 3);
        let first = panel.entry().expect("match");
        assert_eq!(first.hint, id);
        assert!(matches!(first.action, CommentMatch("read-note")));
        assert!(first.title.contains("please  /new here"));
        assert!(panel.entries[1].title.contains("older"));
        assert!(matches!(panel.entries[2].action, Info));
    }

    #[test]
    fn provider_methods_are_exactly_the_advertised_outbound_routes() {
        for provider in ["codex control", "claude control"] {
            let name = provider.split_whitespace().next().unwrap();
            let mut p = Palette::new(provider);
            let methods = protocol::catalog(name).unwrap().1;
            let mut actual = p.entries.iter().filter_map(|e| match e.action {
                Native(m) => Some(m.name),
                _ => None,
            });
            for m in methods.iter().filter(|m| protocol::call_route(name, m)) {
                assert_eq!(actual.next(), Some(m.name));
                if quick(m.name).is_some() {
                    assert!(
                        m.required.iter().all(|&key| key == "threadId"),
                        "{}",
                        m.name
                    );
                }
            }
            assert_eq!(actual.next(), None);
            for m in methods.iter().filter(|m| protocol::call_route(name, m)) {
                p.editor.text = m.name.as_bytes().into();
                p.filter();
                assert!(p.results.iter().any(
                    |&(_, i)| matches!(p.entries[i].action,Native(item) if item.name==m.name)
                ));
            }
        }
        for provider in ["claude observe", "codex observe", "custom control", ""] {
            let p = Palette::new(provider);
            assert!(!p.entries.iter().any(|e| matches!(e.action, Native(_))));
        }
        assert_eq!(quick("thread/delete"), None);
        assert_eq!(quick("set_permission_mode"), None);
    }

    #[test]
    fn claude_model_field_and_search_share_the_writable_picker() {
        for provider in ["claude send control models", "claude send control"] {
            let mut p = Palette::new(provider);
            p.editor.text = b"model".as_slice().into();
            p.filter();
            assert!(matches!(p.entry().unwrap().action, Browse("model")));
        }
        for provider in ["claude observe", "claude observe control", "custom control"] {
            let p = Palette::new(provider);
            assert!(
                !p.entries
                    .iter()
                    .any(|e| matches!(e.action, Browse("model")))
            );
        }
    }

    #[test]
    fn local_actions_win_over_native_matches_and_keep_their_bindings() {
        for &(_, _, _, action) in LOCAL {
            if let Shortcut(name) = action {
                assert!(bindings::action(name).is_some(), "{name}");
            }
        }
        let mut p = Palette::new("codex control models skills recent");
        for (query, title) in [
            ("new claude", "New Claude session"),
            ("new codex", "New Codex session"),
            ("new touchstone", "New Longhand session"),
            ("new longhand", "New Longhand session"),
            ("device", "Device sessions"),
            ("MODEL", "Choose model"),
            ("/skills", "Browse skills"),
            ("session resume", "Resume saved session"),
            ("limits rate", "Show rate limits"),
            ("keys", "Keyboard shortcuts"),
        ] {
            p.editor.text = query.as_bytes().into();
            p.filter();
            assert_eq!(p.entry().unwrap().title, title);
        }
    }
}
