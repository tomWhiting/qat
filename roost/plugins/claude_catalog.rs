//! What Claude Code offers here: commands, agent definitions, models, servers
//! and plugins. An adapter serves one project, configuration and identity, so
//! it keeps the latest handshake as the listing for a conversation without a
//! process. What a process reports afterwards describes that process alone.
//! Processes that gave the same handshake share one copy. Account details are
//! never retained.
use super::{
    Json, Value,
    control::{Controls, Settings},
    decode, quote,
};
use harness_wire::token;
use std::{collections::BTreeSet, env, fmt::Write as _, fs, io::Read as _, path::Path, rc::Rc};

const COMMANDS: usize = 1 << 20; // one reported command array
const OTHER: usize = 256 << 10; // one reported agent or model array
const NAMES: usize = 1024; // names in one turn report
const ROWS: usize = 512; // rows of one kind in a listing
const REPLY: usize = 768 << 10; // the host refuses a control result over 1 MiB
const LOCAL: usize = 128; // entries examined in one local directory
const TERMINAL: &str = "Runs only in the Claude Code terminal";
const UNLOADED: &str = "Found locally but not loaded by Claude Code";

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "one reported array up to 1 MiB, shared by the processes that reported it, and at most 1024 short names"
)]
struct Section {
    raw: Rc<str>,
    /// Names in the latest turn report, sorted. They decide what still exists.
    live: Option<Vec<String>>,
}

/// What one process has reported. Its turn reports and later changes never
/// reach another process.
#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "bounded copies of one process's latest reports, replaced in place"
)]
pub(super) struct Listing {
    loaded: bool,
    turn: bool,
    revision: u64,
    version: String,
    commands: Section,
    agents: Section,
    models: Rc<str>,
    skills: Vec<String>,
    terminal: Vec<String>,
    servers: String,
    plugins: String,
}

/// What the adapter knows without a process.
#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "the latest handshake, a few launch options and one settings record"
)]
pub(super) struct Catalog {
    /// The latest handshake. No turn report or later change is kept here.
    cold: Listing,
    /// Launch options this adapter passed to Claude. A declared mode that
    /// requires another one is not an available choice.
    granted: Vec<&'static str>,
    /// What a new conversation last started with, before any choice.
    initial: Settings,
}

/// One copy serves every process that reported the same text.
#[expect(clippy::disallowed_types, reason = "one shared reported array")]
fn shared(known: &Rc<str>, raw: &str) -> Rc<str> {
    if **known == *raw {
        known.clone()
    } else {
        raw.into()
    }
}

struct Found {
    kind: &'static str,
    source: &'static str,
    location: &'static str,
    #[expect(clippy::disallowed_types, reason = "one local entry name")]
    name: String,
}

fn array(value: Option<Value<'_>>, limit: usize) -> Option<&str> {
    let raw = token(value?);
    (raw.starts_with('[') && raw.len() <= limit).then_some(raw)
}

fn entries(raw: &str) -> impl Iterator<Item = Value<'_>> {
    Value::parse(raw.as_bytes())
        .ok()
        .into_iter()
        .flat_map(|list| list.children())
        .map(|entry| entry.value)
}

#[expect(clippy::disallowed_types, reason = "one decoded entry name")]
fn name_of(item: Value<'_>) -> String {
    if item.raw().starts_with(b"\"") {
        decode(item)
    } else {
        item.text("name")
    }
}

/// A name a prompt can carry after a slash.
pub(super) fn label(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with('/')
        && !name.chars().any(|c| c.is_control() || c.is_whitespace())
}

fn plain(name: &str) -> bool {
    !name.is_empty() && name.len() <= 128 && !name.chars().any(char::is_control)
}

fn clip(text: &str, max: usize) -> &str {
    &text[..text.floor_char_boundary(text.len().min(max))]
}

#[expect(clippy::disallowed_types, reason = "at most 1024 short names")]
fn names(value: Option<Value<'_>>) -> Vec<String> {
    let mut out: Vec<String> = value
        .filter(|v| v.raw().starts_with(b"["))
        .into_iter()
        .flat_map(|list| list.children())
        .map(|entry| name_of(entry.value))
        .filter(|name| plain(name))
        .take(NAMES)
        .collect();
    out.sort();
    out.dedup();
    out
}

#[expect(clippy::disallowed_types, reason = "sorted names of one report")]
fn has(sorted: &[String], name: &str) -> bool {
    sorted.binary_search_by(|n| n.as_str().cmp(name)).is_ok()
}

