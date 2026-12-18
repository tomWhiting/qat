//! Controls share Claude's stdin/stdout with turns. Their lifetimes differ:
//! queries belong to this process, permissions to one turn within it.
use super::{Json, Value, Worker, check_id, quote};
use harness_claude::{Kind, names, parse, reply, request};
use harness_wire::{object, token};
use std::time::{Duration, Instant};

const QUERY_LIMIT: usize = 4;
const QUERY_TIMEOUT: Duration = Duration::from_secs(10);
const PERMISSION_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "at most four short request and host IDs and one approval per worker"
)]
pub(super) struct Controls {
    serial: u64,
    calls: harness_wire::Calls<String, String, QUERY_LIMIT>,
    permission: Option<Permission>,
    model: String,
}

#[expect(
    clippy::disallowed_types,
    reason = "one active permission, three bounded IDs and one request fitting the display"
)]
struct Permission {
    token: String,
    id: String,
    tool: String,
    body: String,
    expires: Instant,
}

#[expect(
    clippy::disallowed_types,
    reason = "one withheld prompt and model ID until Claude confirms selection"
)]
pub(super) struct Selection {
    id: String,
    model: String,
    prompt: String,
    deadline: Instant,
}

pub(super) fn error(run: &str, message: &str) {
    println!(
        r#"{{"event":"control","run":{run},"error":{}}}"#,
        quote(&message[..message.floor_char_boundary(message.len().min(4096))])
    );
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

    pub(super) fn control(&mut self, run: &str, frame: Value<'_>) -> Result<(), &'static str> {
        if self.session != frame.text("thread") {
            return Err("Claude session mismatch");
        }
        let method = frame.text("method");
        match method.as_str() {
            names::INITIALIZE => return Err("Claude initialization belongs to the adapter"),
            names::INTERRUPT => return Err("Use interrupt to cancel the current turn"),
            _ => {}
        }
        let params = frame.get("params").map_or("{}", token);
        if method == names::SET_MODEL {
            if self.turn.as_ref().is_some_and(|t| t.selection.is_some()) {
                return Err("Model change already pending");
            }
            self.controls.model.clear();
        }
        self.query(run, &method, params)
    }

    pub(super) fn query(
        &mut self,
        run: &str,
        method: &str,
        params: &str,
    ) -> Result<(), &'static str> {
        if params.len() > 128 << 10 || run.len() > 256 {
            return Err("Oversized Claude control");
        }
        self.controls.serial += 1;
        let id = format!("q{}-{}", self.generation, self.controls.serial);
        let input = self.input.as_ref().ok_or("Claude session is closing")?;
        self.controls.calls.dispatch(
            id,
            run.into(),
            Some(Instant::now() + QUERY_TIMEOUT),
            |key| {
                input
                    .try_send(request(key, method, params)?)
                    .map_err(|_| "Claude control channel unavailable")
            },
        )
    }

    // Keep a model change and its prompt together, even when multiple
    // slots have simultaneous controls. Never send on a rejected change.
    pub(super) fn begin(
        &mut self,
        run: &str,
        prompt: String,
        model: &str,
    ) -> Result<(), &'static str> {
        let selection = if model.is_empty() || self.controls.model == model {
            self.write_control(prompt)?;
            None
        } else {
            self.controls.serial += 1;
            let id = format!("m{}-{}", self.generation, self.controls.serial);
            let params = format!(r#"{{"model":{}}}"#, quote(model));
            self.write_control(request(&id, names::SET_MODEL, &params)?)?;
            self.controls.model.clear();
            Some(Selection {
                id,
                model: model.into(),
                prompt,
                deadline: Instant::now() + QUERY_TIMEOUT,
            })
        };
        self.turn = Some(super::Turn {
            run: run.into(),
            selection,
            ..Default::default()
        });
        Ok(())
    }

    fn refuse_selection(&mut self, why: &str) {
        if let Some(turn) = self.turn.take() {
            super::failure(
                &turn.run,
                &format!("Claude model change failed · message not sent · {why}"),
            );
        }
        self.idle_since = Instant::now();
    }

    pub(super) fn control_frame(&mut self, line: &str) -> Result<(), &'static str> {
        let frame = parse(line).map_err(|_| "Invalid or unsupported interactive Claude control")?;
        match frame.kind {
            Kind::Reply | Kind::Error => {
                if let Some(t) = self.turn.as_mut()
                    && t.selection.as_ref().is_some_and(|s| s.id == frame.id)
                {
                    let selection = t.selection.take().unwrap();
                    if frame.kind == Kind::Error {
                        self.refuse_selection(&super::decode(frame.body));
                    } else if Instant::now() >= selection.deadline {
                        self.refuse_selection("timed out");
                    } else if let Err(reason) = self.write_control(selection.prompt) {
                        self.refuse_selection(reason);
                    } else {
                        self.controls.model = selection.model;
                    }
                    return Ok(());
                }
                let Some(run) = self
                    .controls
                    .calls
                    .resolve(&frame.id, Instant::now(), |run| {
                        error(&run, "Claude control timed out")
                    })
                else {
                    return Ok(()); // timed out or unsolicited
                };
                if frame.body.raw().len() > 1 << 20 {
                    error(&run, "Claude control response exceeds 1 MiB");
                } else if frame.kind == Kind::Error {
                    error(&run, &super::decode(frame.body));
                } else {
                    println!(
                        r#"{{"event":"control","run":{run},"result":{}}}"#,
                        token(frame.body)
                    );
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
                    self.withdraw();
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
        let Some(turn) = &self.turn else {
            return reject("No active turn to ask for permission");
        };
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
        self.controls.serial += 1;
        let key = format!("p{}-{}", self.generation, self.controls.serial);
        let text = format!("Allow Claude to use this tool once?\n{}", token(body));
        println!(
            r#"{{"event":"approval","run":{},"id":"{key}","text":{}}}"#,
            turn.run,
            quote(&text)
        );
        self.controls.permission = Some(Permission {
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
            || self.turn.as_ref().is_none_or(|turn| turn.run != run)
            || self
                .controls
                .permission
                .as_ref()
                .is_none_or(|p| p.token != frame.text("id"))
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
        if let Some(turn) = &self.turn {
            println!(
                r#"{{"event":"cancelled","run":{},"id":"{}"}}"#,
                turn.run, p.token
            );
        }
    }

    pub(super) fn withdraw(&mut self) {
        if let Some(p) = self.controls.permission.take() {
            self.cancelled(&p);
        }
    }

    pub(super) fn disconnected(&mut self) {
        self.withdraw();
        self.controls
            .calls
            .disconnect(|run| error(&run, "Claude worker closed before answering"));
    }

    /// Arm the ordinary recv deadline only while a control is pending.
    pub(super) fn service(
        &mut self,
        now: Instant,
        wait: &mut Duration,
    ) -> Result<bool, &'static str> {
        if let Some(sel) = self.turn.as_ref().and_then(|t| t.selection.as_ref()) {
            if sel.deadline <= now {
                self.refuse_selection("timed out");
            } else {
                *wait = (*wait).min(sel.deadline - now);
            }
        }
        if let Some(end) = self
            .controls
            .calls
            .poll(now, |run| error(run, "Claude control timed out"))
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
        Ok(!self.controls.calls.is_empty())
    }
}
