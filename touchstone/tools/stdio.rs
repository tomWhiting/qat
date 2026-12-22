//! Clients submit a turn or resume by ID. Touchstone owns the session,
//! prepares the provider input and records the evidence.
use super::{Fields, History, Result, agent, bad, object, profile, quote, records, run};
use std::{
    collections::HashMap,
    env,
    fmt::Write as _,
    fs::File,
    io::{self, BufRead, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
};

mod saved;

struct Active {
    chat: Live,
    history: Arc<History>,
    system: String,
    identity: touchstone_history::Identity,
}

struct Live {
    requested: String,
    resolved: String,
    provider: String,
    receipts: String,
    child: Child,
    output: Option<io::BufReader<std::process::ChildStdout>>,
}
#[derive(Default)]
struct State {
    sessions: Mutex<HashMap<String, Active>>,
    models: Mutex<super::provider::catalog::Catalog>,
}
type Sessions = Arc<State>;
impl Drop for Live {
    fn drop(&mut self) {
        self.child.stdin.take();
        // After a rejected frame the worker may still be writing. Waiting
        // with the read end open would leave it blocked on a full pipe.
        self.output.take();
        let _ = self.child.wait();
    }
}
impl Live {
    fn start(cmd: &mut Command, requested: String, provider: String, size: usize) -> Result<Self> {
        let mut child = cmd
            .arg(size.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let output = io::BufReader::new(child.stdout.take().expect("piped stdout"));
        Ok(Self {
            requested,
            resolved: String::new(),
            receipts: String::new(),
            provider,
            child,
            output: Some(output),
        })
    }
    fn send(&mut self, run: &str, data: &str, retire: &mut Option<usize>) -> Result<String> {
        self.receipts.clear();
        self.child
            .stdin
            .as_mut()
            .expect("piped stdin")
            .write_all(data.as_bytes())?;
        let mut line = String::new();
        let reply = loop {
            line.clear();
            if self
                .output
                .as_mut()
                .expect("live stdout")
                .read_line(&mut line)?
                == 0
            {
                return Err(bad("provider stopped, inspect history before retrying"));
            }
            let frame = object(line.trim_end())?;
            if let Some(receipt) = frame.get("receipt") {
                let _ = writeln!(self.receipts, "Responses: {}", super::raw(receipt));
                continue;
            }
            if let Some(number) = frame.get("retire") {
                *retire = super::raw(number).parse().ok();
                continue;
            }
            if frame.get("event").is_none() {
                break frame;
            }
            // Only our --infer child builds these objects. Attach the caller's
            // run under one stdout lock. Keep recording if the reader leaves.
            let fields = &super::raw(frame)[1..];
            let _ = writeln!(io::stdout().lock(), r#"{{"run":{run},{fields}"#);
        };
        if let Some(error) = reply.text("error")? {
            if reply.get("rejected").map(super::raw) == Some("true") {
                return Err(io::Error::new(io::ErrorKind::ConnectionRefused, error));
            }
            return Err(io::Error::other(error));
        }
        if let Some(model) = reply.text("model")?.filter(|s| !s.is_empty()) {
            self.resolved = model;
        }
        reply.need("answer")
    }

    fn model(&self) -> &str {
        if self.requested.is_empty() {
            &self.resolved
        } else {
            &self.requested
        }
    }

    fn settings(&self, run: &str) {
        if !self.model().is_empty() {
            let model = quote(self.model());
            let resolved = quote(&self.resolved);
            let _ = writeln!(
                io::stdout().lock(),
                r#"{{"event":"settings","run":{run},"model":{model},"resolved":{resolved}}}"#
            );
        }
    }

    fn record(&self, facts: &mut String) {
        let _ = writeln!(facts, "Provider: {}", quote(&self.provider));
        if !self.requested.is_empty() {
            let _ = writeln!(facts, "Requested-Model: {}", quote(&self.requested));
        }
        if !self.resolved.is_empty() {
            let _ = writeln!(facts, "Resolved-Model: {}", quote(&self.resolved));
        }
    }
}

// Cold turns inherit their own route, even if the default has since changed.
// Earlier releases recorded it only on the user message.
fn saved_route(event: Option<&str>) -> Result<(String, String)> {
    let Some(event) = event else {
        let provider = super::provider::name()?;
        let model = if provider == "responses" {
            super::provider::catalog::configured_model()
                .map(|id| format!("responses/{id}"))
                .ok_or_else(|| bad("Run longhand login and select a Responses model in /model"))?
        } else {
            env::var("TOUCHSTONE_MODEL").unwrap_or_default()
        };
        return Ok((provider, model));
    };
    let get = |key| {
        super::field(event, key)
            .map(|s| super::json::decode(super::json::parse(s)?))
            .transpose()
    };
    let provider = get("Provider: ")?
        .filter(|p| {
            matches!(p.as_str(), "codex" | "claude")
                || (cfg!(target_os = "macos") && p == "responses")
        })
        .ok_or_else(|| bad("Saved provider unavailable. Choose a model with /model."))?;
    let model = get("Requested-Model: ")?
        .or(get("Resolved-Model: ")?)
        .unwrap_or_default();
    Ok((provider, model))
}

struct Prior {
    data: String,
    refs: String,
    route: Option<String>,
}

fn prior(
    h: &History,
    text: &str,
    pins: Vec<touchstone_history::Message>,
    batch: &mut touchstone_history::Batch,
) -> Result<Prior> {
    let mut data = text.to_owned();
    let mut refs = String::new();
    // An edit of the first prompt has no previous messages to recover a
    // route from. Its branch event records the route, never the old prompt.
    let empty = pins.is_empty();
    let mut route = super::provider::previous(h, pins, batch, &mut data, &mut refs)?;
    if empty && route.is_none() {
        let event = h.description(&h.tip(h.branch())?)?;
        if super::field(&event, "Before: ").is_some()
            && super::field(&event, "Provider: ").is_some()
        {
            route = Some(event);
        }
    }
    Ok(Prior { data, refs, route })
}

fn prepare(
    cmd: &mut Command,
    history: &crate::History,
    text: &str,
    facts: &mut String,
    request: crate::Value<'_>,
    (old, prior_turn): (Option<Live>, Option<Prior>),
    sessions: &Sessions,
) -> Result<(Option<Live>, String)> {
    if env::var_os("TOUCHSTONE_AGENT").is_some() {
        let data = super::provider::prepare(cmd, history, text, false, facts)?;
        return Ok((None, data));
    }
    let choice = request.text("model")?;
    let choice = choice.as_deref();
    let fresh = request.text("thread")?.is_none_or(|t| t.is_empty());
    if let Some(chat) = old.filter(|old| choice.is_none_or(|m| m == old.model())) {
        chat.record(facts);
        facts.push_str("Context: continued\n");
        return Ok((Some(chat), format!("{}\n", quote(text))));
    }
    let prior = match prior_turn {
        Some(prior) => prior,
        None if fresh => Prior {
            data: text.to_owned(),
            refs: "Context-Refs:\n".into(),
            route: None,
        },
        None => history.context(|pins, batch| prior(history, text, pins, batch))?,
    };
    facts.push_str(&prior.refs);
    let (provider, model) = if let Some(id) = choice.filter(|id| id.starts_with("responses/")) {
        if !cfg!(target_os = "macos") {
            return Err(bad("Responses requires macOS"));
        }
        ("responses".to_owned(), id.to_owned())
    } else if let Some(id) = choice {
        // The list is a convenience. Look once more for a model it has not
        // seen, then let the conversation's own provider decide.
        let listed = {
            let mut models = sessions.models.lock().expect("model catalog");
            if models.provider(id).is_err() {
                let _ = models.list();
            }
            models.provider(id).ok()
        };
        let provider = match listed {
            Some(provider) => provider.to_owned(),
            None => saved_route(prior.route.as_deref())?.0,
        };
        (provider, id.to_owned())
    } else {
        saved_route(prior.route.as_deref())?
    };
    cmd.env("TOUCHSTONE_PROVIDER", &provider)
        .env_remove("TOUCHSTONE_MODEL");
    if !model.is_empty() {
        cmd.env("TOUCHSTONE_MODEL", &model);
    }
    let data = prior.data;
    cmd.arg("--infer").arg(text.len().to_string());
    let chat = Live::start(cmd, model, provider, data.len() - text.len())?;
    chat.record(facts);
    Ok((Some(chat), data))
}

fn emit_answer(run: &str, reply: &str, retire: Option<usize>, file: Option<&Path>) {
    let content = match file.and_then(Path::to_str) {
        Some(path)
            if reply.len() > 16 * 1024
                && path.len() <= 1024
                && !path.chars().any(char::is_control) =>
        {
            format!(r#""file":{},"start":0,"end":{}"#, quote(path), reply.len())
        }
        _ => format!(r#""text":{}"#, quote(reply)),
    };
    let mut out = io::stdout().lock();
    if let Some(n) = retire {
        let _ = writeln!(
            out,
            r#"{{"event":"item","run":{run},"id":"commentary-{n}","kind":"agent","text":""}}"#
        );
    }
    let _ = writeln!(
        out,
        r#"{{"event":"item","run":{run},"id":"answer","kind":"agent",{content}}}"#
    );
}

// While holding ts-turn, replay only the original committed bytes. A missing
// answer tells us nothing about what an interrupted provider already did.
fn replay(h: &crate::History, run: &str, prompt: &str, answer: &str, text: &str) -> Result<bool> {
    let Some((revision, event)) = h.find_event(prompt)? else {
        return Ok(false);
    };
    let body = |revision: &str, event: &str| {
        h.read(&touchstone::Source {
            revision,
            path: crate::field(event, "Body: ").ok_or_else(|| bad("missing message path"))?,
            bytes: None,
        })
    };
    if body(&revision, &event)? != text {
        return Err(bad("turn ID already used for another message"));
    }
    let (revision, event) = h.find_event(answer)?.ok_or_else(|| bad(UNKNOWN))?;
    let reply = body(&revision, &event)?;
    if crate::field(&event, "Role: ") == Some("failure") {
        return Err(io::Error::other(reply));
    }
    if crate::field(&event, "Exit: ") != Some("exit status: 0") {
        return Err(bad("prior turn failed, inspect history before retrying"));
    }
    let path = crate::field(&event, "Body: ").ok_or_else(|| bad("missing message path"))?;
    let file = (reply.len() > 16 * 1024 && h.unchanged(path, &reply)).then(|| h.root().join(path));
    emit_answer(run, &reply, None, file.as_deref());
    Ok(true)
}

const UNKNOWN: &str = "delivery unknown, inspect history before starting a new turn";

// Keep a second name for the posted Markdown only until Git records its
// observation. Long item keys are ASCII and can exceed a single filename.
fn pending(h: &crate::History, mut key: &str) -> Result<std::path::PathBuf> {
    let mut dir = h.git_dir().join("ts-pending");
    while key.len() > 180 {
        dir.push(&key[..180]);
        key = &key[180..];
    }
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(key);
    if path.try_exists()? {
        return Err(bad(UNKNOWN));
    }
    Ok(path)
}

fn open(
    id: &mut String,
    prompt: &str,
    text: &str,
    context: &mut Option<Prior>,
) -> Result<(History, File, Option<String>)> {
    if id.is_empty() {
        let h = touchstone_history::begin()?;
        *id = h
            .root()
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .ok_or_else(|| bad("missing session ID"))?
            .into();
        let lock = h.turn_lock()?;
        Ok((h, lock, None))
    } else {
        let home = touchstone_history::home(|k| env::var_os(k))?;
        touchstone_history::resume_turn(
            &touchstone_history::sessions(&home)?,
            id,
            &env::current_dir()?,
            prompt,
            |h, pins, batch| {
                if env::var_os("TOUCHSTONE_AGENT").is_none() {
                    *context = Some(prior(h, text, pins, batch)?);
                }
                Ok(())
            },
        )
    }
}

fn instructions(
    history: &History,
    active: Option<Active>,
    fresh: bool,
    pinned: Option<String>,
) -> Result<(String, Option<Live>)> {
    if let Some(old) = active {
        return Ok((old.system, Some(old.chat)));
    }
    let system = match pinned {
        Some(system) => system,
        None if fresh => history.pin_system(&profile::system()?)?,
        None => profile::session(history, true)?,
    };
    Ok((system, None))
}

fn turn(run: &str, packet: &str, sessions: &Sessions) -> Result<()> {
    let request = object(packet)?;
    if request.need("op")? != "send" {
        return Err(bad("expected send"));
    }
    let turn = request.need("run")?;
    let prompt = touchstone_history::item_key(&turn, "prompt-user", "complete")?;
    let answer = touchstone_history::item_key(&turn, "answer", "complete")?;
    let text = request.need("text")?;
    let mut id = request.text("thread")?.unwrap_or_default();
    let fresh = id.is_empty();
    let active = sessions.sessions.lock().expect("session map").remove(&id);
    let active = active.filter(|old| old.history.identity().is_ok_and(|id| id == old.identity));
    let mut context = None;
    let (history, _lock, pinned) = if let Some(old) = &active {
        (Arc::clone(&old.history), old.history.turn_lock()?, None)
    } else {
        let (h, lock, system) = open(&mut id, &prompt, &text, &mut context)?;
        (Arc::new(h), lock, system)
    };
    println!(r#"{{"event":"session","run":{run},"thread":"{id}"}}"#);
    if !fresh && history.may_have(&prompt)? && replay(&history, run, &prompt, &answer, &text)? {
        if let Some(old) = active {
            sessions
                .sessions
                .lock()
                .expect("session map")
                .insert(id, old);
        }
        return Ok(());
    }
    let marker = pending(&history, &prompt)?;
    let (system, old) = instructions(&history, active, fresh, pinned)?;
    // Capture the checked identity before the provider or its tools can
    // change it. Main advances normally and does not identify the owner.
    let identity = history.identity()?;
    let mut cmd = agent::launcher(&history, &system)?;
    let guard = records::lock(&history)?;
    let mut facts = format!(
        "Role: user\nObservation: {prompt}\nSystem: {}\n",
        quote(&system)
    );
    let (mut live, stdin) = prepare(
        &mut cmd,
        &history,
        &text,
        &mut facts,
        request,
        (old, context),
        sessions,
    )?;
    let path = history.post(&touchstone_history::stamp(0)?, &text)?;
    std::fs::hard_link(history.root().join(&path), &marker)?;
    // A custom launcher can immediately call Follow and wait for this
    // prompt. Finish setting up its process and pipes before the writer
    // creates Git pipes. Never wait for the launcher before starting the
    // writer, and still record the attempt if spawn itself failed.
    let launch = live.is_none().then(|| run::start_capture(&mut cmd, &stdin));
    let mut retire = None;
    thread::scope(|scope| {
        let h = &history;
        let publish = scope.spawn(move || {
            let _guard = guard;
            if let Err(error) = h.saves() {
                let _ = writeln!(facts, "Unsaved: {}", quote(&error.to_string()));
            }
            let pin = h.commit_post(&h.tip(h.branch())?, &path, &text, &facts)?;
            let _ = std::fs::remove_file(marker);
            Ok::<_, io::Error>(pin)
        });
        let output = if let Some(chat) = live.as_mut() {
            chat.send(run, &stdin, &mut retire)
                .map(|reply| (true, "exit status: 0".to_owned(), reply, Ok(String::new())))
        } else {
            launch
                .expect("custom launcher")
                .and_then(|child| run::capture(child, stdin))
                .map(|(status, out, err)| (status.success(), status.to_string(), out, err))
        };
        let posted = if let Ok((success, _, reply, errors)) = &output {
            let path = history.post(&touchstone_history::stamp(0)?, reply)?;
            if *success && errors.is_ok() {
                if let Some(chat) = &live {
                    chat.settings(run);
                }
                emit_answer(run, reply, retire, Some(&history.root().join(&path)));
            }
            Some(path)
        } else {
            None
        };
        let committed = publish.join().expect("prompt writer");
        record_response(&history, &answer, committed, output, live.as_ref(), posted)
    })?;
    if let Some(chat) = live {
        sessions.sessions.lock().expect("session map").insert(
            id,
            Active {
                chat,
                history,
                system,
                identity,
            },
        );
    }
    Ok(())
}

// Preserve a failed attempt in the same history, even when the provider
// rejected the request before it could return any answer.
fn record_response(
    history: &crate::History,
    answer: &str,
    committed: Result<touchstone_history::Pin>,
    output: Result<(bool, String, String, Result<String>)>,
    live: Option<&Live>,
    posted: Option<String>,
) -> Result<()> {
    let (success, status, reply, errors) = match output {
        Ok(result) => result,
        Err(error) => {
            let delivery = if error.kind() == io::ErrorKind::ConnectionRefused {
                "rejected"
            } else {
                "unknown"
            };
            let revision = committed?.revision;
            let mut metadata = format!(
                "Observation: {answer}\nFailed-Prompt: {revision}\nDelivery: {delivery}\nExit: failed\n"
            );
            if let Some(chat) = live {
                metadata.push_str(&chat.receipts);
            }
            agent::message(history, "failure", &error.to_string(), &metadata)?;
            return Err(error);
        }
    };
    let saved = posted.expect("posted provider output");
    let pin = match committed {
        Ok(pin) => pin,
        Err(error) => {
            return Err(io::Error::other(format!(
                "Turn attempted, prompt commit failed ({error}). Inspect uncommitted Markdown including {saved} before retrying"
            )));
        }
    };
    let mut outcome = format!("Observation: {answer}\nExit: {status}\n");
    if let Some(chat) = live {
        chat.record(&mut outcome);
        outcome.push_str(&chat.receipts);
    }
    if !success {
        use std::fmt::Write as _;
        let _ = writeln!(
            outcome,
            "Failed-Prompt: {}\nDelivery: unknown",
            pin.revision
        );
        if let Ok(err) = &errors {
            let _ = writeln!(outcome, "Error: {}", quote(err));
        }
    }
    agent::record(history, &saved, "assistant", &reply, &outcome)?;
    let errors = errors?;
    if !success {
        return Err(io::Error::other(format!("launcher {status} {errors}")));
    }
    Ok(())
}

fn respond(run: &str, result: Result<()>) {
    match result {
        Ok(()) => println!(r#"{{"event":"done","run":{run}}}"#),
        Err(e) => println!(
            r#"{{"event":"error","run":{run},"text":{}}}"#,
            quote(&e.to_string())
        ),
    }
}

pub fn serve() -> Result<()> {
    super::provider::name()?;
    let sessions = Sessions::default();
    let models = if env::var_os("TOUCHSTONE_AGENT").is_some() {
        ""
    } else {
        r#","models""#
    };
    println!(
        r#"{{"version":1,"provider":"touchstone","capabilities":["resume","history","recent","references","timeline"{models}]}}"#
    );
    io::stdout().flush()?;

    let mut turns = Vec::<thread::JoinHandle<()>>::new();
    loop {
        let mut line = String::new();
        if io::stdin().read_line(&mut line)? == 0 {
            break;
        }
        if !line.ends_with('\n') {
            return Err(bad("incomplete request"));
        }
        let packet = object(&line)?;
        let run = quote(&packet.need("run")?);
        let op = packet.need("op")?;
        let listing = op == "models" && !models.is_empty();
        turns.retain(|job| !job.is_finished());

        let sessions = sessions.clone();
        turns.push(thread::Builder::new().spawn(move || {
            if op == "history" {
                respond(&run, saved::stream(&run, &line));
            } else if listing || op == "sessions" {
                let data = if listing {
                    sessions.models.lock().expect("model catalog").list()
                } else {
                    saved::page(&line)
                };
                match data {
                    Ok(result) => {
                        println!(r#"{{"event":"control","run":{run},"result":{result}}}"#);
                    }
                    Err(e) => println!(
                        r#"{{"event":"control","run":{run},"error":{}}}"#,
                        quote(&e.to_string())
                    ),
                }
            } else if !super::references::serve(&run, &line) {
                respond(&run, turn(&run, &line, &sessions));
            }
        })?);
    }
    for t in turns {
        let _ = t.join();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejected_frame_releases_a_worker_with_more_output() -> Result<()> {
        let mut cmd = Command::new("/bin/sh");
        cmd.args([
            "-c",
            "printf '{}\\n'; exec /bin/dd if=/dev/zero bs=65536 count=16",
        ])
        .stderr(Stdio::null());
        let mut live = Live::start(&mut cmd, String::new(), String::new(), 0)?;
        let err = live
            .send("1", "", &mut None)
            .expect_err("reject a frame without an answer");
        assert_eq!(err.to_string(), "missing answer");
        let (tx, rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            drop(live);
            let _ = tx.send(());
        });
        rx.recv_timeout(std::time::Duration::from_secs(2))
            .expect("worker blocked writing to abandoned pipe");
        Ok(())
    }
}