#[expect(clippy::disallowed_types, reason = "one listing under construction")]
fn field(out: &mut String, key: &str, value: &str, max: usize) {
    if !value.is_empty() {
        let _ = write!(out, r#","{key}":{}"#, quote(clip(value, max)));
    }
}

/// Rebuild a reported list from chosen fields. Local paths stay behind.
#[expect(clippy::disallowed_types, reason = "one bounded list of short labels")]
fn listed(value: Option<Value<'_>>, keys: &[&str]) -> Option<String> {
    let list = value.filter(|v| v.raw().starts_with(b"["))?;
    let mut out = String::from("[");
    for item in list.children().take(ROWS).map(|entry| entry.value) {
        let name = name_of(item);
        if !plain(&name) || out.len() > OTHER {
            continue;
        }
        if out.len() > 1 {
            out.push(',');
        }
        let _ = write!(out, r#"{{"name":{}"#, quote(&name));
        if item.raw().starts_with(b"{") {
            for key in keys {
                field(&mut out, key, &item.text(key), 128);
            }
        }
        out.push('}');
    }
    out.push(']');
    Some(out)
}

/// The name an entry declares for itself in its leading front matter.
#[expect(clippy::disallowed_types, reason = "a 2 KiB sample of one local file")]
fn declared(path: &Path) -> Option<String> {
    let mut sample = String::new();
    let file = fs::File::open(path).ok()?;
    file.take(2048).read_to_string(&mut sample).ok()?;
    let mut lines = sample.lines();
    if lines.next()?.trim_end() != "---" {
        return None;
    }
    lines
        .take_while(|line| line.trim_end() != "---")
        .find_map(|line| line.strip_prefix("name:"))
        .map(|name| name.trim().trim_matches(['"', '\'']).into())
}

/// Look where a person keeps skills, commands and agents for this project.
/// Names only, at most 128 entries per directory and 2 KiB from each file.
#[expect(
    clippy::disallowed_types,
    reason = "at most 128 names from each of nine directories and one path at a time"
)]
fn local(project: &Path, config: Option<&Path>) -> Vec<Found> {
    let mut out = Vec::new();
    let roots = [
        (Some(project.join(".claude")), "project", ".claude"),
        (Some(project.join(".agents")), "project", ".agents"),
        (config.map(Path::to_path_buf), "user", "config"),
    ];
    for (root, source, location) in roots {
        let Some(root) = root else {
            continue;
        };
        for (folder, kind) in [
            ("skills", "skill"),
            ("commands", "command"),
            ("agents", "agent"),
        ] {
            let Ok(list) = fs::read_dir(root.join(folder)) else {
                continue;
            };
            for entry in list.take(LOCAL).flatten() {
                let path = entry.path();
                let name = if kind == "skill" {
                    let file = path.join("SKILL.md");
                    if !file.is_file() {
                        continue;
                    }
                    declared(&file).or_else(|| Some(path.file_name()?.to_str()?.into()))
                } else if path.extension().is_some_and(|e| e == "md") && path.is_file() {
                    let stem = path.file_stem().and_then(|s| s.to_str()).map(Into::into);
                    if kind == "agent" {
                        declared(&path).or(stem)
                    } else {
                        stem
                    }
                } else {
                    None
                };
                if let Some(name) = name.filter(|n| label(n)) {
                    out.push(Found {
                        kind,
                        source,
                        location,
                        name,
                    });
                }
            }
        }
    }
    out
}

/// The adapter runs in the project. Claude's own directory may be elsewhere.
#[expect(clippy::disallowed_types, reason = "one configuration path")]
fn here() -> Vec<Found> {
    let config = env::var_os("CLAUDE_CONFIG_DIR")
        .map(std::path::PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| Path::new(&home).join(".claude")));
    local(Path::new("."), config.as_deref())
}

#[expect(
    clippy::disallowed_types,
    reason = "one bounded listing, its name sets and replaced report copies"
)]
impl Listing {
    /// Advances whenever the set of runnable commands changes.
    pub(super) fn revision(&self) -> u64 {
        self.revision
    }

    fn runnable(&self) -> Vec<String> {
        let mut out = match &self.commands.live {
            Some(live) => live.clone(),
            None => {
                let mut out: Vec<String> = entries(&self.commands.raw)
                    .map(name_of)
                    .filter(|name| label(name))
                    .take(NAMES)
                    .collect();
                out.sort();
                out.dedup();
                out
            }
        };
        out.retain(|name| !has(&self.terminal, name));
        out
    }

