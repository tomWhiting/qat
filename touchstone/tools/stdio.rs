//! Clients submit a turn or resume by ID. Touchstone owns the session,
//! prepares the provider input and records the evidence.
use super::{Fields, Result, agent, bad, object, profile, quote, records, run};
use std::{
    collections::HashMap,
    env,
    fmt::Write as _,
    fs::File,
    io::{self, BufRead, Write},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
};

struct Live {
    requested: String,
    resolved: String,
    provider: String,
    child: Child,
    output: io::BufReader<std::process::ChildStdout>,
}
#[derive(Default)]
struct State {
    sessions: Mutex<HashMap<String, Live>>,
    models: Mutex<super::provider::catalog::Catalog>,
}
type Sessions = Arc<State>;
impl Drop for Live {
    fn drop(&mut self) {
        self.child.stdin.take();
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
            provider,
            child,
            output,
        })
    }
    fn send(&mut self, run: &str, data: &str, retire: &mut Option<usize>) -> Result<String> {
        self.child
            .stdin
            .as_mut()
            .expect("piped stdin")
            .write_all(data.as_bytes())?;
        let mut line = String::new();
        let reply = loop {
            line.clear();
            if self.output.read_line(&mut line)? == 0 {
                return Err(bad("provider stopped, inspect history before retrying"));
            }
            let frame = object(line.trim_end())?;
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
fn saved_route(history: &crate::History) -> Result<(String, String)> {
    let tip = history.tip(history.branch())?;
    let events = history.event_page(&tip, "Provider: ", &[])?;
    let Some(id) = events.lines().next() else {
        return Ok((
            super::provider::name()?,
            env::var("TOUCHSTONE_MODEL").unwrap_or_default(),
        ));
    };
    let event = history.description(id)?;
    let get = |key| {
        super::field(&event, key)
            .map(|s| super::json::decode(super::json::parse(s)?))
            .transpose()
    };
    let provider = get("Provider: ")?
        .filter(|p| matches!(p.as_str(), "codex" | "claude"))
        .ok_or_else(|| bad("Saved provider unavailable. Choose a model with /model."))?;
    let model = get("Requested-Model: ")?
        .or(get("Resolved-Model: ")?)
        .unwrap_or_default();
    Ok((provider, model))
}

fn prepare(
    cmd: &mut Command,
    history: &crate::History,
    text: &str,
    facts: &mut String,
    choice: Option<&str>,
    id: &str,
    sessions: &Sessions,
) -> Result<(Option<Live>, String)> {
    if env::var_os("TOUCHSTONE_AGENT").is_some() {
        let data = super::provider::prepare(cmd, history, text, false, facts)?;
        return Ok((None, data));
    }
    let old = sessions.sessions.lock().expect("session map").remove(id);
    if let Some(chat) = old.filter(|old| choice.is_none_or(|m| m == old.model())) {
        chat.record(facts);
        facts.push_str("Context: continued\n");
        return Ok((Some(chat), format!("{}\n", quote(text))));
    }
    let (provider, model) = if let Some(id) = choice {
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
            None => saved_route(history)?.0,
        };
        (provider, id.to_owned())
    } else {
        saved_route(history)?
    };
    cmd.env("TOUCHSTONE_PROVIDER", &provider)
        .env_remove("TOUCHSTONE_MODEL");
    if !model.is_empty() {
        cmd.env("TOUCHSTONE_MODEL", &model);
    }
    let mut data = text.to_owned();
    super::provider::previous(history, &mut data, facts)?;
    cmd.arg("--infer").arg(text.len().to_string());
    let chat = Live::start(cmd, model, provider, data.len() - text.len())?;
    chat.record(facts);
    Ok((Some(chat), data))
}

fn emit_answer(run: &str, reply: &str, retire: Option<usize>) {
    // Keep the preview visible through publication. Replace it and deliver
    // the saved answer together, even with other runs sharing stdout.
    let text = quote(reply);
    let mut out = io::stdout().lock();
    if let Some(n) = retire {
        let _ = writeln!(
            out,
            r#"{{"event":"item","run":{run},"id":"commentary-{n}","kind":"agent","text":""}}"#
        );
    }
    let _ = writeln!(
        out,
        r#"{{"event":"item","run":{run},"id":"answer","kind":"agent","text":{text}}}"#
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
    emit_answer(run, &reply, None);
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
    let history = if id.is_empty() {
        let h = touchstone_history::begin()?;
        id = h
            .root()
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .ok_or_else(|| bad("missing session ID"))?
            .into();
        h
    } else {
        let home = touchstone_history::home(|k| env::var_os(k))?;
        touchstone_history::resume(
            &touchstone_history::sessions(&home)?,
            &id,
            &env::current_dir()?,
        )?
    };
    let lock = File::options()
        .append(true)
        .create(true)
        .open(history.git_dir().join("ts-turn"))?;
    lock.try_lock().map_err(|_| bad("session already in use"))?;
    println!(r#"{{"event":"session","run":{run},"thread":"{id}"}}"#);
    if replay(&history, run, &prompt, &answer, &text)? {
        return Ok(());
    }
    let marker = pending(&history, &prompt)?;
    let system = profile::session(&history, true)?;
    let mut cmd = agent::launcher(&history, &system)?;
    // Publish the exact bytes as Markdown before dispatch. Tools that need
    // a Git reference wait for publication, while the launcher can start now.
    let guard = records::lock(&history)?;
    // The state of the checkout never decides whether a message can be sent.
    let unsaved = history.saves().err();
    let mut facts = format!(
        "Role: user\nObservation: {prompt}\nSystem: {}\n",
        quote(&system)
    );
    if let Some(error) = unsaved {
        let _ = writeln!(facts, "Unsaved: {}", quote(&error.to_string()));
    }
    let (mut live, stdin) = prepare(
        &mut cmd,
        &history,
        &text,
        &mut facts,
        request.text("model")?.as_deref(),
        &id,
        sessions,
    )?;
    let path = history.post(&touchstone_history::stamp(0)?, &text)?;
    std::fs::hard_link(history.root().join(&path), &marker)?;
    let mut retire = None;
    let (committed, output) = thread::scope(|scope| {
        let h = &history;
        let publish = scope.spawn(move || {
            let _guard = guard;
            let pin = h.commit_post(&h.tip(h.branch())?, &path, &text, &facts)?;
            let _ = std::fs::remove_file(marker);
            Ok::<_, io::Error>(pin)
        });
        let output = if let Some(chat) = live.as_mut() {
            chat.send(run, &stdin, &mut retire)
                .map(|reply| (true, "exit status: 0".to_owned(), reply, Ok(String::new())))
        } else {
            run::capture(&mut cmd, stdin)
                .map(|(status, out, err)| (status.success(), status.to_string(), out, err))
        };
        (publish.join().expect("prompt writer"), output)
    });
    let reply = record_response(&history, &answer, committed, output, live.as_ref())?;
    if let Some(chat) = live {
        if !chat.model().is_empty() {
            let model = quote(chat.model());
            let resolved = quote(&chat.resolved);
            println!(r#"{{"event":"settings","run":{run},"model":{model},"resolved":{resolved}}}"#);
        }
        sessions
            .sessions
            .lock()
            .expect("session map")
            .insert(id, chat);
    }
    emit_answer(run, &reply, retire);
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
) -> Result<String> {
    let (success, status, reply, errors) = match output {
        Ok(result) => result,
        Err(error) => {
            let delivery = if error.kind() == io::ErrorKind::ConnectionRefused {
                "rejected"
            } else {
                "unknown"
            };
            let revision = committed?.revision;
            let metadata = format!(
                "Observation: {answer}\nFailed-Prompt: {revision}\nDelivery: {delivery}\nExit: failed\n"
            );
            agent::message(history, "failure", &error.to_string(), &metadata)?;
            return Err(error);
        }
    };
    let pin = match committed {
        Ok(pin) => pin,
        Err(error) => {
            let saved = history.post(&touchstone_history::stamp(0)?, &reply)?;
            return Err(io::Error::other(format!(
                "Turn attempted, prompt commit failed ({error}). Inspect uncommitted Markdown including {saved} before retrying"
            )));
        }
    };
    let mut outcome = format!("Observation: {answer}\nExit: {status}\n");
    if let Some(chat) = live {
        chat.record(&mut outcome);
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
    agent::message(history, "assistant", &reply, &outcome)?;
    let errors = errors?;
    if !success {
        return Err(io::Error::other(format!("launcher {status} {errors}")));
    }
    Ok(reply)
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
        r#"{{"version":1,"provider":"touchstone","capabilities":["resume","references"{models}]}}"#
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
        let listing = packet.need("op")? == "models" && !models.is_empty();
        turns.retain(|job| !job.is_finished());

        let sessions = sessions.clone();
        turns.push(thread::Builder::new().spawn(move || {
            if listing {
                let data = sessions.models.lock().expect("model catalog").list();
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
