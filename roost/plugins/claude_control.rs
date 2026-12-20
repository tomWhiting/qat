//! Controls share Claude's stdin/stdout with turns. Their lifetimes differ:
//! queries belong to this process, permissions to one turn within it. Startup
//! and settings changes run one at a time. A prompt waits until Claude has
//! confirmed each of them, and is never sent after a refusal.
use super::{Json, Value, Worker, catalog::Catalog, check_id, decode, quote};
use harness_claude::{Kind, names, parse, reply, request};
use harness_wire::{object, token};
use std::{
    collections::VecDeque,
    fmt::Write as _,
    time::{Duration, Instant},
};

const QUERY_LIMIT: usize = 4;
const STEP_LIMIT: usize = 8;
const WAIT_LIMIT: usize = 4;
const REFUSALS: usize = 8;
const QUERY_TIMEOUT: Duration = Duration::from_secs(10);
const PERMISSION_TIMEOUT: Duration = Duration::from_secs(120);

/// Values Claude has reported for one conversation. Empty means unknown.
#[derive(Default, Clone, PartialEq)]
#[expect(clippy::disallowed_types, reason = "four short identifiers")]
pub(super) struct Settings {
    /// The listed choice. `resolved` is the model ID Claude runs for it.
    pub(super) model: String,
    pub(super) resolved: String,
    pub(super) effort: String,
    pub(super) permission: String,
}

pub(super) fn valid(value: &str) -> bool {
    !value.is_empty() && value.len() <= 128 && !value.chars().any(char::is_control)
}

#[expect(clippy::disallowed_types, reason = "one decoded short identifier")]
fn string(value: Option<Value<'_>>) -> String {
    value
        .filter(|v| v.raw().starts_with(b"\""))
        .map(decode)
        .filter(|v| valid(v))
        .unwrap_or_default()
}

#[expect(
    clippy::disallowed_types,
    reason = "one settings object under construction"
)]
impl Settings {
    pub(super) fn acceptable(&self) -> bool {
        [&self.model, &self.effort, &self.permission]
            .iter()
            .all(|v| v.is_empty() || valid(v))
    }
    pub(super) fn is_empty(&self) -> bool {
        self.model.is_empty() && self.effort.is_empty() && self.permission.is_empty()
    }
    /// Members of a JSON object. Unknown values are left out.
    pub(super) fn fields(&self, out: &mut String) {
        let mut first = true;
        for (key, value) in [
            ("model", &self.model),
            ("resolved", &self.resolved),
            ("effort", &self.effort),
            ("permission", &self.permission),
        ] {
            if !value.is_empty() {
                let comma = if first { "" } else { "," };
                first = false;
                let _ = write!(out, r#"{comma}"{key}":{}"#, quote(value));
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Change {
    Start,
    Read,
    Model,
    Effort,
    Mode,
}

/// Who is waiting on a step: nobody, the withheld prompt or a host request.
#[expect(clippy::disallowed_types, reason = "one short host request ID")]
enum Purpose {
    Quiet,
    Gate,
    Host(String),
    /// Brings a replacement process back to its conversation's choices.
    Restore,
}

#[expect(clippy::disallowed_types, reason = "one short setting value")]
struct Step {
    change: Change,
    value: String,
    purpose: Purpose,
    /// An effort is applied first and then read back. Claude accepts and
    /// silently drops a level the model lacks. A mode whose acknowledgement
    /// names none waits for Claude's own report.
    applied: bool,
}

/// What a passed-through control changes when Claude accepts it.
#[expect(clippy::disallowed_types, reason = "one short requested value")]
enum Seen {
    Other,
    Model(String),
    Mode(String),
    /// Whether the flags name an effort level, and whether they reset it.
    Flags(Option<bool>),
}

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "at most four queries, eight queued and three restoring steps, four waiters, eight refusals and one approval per worker"
)]
pub(super) struct Controls {
    serial: u64,
    calls: harness_wire::Calls<String, (String, Seen), QUERY_LIMIT>,
    permission: Option<Permission>,
    steps: VecDeque<Step>,
    active: Option<(String, Instant)>,
    waiting: Vec<String>,
    ready: bool,
    state: Settings,
    told: Settings,
    told_revision: u64,
    /// The mode Claude reported while a change was in flight.
    mode_report: Option<String>,
    /// The model choice Claude last accepted and the ID it gave for it.
    requested: String,
    accepted: String,
    /// An effort level set on this process, as opposed to the model default.
    effort_set: bool,
    /// Model, effort and permission chosen for this conversation. They are
    /// carried to a replacement process. Other values follow Claude's defaults.
    explicit: [bool; 3],
    pub(super) carried: Settings,
    /// Claude has reported its own settings, so restoring can be planned.
    started: bool,
    /// A carried model, effort or mode Claude would not take back. No prompt
    /// is sent until that setting is chosen again.
    lost: [Option<String>; 3],
    refused: Vec<(String, String)>,
    pub(super) startup: Duration,
}

#[expect(
    clippy::disallowed_types,
    reason = "one active permission, its run, three bounded IDs and one request fitting the display"
)]
struct Permission {
    /// The run that asked. Only it can be answered or told of a withdrawal.
    run: String,
    token: String,
    id: String,
    tool: String,
    body: String,
    expires: Instant,
}

/// A prompt Claude has not been given yet.
#[expect(
    clippy::disallowed_types,
    reason = "one withheld prompt, command name and requested settings"
)]
pub(super) struct Held {
    pub(super) text: String,
    pub(super) command: String,
    pub(super) want: Option<Settings>,
}