    fn update(&mut self, change: impl FnOnce(&mut Self)) {
        let before = self.runnable();
        change(self);
        if !self.loaded || before != self.runnable() {
            self.revision += 1;
        }
    }

    /// The reply to `initialize`. It precedes any prompt and omits which
    /// commands are skills or terminal-only, plus servers and plugins. It
    /// also becomes the listing for a conversation without a process.
    pub(super) fn handshake(&mut self, body: Value<'_>, catalog: &mut Catalog) {
        let cold = &mut catalog.cold;
        self.update(|c| {
            if let Some(raw) = array(body.get("commands"), COMMANDS) {
                c.commands = Section {
                    raw: shared(&cold.commands.raw, raw),
                    live: None,
                };
            }
            if let Some(raw) = array(body.get("agents"), OTHER) {
                c.agents = Section {
                    raw: shared(&cold.agents.raw, raw),
                    live: None,
                };
            }
            if let Some(raw) = array(body.get("models"), OTHER) {
                c.models = shared(&cold.models, raw);
            }
            c.version = clip(&body.text("claude_code_version"), 64).into();
        });
        self.loaded = true;
        cold.loaded = true;
        cold.version.clone_from(&self.version);
        cold.commands.raw = self.commands.raw.clone();
        cold.agents.raw = self.agents.raw.clone();
        cold.models = self.models.clone();
    }

    /// `system/init` opens every turn with the names then in force.
    pub(super) fn turn(&mut self, row: Value<'_>) {
        self.update(|c| {
            if row.get("slash_commands").is_some() {
                c.commands.live = Some(names(row.get("slash_commands")));
            }
            if row.get("agents").is_some() {
                c.agents.live = Some(names(row.get("agents")));
            }
            if row.get("skills").is_some() {
                c.skills = names(row.get("skills"));
            }
            if row.get("terminal_slash_commands").is_some() {
                c.terminal = names(row.get("terminal_slash_commands"));
            }
            if let Some(list) = listed(row.get("mcp_servers"), &["status"]) {
                c.servers = list;
            }
            if let Some(list) = listed(row.get("plugins"), &["source"]) {
                c.plugins = list;
            }
            c.turn = true;
        });
    }

    /// `system/commands_changed` carries the whole replacement list.
    pub(super) fn replaced(&mut self, row: Value<'_>) {
        if let Some(raw) = array(row.get("commands"), COMMANDS) {
            self.update(|c| {
                c.commands = Section {
                    raw: raw.into(),
                    live: None,
                }
            });
        }
    }

    /// None when Claude reports no such command. Otherwise whether a prompt
    /// can run it outside the terminal. An alias answers for its command.
    pub(super) fn command(&self, name: &str) -> Option<bool> {
        let live = |n: &str| self.commands.live.as_ref().is_none_or(|l| has(l, n));
        let own = entries(&self.commands.raw).find_map(|item| {
            let primary = name_of(item);
            (primary == name
                || item
                    .get("aliases")
                    .filter(|a| a.raw().starts_with(b"["))
                    .is_some_and(|a| a.children().any(|c| c.value.equals_str(name))))
            .then_some(primary)
        });
        let primary = match own {
            Some(primary) if live(&primary) => primary,
            Some(_) => return None,
            None if self.commands.live.as_ref().is_some_and(|l| has(l, name)) => name.into(),
            None => return None,
        };
        Some(!has(&self.terminal, &primary))
    }

    /// The listed choice that stands for a model ID Claude reports.
    pub(super) fn alias(&self, resolved: &str) -> String {
        let mut first = None;
        for item in entries(&self.models) {
            if item.text("resolvedModel") != resolved {
                continue;
            }
            let value = item.text("value");
            if !plain(&value) {
                continue;
            }
            // Several choices can share a model. Prefer the one named for it.
            if resolved.contains(&value) {
                return value;
            }
            first.get_or_insert(value);
        }
        first.unwrap_or_else(|| resolved.into())
    }