pub(super) fn error(run: &str, message: &str) {
    println!(
        r#"{{"event":"control","run":{run},"error":{}}}"#,
        quote(&message[..message.floor_char_boundary(message.len().min(4096))])
    );
}

impl Controls {
    pub(super) fn state(&self) -> &Settings {
        &self.state
    }
    #[expect(clippy::disallowed_types, reason = "modes this session refused")]
    pub(super) fn refused(&self) -> &[(String, String)] {
        &self.refused
    }
    /// Nothing here is owed to the host.
    pub(super) fn quiet(&self) -> bool {
        self.calls.is_empty()
            && self.waiting.is_empty()
            && self.permission.is_none()
            && !self
                .steps
                .iter()
                .any(|s| matches!(s.purpose, Purpose::Host(_)))
    }
    /// What a replacement process must restore for this conversation.
    pub(super) fn chosen(&self) -> Settings {
        let pick = |n: usize, now: &str, before: &str| -> _ {
            if self.explicit[n] { now } else { before }.into()
        };
        Settings {
            model: pick(0, &self.state.model, &self.carried.model),
            effort: pick(1, &self.state.effort, &self.carried.effort),
            permission: pick(2, &self.state.permission, &self.carried.permission),
            resolved: Default::default(),
        }
    }
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "bounded Claude request or reply and short control correlation IDs"
)]
impl Worker {
    fn write_control(&self, line: String) -> Result<(), &'static str> {
        self.input
            .as_ref()
            .ok_or("Claude session is closing")?
            .try_send(line)
            .map_err(|_| "Claude control channel unavailable")
    }

    fn push(&mut self, change: Change, value: &str, purpose: Purpose) -> Result<(), &'static str> {
        if self.controls.steps.len() >= STEP_LIMIT {
            return Err("Too many pending Claude settings changes");
        }
        self.controls.steps.push_back(Step {
            change,
            value: value.into(),
            purpose,
            applied: false,
        });
        Ok(())
    }

    /// Every process is initialised before it is given anything else. The
    /// reply lists what it offers. Its settings are read before any prompt.
    pub(super) fn launch(
        &mut self,
        forward: bool,
        catalog: &mut Catalog,
    ) -> Result<(), &'static str> {
        self.push(
            Change::Start,
            if forward { "forward" } else { "" },
            Purpose::Quiet,
        )?;
        self.push(Change::Read, "", Purpose::Quiet)?;
        self.advance(catalog)
    }

    pub(super) fn control(
        &mut self,
        run: &str,
        frame: Value<'_>,
        catalog: &mut Catalog,
    ) -> Result<(), &'static str> {
        if self.session != frame.text("thread") {
            return Err("Claude session mismatch");
        }
        let method = frame.text("method");
        let params = frame.get("params").map_or("{}", token);
        let seen = match method.as_str() {
            names::INITIALIZE => return Err("Claude initialization belongs to the adapter"),
            names::INTERRUPT => return Err("Use interrupt to cancel the current turn"),
            names::SET_MODEL | names::SET_PERMISSION_MODE | names::APPLY_FLAG_SETTINGS
                if self.gated() =>
            {
                return Err("Settings change already pending");
            }
            names::SET_MODEL => Seen::Model(string(object(params)?.get("model"))),
            names::SET_PERMISSION_MODE => Seen::Mode(string(object(params)?.get("mode"))),
            names::APPLY_FLAG_SETTINGS => Seen::Flags(
                object(params)?
                    .get("settings")
                    .and_then(|s| s.get("effortLevel"))
                    .map(|level| level.raw() == b"null"),
            ),
            _ => Seen::Other,
        };
        self.query(run, &method, params, seen)?;
        self.advance(catalog)
    }

    fn gated(&self) -> bool {
        self.controls
            .steps
            .iter()
            .any(|s| matches!(s.purpose, Purpose::Gate | Purpose::Restore))
    }

    fn query(
        &mut self,
        run: &str,
        method: &str,
        params: &str,
        seen: Seen,
    ) -> Result<(), &'static str> {
        if params.len() > 128 << 10 || run.len() > 256 {
            return Err("Oversized Claude control");
        }
        self.controls.serial += 1;
        let id = format!("q{}-{}", self.generation, self.controls.serial);
        let input = self.input.as_ref().ok_or("Claude session is closing")?;
        self.controls.calls.dispatch(
            id,
            (run.into(), seen),
            Some(Instant::now() + QUERY_TIMEOUT),
            |key| {
                input
                    .try_send(request(key, method, params)?)
                    .map_err(|_| "Claude control channel unavailable")
            },
        )
    }

    /// Change one setting of a running conversation. The reply carries the
    /// value Claude confirms. A pending tool request is left for its answer.
    pub(super) fn configure(
        &mut self,
        run: &str,
        setting: &str,
        value: &str,
        catalog: &mut Catalog,
    ) -> Result<(), &'static str> {
        let change = match setting {
            "model" => Change::Model,
            "effort" => Change::Effort,
            "permission" => Change::Mode,
            _ => return Err("Unknown Claude setting"),
        };
        if !valid(value) || run.len() > 256 {
            return Err("Invalid Claude setting value");
        }
        if change == Change::Mode && !catalog.offers(value) {
            return Err("Permission mode unavailable in this Claude session");
        }
        self.push(change, value, Purpose::Host(run.into()))?;
        self.advance(catalog)
    }

    /// Answer a listing once this process has reported what it offers.
    pub(super) fn wait(&mut self, run: &str, catalog: &Catalog) {
        if self.controls.ready {
            catalog.reply(run, Some(&self.listing), Some(&self.controls));
        } else if self.controls.waiting.len() == WAIT_LIMIT || run.len() > 256 {
            error(run, "Claude is starting. Try again.");
        } else {
            self.controls.waiting.push(run.into());
        }
    }

    pub(super) fn begin(
        &mut self,
        run: &str,
        held: Held,
        catalog: &mut Catalog,
    ) -> Result<(), &'static str> {
        self.turn = Some(super::Turn {
            run: run.into(),
            key: super::message_id(),
            held: Some(held),
            ..Default::default()
        });
        self.controls.told = Settings::default();
        self.advance(catalog)
    }

    fn request_for(step: &Step, startup: Duration) -> (&'static str, String, Duration) {
        let value = || format!("{{\"{}\":{}}}", "value", quote(&step.value));
        match step.change {
            Change::Start => {
                let params = if step.value.is_empty() {
                    "{}"
                } else {
                    r#"{"forwardSubagentText":true}"#
                };
                (names::INITIALIZE, params.into(), startup)
            }
            Change::Read => (names::GET_SETTINGS, "{}".into(), QUERY_TIMEOUT),
            Change::Effort if step.applied => (names::GET_SETTINGS, "{}".into(), QUERY_TIMEOUT),
            Change::Model => (
                names::SET_MODEL,
                value().replacen("value", "model", 1),
                QUERY_TIMEOUT,
            ),
            Change::Mode => (
                names::SET_PERMISSION_MODE,
                value().replacen("value", "mode", 1),
                QUERY_TIMEOUT,
            ),
            Change::Effort => {
                let level = if step.value == "default" {
                    "null".into()
                } else {
                    quote(&step.value)
                };
                (
                    names::APPLY_FLAG_SETTINGS,
                    format!(r#"{{"settings":{{"effortLevel":{level}}}}}"#),
                    QUERY_TIMEOUT,
                )
            }
        }
    }

    /// Send the next step, or the withheld prompt once nothing precedes it.
    pub(super) fn advance(&mut self, catalog: &mut Catalog) -> Result<(), &'static str> {
        loop {
            if self.controls.active.is_some() || self.input.is_none() {
                return Ok(());
            }
            if let Some(step) = self.controls.steps.front() {
                let (method, params, limit) = Self::request_for(step, self.controls.startup);
                if step.change == Change::Mode {
                    self.controls.mode_report = None;
                }
                self.controls.serial += 1;
                let id = format!("s{}-{}", self.generation, self.controls.serial);
                match request(&id, method, &params).and_then(|line| self.write_control(line)) {
                    Ok(()) => {
                        self.controls.active = Some((id, Instant::now() + limit));
                        return Ok(());
                    }
                    Err(reason) => {
                        self.settle(catalog, Err(reason.into()))?;
                        continue;
                    }
                }
            }
            // Startup heads the queue, so nothing precedes this prompt now.
            let Some(mut held) = self.turn.as_mut().and_then(|t| t.held.take()) else {
                return Ok(());
            };
            if let Some(want) = held.want.take() {
                match self.plan(want, &mut held, catalog) {
                    Ok(()) => self.turn.as_mut().unwrap().held = Some(held),
                    Err(why) => self.refuse(&format!("{why} · message not sent")),
                }
                continue;
            }
            if let Some(lost) = self.controls.lost.iter().flatten().next() {
                let message = format!("{lost} · message not sent");
                self.refuse(&message);
                return Ok(());
            }
            let key = self.turn.as_ref().unwrap().key.clone();
            let sent = harness_claude::user_message(&held.text, &key)
                .and_then(|line| self.write_control(line));
            match sent {
                Ok(()) => {
                    self.fresh = false;
                    self.announce();
                }
                Err(reason) => self.refuse(&format!("{reason} · message not sent")),
            }
            return Ok(());
        }
    }

    /// A replacement process starts from Claude's defaults. Bring back what
    /// was chosen for its conversation before anything else is asked of it,
    /// so a later choice is made against the conversation's own settings.
    fn restore(&mut self, catalog: &Catalog) {
        let (kept, state) = (self.controls.carried.clone(), &self.controls.state);
        let model = !kept.model.is_empty() && kept.model != state.model;
        let effort = !kept.effort.is_empty() && (model || kept.effort != state.effort);
        let mut mode = !kept.permission.is_empty() && kept.permission != state.permission;
        if mode && !catalog.offers(&kept.permission) {
            self.controls.lost[2] = Some(format!(
                "Permission mode {} is unavailable in this Claude session",
                kept.permission
            ));
            mode = false;
        }
        // Ahead of anything the host has already queued, in applying order.
        for (wanted, change, value) in [
            (mode, Change::Mode, kept.permission),
            (effort, Change::Effort, kept.effort),
            (model, Change::Model, kept.model),
        ] {
            if wanted {
                self.controls.steps.push_front(Step {
                    change,
                    value,
                    purpose: Purpose::Restore,
                    applied: false,
                });
            }
        }
    }

    /// Decide what must change before this prompt, now that Claude has
    /// reported its settings and commands.
    fn plan(&mut self, want: Settings, held: &mut Held, catalog: &Catalog) -> Result<(), String> {
        if !held.command.is_empty() {
            let name = &held.command;
            match self
                .listing
                .command(name)
                .filter(|_| super::catalog::label(name))
            {
                Some(true) => {}
                Some(false) => {
                    return Err(format!("/{name} runs only in the Claude Code terminal"));
                }
                None => return Err(format!("Claude has no command named /{name} here")),
            }
            held.text = if held.text.is_empty() {
                format!("/{name}")
            } else {
                format!("/{name} {}", held.text)
            };
            held.command.clear();
        }
        let state = &self.controls.state;
        let model = !want.model.is_empty() && want.model != state.model;
        let effort = match want.effort.as_str() {
            "" => false,
            "default" => self.controls.effort_set,
            level => model || level != state.effort,
        };
        let mode = !want.permission.is_empty() && want.permission != state.permission;
        if mode && !catalog.offers(&want.permission) {
            return Err(format!(
                "Permission mode {} is unavailable in this Claude session",
                want.permission
            ));
        }
        for (wanted, change, value) in [
            (model, Change::Model, &want.model),
            (effort, Change::Effort, &want.effort),
            (mode, Change::Mode, &want.permission),
        ] {
            if wanted {
                self.push(change, value, Purpose::Gate)?;
            }
        }
        Ok(())
    }

    fn refuse(&mut self, message: &str) {
        self.controls
            .steps
            .retain(|s| !matches!(s.purpose, Purpose::Gate));
        if let Some(turn) = self.turn.take() {
            super::failure(&turn.run, message);
        }
        self.idle_since = Instant::now();
    }

    fn read(&mut self, body: Value<'_>) {
        let Some(applied) = body.get("applied").filter(|a| a.raw().starts_with(b"{")) else {
            return;
        };
        self.seen_model(&string(applied.get("model")));
        self.controls.state.effort = string(applied.get("effort"));
    }

    pub(super) fn seen_model(&mut self, resolved: &str) {
        if !valid(resolved) {
            return;
        }
        let c = &mut self.controls;
        if !c.requested.is_empty() && c.accepted.is_empty() {
            c.accepted = resolved.into();
        }
        c.state.model = if !c.requested.is_empty() && c.accepted == resolved {
            c.requested.clone()
        } else {
            self.listing.alias(resolved)
        };
        c.state.resolved = resolved.into();
    }

    /// Claude's own statement of the mode in force. It settles a change
    /// whose acknowledgement named no mode.
    pub(super) fn seen_mode(
        &mut self,
        mode: &str,
        catalog: &mut Catalog,
    ) -> Result<(), &'static str> {
        if !valid(mode) {
            return Ok(());
        }
        self.controls.state.permission = mode.into();
        match self.controls.steps.front() {
            Some(step) if step.change == Change::Mode && step.applied => {
                let step = self.controls.steps.pop_front().unwrap();
                self.controls.active = None;
                let result = self.effective_mode(&step, mode);
                self.finish(step, result, catalog)
            }
            Some(step) if step.change == Change::Mode => {
                self.controls.mode_report = Some(mode.into());
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Claude can acknowledge a request and still be in another mode.
    fn effective_mode(&mut self, step: &Step, mode: &str) -> Result<String, String> {
        self.controls.state.permission = mode.into();
        match &step.purpose {
            Purpose::Gate if mode != step.value => Err(format!("Claude is in {mode} mode")),
            _ => {
                self.controls.explicit[2] = true;
                self.controls.lost[2] = None;
                Ok(format!(r#"{{"permission":{}}}"#, quote(mode)))
            }
        }
    }

    fn accepted_model(&mut self, value: &str, body: Value<'_>) {
        let c = &mut self.controls;
        c.requested = value.into();
        c.accepted = string(body.get("model"));
        c.state.model = value.into();
        c.state.resolved = c.accepted.clone();
        c.explicit[0] = true;
        // An effort level belongs to the model it was chosen for.
        c.lost[0] = None;
        c.lost[1] = None;
        // Whether a mode is available can depend on the model.
        c.refused.clear();
    }

    fn remember_refusal(&mut self, mode: &str, why: &str) {
        let refused = &mut self.controls.refused;
        if valid(mode) && refused.len() < REFUSALS && !refused.iter().any(|(m, _)| m == mode) {
            let reason = &why[..why.floor_char_boundary(why.len().min(512))];
            refused.push((mode.into(), reason.into()));
        }
    }

    /// The step in flight has an outcome. Only a failed start is fatal.
    fn settle(
        &mut self,
        catalog: &mut Catalog,
        outcome: Result<Value<'_>, String>,
    ) -> Result<(), &'static str> {
        self.controls.active = None;
        let Some(mut step) = self.controls.steps.pop_front() else {
            return Ok(());
        };
        let result = match outcome {
            Err(why) => Err(why),
            Ok(body) => match step.change {
                Change::Start => {
                    self.listing.handshake(body, catalog);
                    let mode = string(body.get("current_permission_mode"));
                    if !mode.is_empty() {
                        self.controls.state.permission = mode;
                    }
                    Ok(String::new())
                }
                Change::Read => {
                    self.read(body);
                    Ok(String::new())
                }
                Change::Model => {
                    self.accepted_model(&step.value, body);
                    // A model can replace an effort it does not offer.
                    if !matches!(self.controls.steps.front(), Some(s) if s.change == Change::Effort)
                    {
                        let purpose = match step.purpose {
                            Purpose::Restore => Purpose::Restore,
                            _ => Purpose::Quiet,
                        };
                        self.controls.steps.push_front(Step {
                            change: Change::Read,
                            value: String::new(),
                            purpose,
                            applied: false,
                        });
                    }
                    Ok(format!(r#"{{"model":{}}}"#, quote(&step.value)))
                }
                Change::Effort if !step.applied => {
                    step.applied = true;
                    self.controls.steps.push_front(step);
                    return self.advance(catalog);
                }
                Change::Effort => {
                    self.read(body);
                    let now = &self.controls.state.effort;
                    let kept = step.value != "default" && *now == step.value;
                    self.controls.effort_set = kept;
                    if step.value != "default" && !kept {
                        Err(if now.is_empty() {
                            format!("Claude did not apply effort {}", step.value)
                        } else {
                            format!("Claude kept effort {now}")
                        })
                    } else {
                        // A reset follows the model again. Nothing is carried for it.
                        self.controls.lost[1] = None;
                        self.controls.explicit[1] = step.value != "default";
                        if step.value == "default" {
                            self.controls.carried.effort.clear();
                        }
                        let level = if now.is_empty() { "default" } else { now };
                        Ok(format!(r#"{{"effort":{}}}"#, quote(level)))
                    }
                }
                Change::Mode => {
                    let mut mode = string(body.get("mode"));
                    if mode.is_empty() {
                        mode = self.controls.mode_report.take().unwrap_or_default();
                    }
                    if mode.is_empty() {
                        // An empty acknowledgement confirms nothing.
                        step.applied = true;
                        self.controls.steps.push_front(step);
                        self.controls.active =
                            Some((String::new(), Instant::now() + QUERY_TIMEOUT));
                        return Ok(());
                    }
                    self.effective_mode(&step, &mode)
                }
            },
        };
        self.finish(step, result, catalog)
    }

    fn finish(
        &mut self,
        step: Step,
        result: Result<String, String>,
        catalog: &mut Catalog,
    ) -> Result<(), &'static str> {
        if step.change == Change::Read && !self.controls.started {
            self.controls.started = true;
            if self.session.is_empty() {
                catalog.began(&self.controls.state);
            }
            self.restore(catalog);
        }
        let restoring = |s: &Step| matches!(s.purpose, Purpose::Restore);
        if self.controls.started
            && !self.controls.ready
            && !self.controls.steps.iter().any(restoring)
        {
            self.controls.ready = true;
            for run in std::mem::take(&mut self.controls.waiting) {
                catalog.reply(&run, Some(&self.listing), Some(&self.controls));
            }
        }
        if let (Change::Start, Err(why)) = (step.change, &result) {
            let message = format!("Claude startup failed · {why}");
            for run in std::mem::take(&mut self.controls.waiting) {
                error(&run, &message);
            }
            if let Some(turn) = self.turn.take() {
                super::failure(
                    &turn.run,
                    &format!("Claude startup failed · message not sent · {why}"),
                );
            }
            return Err("Claude startup failed");
        }
        match (step.purpose, result) {
            (Purpose::Host(run), Ok(json)) => {
                println!(r#"{{"event":"control","run":{run},"result":{json}}}"#)
            }
            (Purpose::Host(run), Err(why)) => error(&run, &why),
            (Purpose::Restore, Err(why)) => {
                let lost = match step.change {
                    Change::Model => Some((0, "model")),
                    Change::Effort => Some((1, "effort")),
                    Change::Mode => Some((2, "permission mode")),
                    _ => None,
                };
                if let Some((n, label)) = lost {
                    self.controls.lost[n] = Some(format!(
                        "Claude {label} {} was not restored · {why}",
                        step.value
                    ));
                }
            }
            (Purpose::Gate, Err(why)) => {
                let label = match step.change {
                    Change::Model => "model",
                    Change::Effort => "effort",
                    _ => "permission",
                };
                self.refuse(&format!(
                    "Claude {label} change failed · message not sent · {why}"
                ));
            }
            _ => {}
        }
        self.announce();
        self.advance(catalog)
    }

    /// Tell the host what Claude confirmed, once per change within a turn.
    pub(super) fn announce(&mut self) {
        let Some(turn) = self.turn.as_ref().filter(|t| t.held.is_none()) else {
            return;
        };
        if self.controls.told != self.controls.state {
            let mut members = String::new();
            self.controls.state.fields(&mut members);
            // Stated, so a host can clear a level the model no longer has.
            if self.controls.state.effort.is_empty() {
                let comma = if members.is_empty() { "" } else { "," };
                let _ = write!(members, r#"{comma}"effort":null"#);
            }
            println!(r#"{{"run":{},"event":"settings",{members}}}"#, turn.run);
            self.controls.told = self.controls.state.clone();
        }
        if self.controls.told_revision != self.listing.revision() {
            println!(r#"{{"run":{},"event":"skills_changed"}}"#, turn.run);
            self.controls.told_revision = self.listing.revision();
        }
    }

    pub(super) fn control_frame(
        &mut self,
        line: &str,
        catalog: &mut Catalog,
    ) -> Result<(), &'static str> {
        let frame = parse(line).map_err(|_| "Invalid or unsupported interactive Claude control")?;
        match frame.kind {
            Kind::Reply | Kind::Error => {
                if self
                    .controls
                    .active
                    .as_ref()
                    .is_some_and(|(id, _)| *id == frame.id)
                {
                    if frame.kind == Kind::Reply {
                        return self.settle(catalog, Ok(frame.body));
                    }
                    let why = decode(frame.body);
                    if let Some(step) = self.controls.steps.front()
                        && step.change == Change::Mode
                    {
                        let mode = step.value.clone();
                        self.remember_refusal(&mode, &why);
                    }
                    return self.settle(catalog, Err(why));
                }
                let Some((run, seen)) =
                    self.controls
                        .calls
                        .resolve(&frame.id, Instant::now(), |(run, _)| {
                            error(&run, "Claude control timed out")
                        })
                else {
                    return Ok(()); // timed out or unsolicited
                };
                if frame.body.raw().len() > 1 << 20 {
                    error(&run, "Claude control response exceeds 1 MiB");
                } else if frame.kind == Kind::Error {
                    let why = decode(frame.body);
                    if let Seen::Mode(mode) = &seen {
                        self.remember_refusal(mode, &why);
                    }
                    error(&run, &why);
                } else {
                    println!(
                        r#"{{"event":"control","run":{run},"result":{}}}"#,
                        token(frame.body)
                    );
                    match seen {
                        Seen::Other => return Ok(()),
                        Seen::Model(value) if valid(&value) => {
                            self.accepted_model(&value, frame.body)
                        }
                        // Claude reports the mode in force by itself.
                        Seen::Mode(_) => {
                            let mode = string(frame.body.get("mode"));
                            if !mode.is_empty() {
                                self.controls.state.permission = mode;
                            }
                            self.controls.explicit[2] = true;
                            self.controls.lost[2] = None;
                        }
                        Seen::Flags(Some(reset)) => {
                            self.controls.lost[1] = None;
                            self.controls.explicit[1] = !reset;
                            self.controls.effort_set = !reset;
                            if reset {
                                self.controls.carried.effort.clear();
                            }
                        }
                        _ => {}
                    }
                    // Read back what the change left in force.
                    if !self.controls.steps.iter().any(|s| s.change == Change::Read) {
                        let _ = self.push(Change::Read, "", Purpose::Quiet);
                    }
                    self.announce();
                    return self.advance(catalog);
                }
            }
            Kind::Callback => self.permission(frame.id, frame.body)?,
            Kind::Cancel => {
                if self
                    .controls
                    .permission
                    .as_ref()
                    .is_some_and(|p| p.id == frame.id)
                {
                    self.withdraw(None);
                }
            }
            Kind::Event => {}
        }
        Ok(())
    }

    fn permission(&mut self, id: String, body: Value<'_>) -> Result<(), &'static str> {
        check_id(&id)?;
        let reject = |reason| self.write_control(reply(&id, Err(reason))?);
        if let Some(pending) = &self.controls.permission {
            if pending.id != id {
                return reject("A permission is already pending");
            }
            if pending.body == token(body) {
                return Ok(()); // redelivery
            }
            return Err("Conflicting Claude permission IDs");
        }
        if !body
            .get("subtype")
            .is_some_and(|s| s.equals_str(names::CAN_USE_TOOL))
        {
            return reject("Unsupported Claude callback");
        }
        // Never solicit an approval for an incomplete or clipped disclosure.
        if body.raw().len() > 20 << 10 {
            return reject("Permission request too large to display in full");
        }
        let name = body.text("tool_name");
        let tool = body.text("tool_use_id");
        if check_id(&tool).is_err()
            || check_id(&name).is_err()
            || !body.get("input").is_some_and(|v| object(token(v)).is_ok())
        {
            return reject("Invalid permission request");
        }
        if body
            .get("requires_user_interaction")
            .is_some_and(|v| v.raw() != b"false")
            || name == "AskUserQuestion"
        {
            return reject("This tool needs a dedicated interaction");
        }
        // Shown only under the run that asked. A prompt Claude has not taken
        // up yet never answers for work Claude began by itself.
        let Some(run) = self.asker(&tool).map(|turn| turn.run.clone()) else {
            return reject("No open run owns this permission request");
        };
        self.controls.serial += 1;
        let key = format!("p{}-{}", self.generation, self.controls.serial);
        let text = format!("Allow Claude to use this tool once?\n{}", token(body));
        println!(
            r#"{{"event":"approval","run":{run},"id":"{key}","text":{}}}"#,
            quote(&text)
        );
        self.controls.permission = Some(Permission {
            run,
            token: key,
            id,
            tool,
            body: token(body).into(),
            expires: Instant::now() + PERMISSION_TIMEOUT,
        });
        Ok(())
    }

    pub(super) fn answer(&mut self, run: &str, frame: Value<'_>) -> Result<(), &'static str> {
        if self.input.is_none()
            || self
                .controls
                .permission
                .as_ref()
                .is_none_or(|p| p.run != run || p.token != frame.text("id"))
        {
            return Ok(());
        }
        let allow = match frame.get("allow").map(token) {
            Some("true") => true,
            Some("false") => false,
            _ => return Ok(()),
        };
        let p = self.controls.permission.take().unwrap();
        if Instant::now() >= p.expires {
            self.cancelled(&p);
            return self.deny(&p, "Approval timed out");
        }
        if !allow {
            return self.deny(&p, "Permission denied by the user");
        }
        // Omit updatedInput and updatedPermissions. This grants the exact
        // original invocation once, without adding any permission rules.
        let result = format!(r#"{{"behavior":"allow","toolUseID":{}}}"#, quote(&p.tool));
        self.write_control(reply(&p.id, Ok(&result))?)
    }

    fn deny(&self, p: &Permission, reason: &str) -> Result<(), &'static str> {
        let result = format!(
            r#"{{"behavior":"deny","toolUseID":{},"message":{}}}"#,
            quote(&p.tool),
            quote(reason)
        );
        self.write_control(reply(&p.id, Ok(&result))?)
    }

    fn cancelled(&self, p: &Permission) {
        println!(
            r#"{{"event":"cancelled","run":{},"id":"{}"}}"#,
            p.run, p.token
        );
    }

    /// Withdraw the pending request, or only the one a given run asked for.
    pub(super) fn withdraw(&mut self, run: Option<&str>) {
        if let Some(p) = self
            .controls
            .permission
            .take_if(|p| run.is_none_or(|run| p.run == run))
        {
            self.cancelled(&p);
        }
    }

    pub(super) fn disconnected(&mut self) {
        const CLOSED: &str = "Claude worker closed before answering";
        self.withdraw(None);
        self.controls.active = None;
        self.controls
            .calls
            .disconnect(|(run, _)| error(&run, CLOSED));
        for run in std::mem::take(&mut self.controls.waiting) {
            error(&run, CLOSED);
        }
        for step in std::mem::take(&mut self.controls.steps) {
            if let Purpose::Host(run) = step.purpose {
                error(&run, CLOSED);
            }
        }
    }

    /// Arm the ordinary recv deadline only while a control is pending.
    pub(super) fn service(
        &mut self,
        now: Instant,
        wait: &mut Duration,
        catalog: &mut Catalog,
    ) -> Result<bool, &'static str> {
        if self
            .controls
            .active
            .as_ref()
            .is_some_and(|(_, end)| *end <= now)
        {
            self.settle(catalog, Err("timed out".into()))?;
        }
        if let Some((_, end)) = &self.controls.active {
            *wait = (*wait).min(end.saturating_duration_since(now));
        }
        if let Some(end) = self
            .controls
            .calls
            .poll(now, |(run, _)| error(run, "Claude control timed out"))
        {
            *wait = (*wait).min(end - now);
        }
        if let Some(p) = &self.controls.permission {
            if p.expires <= now {
                let p = self.controls.permission.take().unwrap();
                self.cancelled(&p);
                self.deny(&p, "Approval timed out")?;
            } else {
                *wait = (*wait).min(p.expires - now);
            }
        }
        Ok(!self.controls.calls.is_empty()
            || !self.controls.steps.is_empty()
            || !self.controls.waiting.is_empty())
    }
}