    fn command_row(&self, item: Option<Value<'_>>, name: &str, out: &mut String) {
        let _ = write!(out, r#"{{"name":{}"#, quote(name));
        if let Some(item) = item.filter(|i| i.raw().starts_with(b"{")) {
            let mut about = item.text("description");
            let ending = item.text("descriptionEnding");
            if !ending.is_empty() && about.ends_with(&ending) {
                about.truncate(about.len() - ending.len());
            }
            field(out, "description", &about, 1024);
            field(out, "argumentHint", &item.text("argumentHint"), 256);
            let source = item.text("source");
            if !source.is_empty() {
                field(out, "source", &source, 64);
            } else if item.get("builtin").is_some_and(|b| b.raw() == b"true") {
                out.push_str(r#","source":"builtin""#);
            }
            if let Some(aliases) = array(item.get("aliases"), 512) {
                let _ = write!(out, r#","aliases":{aliases}"#);
            }
        }
        if self.turn {
            let kind = if has(&self.skills, name) {
                "skill"
            } else {
                "command"
            };
            let _ = write!(out, r#","kind":"{kind}""#);
        }
        if has(&self.terminal, name) {
            let _ = write!(out, r#","interactiveOnly":true,"reason":"{TERMINAL}""#);
        }
        out.push('}');
    }

    fn commands(&self, found: &[Found], out: &mut String) {
        let start = out.len();
        let mut seen = BTreeSet::<String>::new();
        let mut put = |out: &mut String, name: &str, item: Option<Value<'_>>| {
            if seen.len() < ROWS && out.len() < REPLY && seen.insert(name.into()) {
                if out.len() > start {
                    out.push(',');
                }
                self.command_row(item, name, out);
            }
        };
        let live = |n: &str| self.commands.live.as_ref().is_none_or(|l| has(l, n));
        // Runnable entries first. A host that keeps fewer rows drops the rest.
        for terminal in [false, true] {
            for item in entries(&self.commands.raw) {
                let name = name_of(item);
                if label(&name) && live(&name) && has(&self.terminal, &name) == terminal {
                    put(out, &name, Some(item));
                }
            }
            // Reported for the turn but absent from the last full list.
            for name in self.commands.live.iter().flatten() {
                if label(name) && has(&self.terminal, name) == terminal {
                    put(out, name, None);
                }
            }
        }
        for entry in found.iter().filter(|f| f.kind != "agent") {
            if self.command(&entry.name).is_none() && seen.len() < ROWS && out.len() < REPLY {
                if !seen.insert(entry.name.clone()) {
                    continue;
                }
                if out.len() > start {
                    out.push(',');
                }
                let _ = write!(
                    out,
                    r#"{{"name":{},"kind":"{}","source":"{}","location":"{}","enabled":false,"reason":"{UNLOADED}"}}"#,
                    quote(&entry.name),
                    entry.kind,
                    entry.source,
                    entry.location
                );
            }
        }
    }

    fn agents(&self, found: &[Found], out: &mut String) {
        let start = out.len();
        let mut seen = BTreeSet::<String>::new();
        let live = |n: &str| self.agents.live.as_ref().is_none_or(|l| has(l, n));
        for item in entries(&self.agents.raw) {
            let name = name_of(item);
            if !plain(&name) || !live(&name) || seen.len() == ROWS || out.len() > REPLY {
                continue;
            }
            if !seen.insert(name.clone()) {
                continue;
            }
            if out.len() > start {
                out.push(',');
            }
            let _ = write!(out, r#"{{"name":{}"#, quote(&name));
            if item.raw().starts_with(b"{") {
                field(out, "description", &item.text("description"), 1024);
                field(out, "model", &item.text("model"), 128);
            }
            out.push('}');
        }
        for name in self.agents.live.iter().flatten() {
            if seen.len() < ROWS && out.len() < REPLY && seen.insert(name.clone()) {
                if out.len() > start {
                    out.push(',');
                }
                let _ = write!(out, r#"{{"name":{}}}"#, quote(name));
            }
        }
        for entry in found.iter().filter(|f| f.kind == "agent") {
            if seen.len() < ROWS && out.len() < REPLY && seen.insert(entry.name.clone()) {
                if out.len() > start {
                    out.push(',');
                }
                let _ = write!(
                    out,
                    r#"{{"name":{},"source":"{}","location":"{}","enabled":false,"reason":"{UNLOADED}"}}"#,
                    quote(&entry.name),
                    entry.source,
                    entry.location
                );
            }
        }
    }
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one bounded listing under construction"
)]
impl Catalog {
    pub(super) fn loaded(&self) -> bool {
        self.cold.loaded
    }
    pub(super) fn grant(&mut self, option: &'static str) {
        self.granted.push(option);
    }
    /// Whether this adapter may ask Claude for a mode at all.
    pub(super) fn offers(&self, mode: &str) -> bool {
        harness_claude::PERMISSION_MODES
            .iter()
            .any(|(id, _, needs)| *id == mode && (needs.is_empty() || self.granted.contains(needs)))
    }

    /// A process without a conversation has reported its settings.
    pub(super) fn began(&mut self, state: &Settings) {
        self.initial = state.clone();
    }

    /// One object answers every listing. A host reads the parts it knows.
    /// Without a process the latest handshake stands in.
    fn render(
        &self,
        listing: Option<&Listing>,
        found: &[Found],
        controls: Option<&Controls>,
    ) -> String {
        let view = listing.unwrap_or(&self.cold);
        let mut out = String::with_capacity(view.commands.raw.len() + view.models.len() + 4096);
        let stage = if view.turn { "turn" } else { "handshake" };
        let _ = write!(
            out,
            r#"{{"stage":"{stage}","version":{},"commands":["#,
            quote(&view.version)
        );
        view.commands(found, &mut out);
        out.push_str(r#"],"agents":["#);
        view.agents(found, &mut out);
        let empty = |list: &str| {
            if list.is_empty() {
                "[]".into()
            } else {
                String::from(list)
            }
        };
        // Declared modes, the choices open to this session and, under
        // settings, the mode Claude confirmed are three separate answers.
        let _ = write!(
            out,
            r#"],"models":{},"servers":{},"plugins":{},"modes":["#,
            empty(&view.models),
            empty(&view.servers),
            empty(&view.plugins)
        );
        let refused = controls.map_or(&[][..], Controls::refused);
        let declared = harness_claude::PERMISSION_MODES;
        for (n, (id, about, needs)) in declared.iter().enumerate() {
            let comma = if n == 0 { "" } else { "," };
            let _ = write!(
                out,
                r#"{comma}{{"id":"{id}","description":{}"#,
                quote(about)
            );
            if !needs.is_empty() {
                let _ = write!(out, r#","requires":"{needs}""#);
            }
            out.push('}');
        }
        out.push_str(r#"],"permissions":["#);
        let mut first = true;
        for (id, about, _) in declared {
            if self.offers(id) && !refused.iter().any(|(mode, _)| mode == id) {
                let comma = if first { "" } else { "," };
                first = false;
                let _ = write!(
                    out,
                    r#"{comma}{{"id":"{id}","description":{}}}"#,
                    quote(about)
                );
            }
        }
        out.push_str(r#"],"unavailable":["#);
        first = true;
        let mut closed = |out: &mut String, id: &str, reason: &str| {
            let comma = if first { "" } else { "," };
            first = false;
            let _ = write!(
                out,
                r#"{comma}{{"setting":"permission","id":{},"reason":{}}}"#,
                quote(id),
                quote(reason)
            );
        };
        for (id, _, needs) in declared {
            if !self.offers(id) {
                closed(&mut out, id, &format!("Claude was started without {needs}"));
            }
        }
        for (mode, reason) in refused {
            closed(&mut out, mode, reason);
        }
        out.push(']');
        let state = controls.map_or(&self.initial, Controls::state);
        if !state.is_empty() {
            out.push_str(r#","settings":{"#);
            state.fields(&mut out);
            out.push('}');
        }
        out.push('}');
        out
    }

    pub(super) fn reply(&self, run: &str, listing: Option<&Listing>, controls: Option<&Controls>) {
        println!(
            r#"{{"event":"control","run":{run},"result":{}}}"#,
            self.render(listing, &here(), controls)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(raw: &str) -> Value<'_> {
        Value::parse(raw.as_bytes()).unwrap()
    }

    #[test]
    fn reports_replace_reconcile_and_never_carry_private_fields() {
        let mut base = Catalog::default();
        let mut c = Listing::default();
        assert!(!base.loaded() && c.command("review").is_none());
        let hello = concat!(
            r#"{"account":{"email":"person@example.invalid"},"claude_code_version":"9.9","#,
            r#""commands":[{"name":"review","description":"Check work (project)","descriptionEnding":" (project)","#,
            r#""source":"project","argumentHint":"FILE","aliases":["rv"]},{"name":"review","description":"again"},"#,
            r#"{"name":"color","description":"Pick","builtin":true},{"name":"bad name"},{"name":"old"}],"#,
            r#""agents":[{"name":"Explore","description":"Find","model":"inherit"}],"#,
            r#""models":[{"value":"default","resolvedModel":"m-opus-1"},{"value":"opus","resolvedModel":"m-opus-1"},"#,
            r#"{"value":"haiku","resolvedModel":"m-haiku-1","supportedEffortLevels":["low"]}]}"#
        );
        c.handshake(value(hello), &mut base);
        let first = c.revision();
        let out = base.render(Some(&c), &[], None);
        // The handshake also answers for a conversation without a process.
        assert_eq!(out, base.render(None, &[], None));
        assert!(base.loaded() && value(&out).text("stage") == "handshake");
        assert!(out.contains(r#"{"name":"review","description":"Check work","argumentHint":"FILE","source":"project","aliases":["rv"]}"#));
        assert_eq!(out.matches(r#""name":"review""#).count(), 1);
        assert!(!out.contains("example.invalid") && !out.contains("bad name"));
        assert!(out.contains(r#""supportedEffortLevels":["low"]"#));
        // Every declared mode is listed. One needing an option Claude was
        // started without is not a choice until this adapter grants it.
        let ids = |key: &str, out: &str| -> Vec<String> {
            let list = value(out).get(key).unwrap();
            list.children().map(|m| m.value.text("id")).collect()
        };
        let needy: Vec<_> = harness_claude::PERMISSION_MODES
            .iter()
            .filter(|m| !m.2.is_empty())
            .collect();
        assert!(
            !needy.is_empty() && ids("modes", &out).len() == harness_claude::PERMISSION_MODES.len()
        );
        assert!(ids("permissions", &out).contains(&"plan".into()));
        for (id, _, needs) in &needy {
            assert!(!ids("permissions", &out).contains(&(*id).into()) && !base.offers(id));
            assert!(ids("unavailable", &out).contains(&(*id).into()) && out.contains(needs));
        }
        let mut open = Catalog::default();
        open.grant(needy[0].2);
        assert!(
            open.offers(needy[0].0)
                && ids("permissions", &open.render(None, &[], None)).contains(&needy[0].0.into())
        );
        assert!(!base.offers("undeclared"));
        assert_eq!(c.command("rv"), Some(true));
        assert_eq!(c.command("color"), Some(true));
        assert_eq!(
            (c.alias("m-opus-1"), c.alias("m-haiku-1")),
            ("opus".into(), "haiku".into())
        );
        assert_eq!(c.alias("unlisted"), "unlisted");
        // Without a process a listing gives what a new conversation starts with.
        assert!(!out.contains(r#""settings""#));
        base.began(&Settings {
            model: "opus".into(),
            permission: "default".into(),
            ..Settings::default()
        });
        let out = base.render(None, &[], None);
        assert!(out.ends_with(r#","settings":{"model":"opus","permission":"default"}}"#));

        // A turn report classifies, removes and adds. Paths stay behind.
        c.turn(value(concat!(
            r#"{"slash_commands":["review","color","added"],"skills":["review"],"terminal_slash_commands":["color"],"#,
            r#""agents":["Explore","Later"],"mcp_servers":[{"name":"docs","status":"connected","token":"secret"}],"#,
            r#""plugins":[{"name":"p","path":"/private/place","source":"p@market"}]}"#
        )));
        assert!(c.revision() > first);
        let out = base.render(Some(&c), &[], None);
        assert!(value(&out).text("stage") == "turn" && !out.contains(r#""name":"old""#));
        assert!(
            out.contains(r#""kind":"skill"}"#)
                && out.contains(r#"{"name":"added","kind":"command"}"#)
        );
        assert!(out.contains(r#""interactiveOnly":true"#) && out.contains(r#"{"name":"Later"}"#));
        assert!(out.contains(r#"[{"name":"docs","status":"connected"}]"#));
        assert!(out.contains(r#"[{"name":"p","source":"p@market"}]"#));
        assert!(!out.contains("secret") && !out.contains("/private/place"));
        assert!(out.find(r#""name":"added""#) < out.find(r#""name":"color""#));
        assert_eq!(
            (c.command("color"), c.command("old"), c.command("added")),
            (Some(false), None, Some(true))
        );

        // An unchanged report keeps the revision. A replacement advances it.
        let steady = c.revision();
        c.turn(value(r#"{"slash_commands":["added","color","review"]}"#));
        assert_eq!(c.revision(), steady);
        c.replaced(value(
            r#"{"commands":[{"name":"fresh","description":"New"}]}"#,
        ));
        assert!(
            c.revision() > steady
                && c.command("fresh") == Some(true)
                && c.command("review").is_none()
        );
        c.replaced(value(r#"{"commands":"invalid"}"#));
        assert_eq!(c.command("fresh"), Some(true));

        // What one process reported never reaches another, nor a
        // conversation without one. An equal handshake is held once.
        let mut other = Listing::default();
        other.handshake(value(hello), &mut base);
        assert!(Rc::ptr_eq(&other.commands.raw, &base.cold.commands.raw));
        assert!(!Rc::ptr_eq(&c.commands.raw, &base.cold.commands.raw));
        other.turn(value(r#"{"slash_commands":["review"],"skills":[]}"#));
        assert_eq!(
            (c.command("fresh"), c.command("review"), c.command("old")),
            (Some(true), None, None)
        );
        assert_eq!((other.command("fresh"), other.command("old")), (None, None));
        let cold = base.render(None, &[], None);
        assert!(value(&cold).text("stage") == "handshake" && cold.contains(r#""name":"old""#));
        assert!(!cold.contains("fresh") && !cold.contains("interactiveOnly"));
        let mine = base.render(Some(&c), &[], None);
        assert!(mine.contains(r#""name":"fresh""#) && !mine.contains(r#""name":"old""#));
        // A newer handshake replaces the cold listing and no process's own.
        other.handshake(value(r#"{"commands":[{"name":"newer"}]}"#), &mut base);
        assert!(base.render(None, &[], None).contains(r#""name":"newer""#));
        assert_eq!((c.command("newer"), c.command("fresh")), (None, Some(true)));
    }

    #[test]
    fn local_entries_are_named_from_bounded_samples() {
        let root = std::env::current_exe().unwrap().with_extension("local");
        let _ = fs::remove_dir_all(&root);
        let write = |path: &str, body: &str| {
            let file = root.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, body).unwrap();
        };
        write(
            "p/.claude/skills/dir-name/SKILL.md",
            "---\nname: \"declared\"\n---\n",
        );
        write(
            "p/.agents/skills/plain/SKILL.md",
            "No front matter\nname: ignored\n",
        );
        write("p/.agents/skills/empty/README.md", "not a skill");
        write("p/.claude/commands/run-it.md", "---\nname: unused\n---\n");
        write("p/.claude/commands/notes.txt", "not a command");
        write("p/.claude/commands/bad name.md", "");
        write(
            "c/agents/file.md",
            &format!("---\n{}name: late\n---\n", "x: y\n".repeat(600)),
        );
        let found = local(&root.join("p"), Some(&root.join("c")));
        let mut seen: Vec<_> = found
            .iter()
            .map(|f| (f.kind, f.location, f.name.as_str()))
            .collect();
        seen.sort();
        assert_eq!(
            seen,
            [
                ("agent", "config", "file"),
                ("command", ".claude", "run-it"),
                ("skill", ".agents", "plain"),
                ("skill", ".claude", "declared"),
            ]
        );
        // Only what Claude has not loaded is listed, and never as enabled.
        let mut base = Catalog::default();
        Listing::default().handshake(
            value(r#"{"commands":[{"name":"declared"}],"agents":[{"name":"file"}]}"#),
            &mut base,
        );
        let out = base.render(None, &found, None);
        assert_eq!(out.matches(r#""enabled":false"#).count(), 2);
        assert!(out.contains(r#"{"name":"plain","kind":"skill","source":"project","location":".agents","enabled":false"#));
        assert!(local(&root.join("absent"), None).is_empty());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn listing_stays_within_the_host_limit() {
        let mut raw = String::from(r#"{"commands":["#);
        for n in 0..2000 {
            let _ = write!(
                raw,
                r#"{{"name":"c{n}","description":"{}"}},"#,
                "d".repeat(400)
            );
        }
        raw.push_str(r#"{"name":"last"}]}"#);
        let mut base = Catalog::default();
        let mut c = Listing::default();
        c.handshake(value(&raw), &mut base);
        let out = base.render(Some(&c), &[], None);
        assert!(
            out.len() < 1 << 20 && value(&out).get("commands").unwrap().children().count() <= ROWS
        );
        assert_eq!(c.command("c1999"), Some(true));
    }
}
