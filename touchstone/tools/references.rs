//! A client asks for what this history keeps. Each request names its session
//! and gets one private reply. Reading never dispatches work, and no request
//! here starts a turn or contacts a provider.
mod notes;
mod search;
pub use search::find as find_comments;

use super::{Fields, History, Result, bad, object, quote, records};
use lodestone_json::Value;
use std::{env, fmt::Write as _, ops::Range};
use touchstone::Source;
use touchstone_history::Pin;

/// The item a successful turn records its reply under. Commentary and
/// partial text use other identities or no record at all.
const ANSWER: &str = "answer";
const STALE: &str = "Conversation or selection changed · select again";

type Input = (Pin, Option<Range<usize>>);

/// Answer one `reference` packet. Any other operation is left to the caller.
pub fn serve(run: &str, packet: &str) -> bool {
    if !object(packet).is_ok_and(|p| p.get("op").is_some_and(|op| op.equals_str("reference"))) {
        return false;
    }
    match answer(packet) {
        Ok(text) => println!(
            r#"{{"event":"control","run":{run},"result":{}}}"#,
            quote(&text)
        ),
        Err(error) => println!(
            r#"{{"event":"control","run":{run},"error":{}}}"#,
            quote(&error.to_string())
        ),
    }
    true
}

fn answer(packet: &str) -> Result<String> {
    let request = object(packet)?;
    let action = request.text("action")?.unwrap_or_default();
    let argument = request.text("argument")?.unwrap_or_default();
    if action.contains(char::is_control) || argument.contains('\0') {
        return Err(bad("Invalid Touchstone request"));
    }
    let thread = request
        .text("thread")?
        .filter(|id| !id.is_empty())
        .ok_or_else(|| bad("Open a saved conversation first"))?;
    let home = touchstone_history::home(|key| env::var_os(key))?;
    let h = touchstone_history::resume(
        &touchstone_history::sessions(&home)?,
        &thread,
        &env::current_dir()?,
    )?;
    if action == "path" {
        return Ok(h.root().display().to_string());
    }
    // Join a prompt that is still being published. Never hold its lock
    // while reading or across the write below.
    drop(records::lock(&h)?);
    match action.as_str() {
        "" | "list" => list(&h, &argument),
        "messages" => messages(&h, &argument),
        "find-comments" | "older-comments" => {
            if request.get("selection").is_some() {
                return Err(bad("Use comments for a selection, find-comments for text"));
            }
            search::find(&h, &argument, action == "older-comments")
        }
        "new-note" => {
            if request.get("selection").is_some() {
                return Err(bad("Use comment to attach a note to a selection"));
            }
            notes::create(&h, &argument)
        }
        "read-note" => notes::preview(&h, &argument),
        "edit" => notes::open(&h, &argument),
        "revise" | "note-copy" => notes::save(&h, &argument, action == "note-copy"),
        "comments" | "comment" => {
            let selection = request
                .get("selection")
                .ok_or_else(|| bad("Select conversation text first"))?;
            let inputs = selected(&h, selection)?;
            let sources = inputs.iter().map(source).collect::<Vec<_>>();
            if action == "comments" {
                if !argument.is_empty() {
                    return Err(bad("Select conversation text first"));
                }
                return notes::matching(&h, &sources);
            }
            let (id, note) = h.comment(&sources, &argument)?;
            Ok(format!(
                "Comment saved {id}\nMarkdown {}\n{}",
                note.revision,
                h.root().join(note.path).display()
            ))
        }
        "keep" => {
            let inputs = if argument.contains('/') {
                resolve(&h, &argument)?
            } else if let Some(selection) = request.get("selection") {
                selected(&h, selection)?
            } else if argument.is_empty() {
                vec![(final_answer(&h, request.text("latest")?.as_deref())?, None)]
            } else {
                return Err(bad("Use keep, keep PATH[:START..END] or keep REV:PATH"));
            };
            let sources = inputs.iter().map(source).collect::<Vec<_>>();
            Ok(format!("Kept {}", h.keep(&sources)?))
        }
        "open" | "preview" => open(&h, &action, &argument),
        "before" | "fork" => h.branch_turn(&argument, action == "before"),
        "branch" => {
            if !binding(&argument)
                || records::field(&h.description(&argument)?, "Members: ").is_none()
            {
                return Err(bad("Choose a kept passage to branch from"));
            }
            let inputs = resolve(&h, &argument)?;
            let [one] = inputs.as_slice() else {
                return Err(bad("Choose one message or passage to branch from"));
            };
            h.read(&source(one))?;
            h.branch_session(&source(one), &argument)
        }
        "append" => append(&h, &argument),
        "draft" => Err(bad(
            "No unsent draft · Longhand writes each prompt to the history before delivery",
        )),
        "work" | "agent" | "cancel" | "accept" | "decline" => Err(bad(&format!(
            "Longhand does not offer {action} to a client · ask in the conversation to start work from a kept reference"
        ))),
        _ => Err(bad(
            "Expected list, open, preview, keep, comment, comments, find-comments, older-comments, new-note, read-note, edit, revise, note-copy, branch, before, fork, path, messages or append",
        )),
    }
}

fn messages(h: &History, argument: &str) -> Result<String> {
    let offset = if argument.is_empty() {
        0
    } else {
        argument.parse().map_err(|_| bad("Use messages [OFFSET]"))?
    };
    h.saves()?;
    Ok(format!("{}\n{}", h.root().display(), h.messages(offset)?))
}

/// The one rule for what counts as a turn's answer, whoever asks. The
/// reply is recorded under [`ANSWER`] by a turn that finished successfully.
/// A failure receipt and a failed launcher's partial output share that key,
/// so a key that exists proves nothing.
fn answered(event: &str) -> bool {
    records::field(event, "Role: ") == Some("assistant")
        && records::field(event, "Exit: ") == Some("exit status: 0")
}

/// The default Keep, with no selection. Start from the run of the newest
/// prompt the client names and require that run's [`answered`] reply. Never
/// look back to an earlier run, and never accept commentary or partial text.
fn final_answer(h: &History, latest: Option<&str>) -> Result<Pin> {
    let run = latest
        .filter(|run| !run.is_empty())
        .ok_or_else(|| bad("No reply to keep here yet · select a message or name a reference"))?;
    let key = touchstone_history::item_key(run, ANSWER, "complete")?;
    let unfinished = || bad("The last turn has no recorded answer · nothing kept");
    let (revision, event) = h.find_event(&key)?.ok_or_else(unfinished)?;
    if !answered(&event) {
        return Err(bad("The last turn failed · nothing kept"));
    }
    let path = records::field(&event, "Body: ").ok_or_else(unfinished)?;
    Ok(Pin {
        revision,
        path: path.into(),
    })
}

/// Pair what a view shows with what was recorded, by run and item identity.
/// Displayed text must match, since a range counts bytes of the recorded
/// body. An item with no text names the recorded file directly.
fn selected(h: &History, selection: Value<'_>) -> Result<Vec<Input>> {
    if selection.raw()[0] != b'[' {
        return Err(bad("Expected a selection array"));
    }
    let mut inputs = Vec::new();
    for item in selection.children().map(|c| c.value) {
        let id = item.need("id")?;
        let key = touchstone_history::item_key(&item.need("run")?, &id, "complete")?;
        let missing = || bad("No complete recording of this message");
        let (revision, event) = h.find_event(&key)?.ok_or_else(missing)?;
        // Choosing a failed turn's text by hand does not make it an answer.
        // A prompt, or the answer of a turn that succeeded, stays a choice.
        if id == ANSWER && !answered(&event) {
            return Err(bad("That turn failed · nothing kept"));
        }
        // An error text recorded under any other key is not a message.
        if records::field(&event, "Role: ") == Some("failure") {
            return Err(missing());
        }
        let pin = Pin {
            revision,
            path: records::field(&event, "Body: ").ok_or_else(missing)?.into(),
        };
        // With text the view shows a copy, which must match the recording.
        // Without it the view shows the recorded file itself, so there is
        // nothing to compare and the range is checked against that file.
        let shown = item.text("text")?;
        if let Some(text) = &shown
            && h.read(&pin.source())? != *text
        {
            return Err(bad(STALE));
        }
        let bound = |name| {
            item.get(name)
                .map(|v| super::raw(v).parse::<usize>())
                .transpose()
                .map_err(|_| bad("Expected a nonempty byte range START..END"))
        };
        let span = match (bound("start")?, bound("end")?) {
            (Some(start), Some(end)) if start < end => Some(start..end),
            (None, None) => None,
            _ => return Err(bad("Expected a nonempty byte range START..END")),
        };
        if shown.is_none()
            && let Some(span) = &span
        {
            // A range counts bytes of the dated file as shown. Once that
            // file differs from the recording, the range names other words.
            let body = h.read(&pin.source())?;
            if !h.unchanged(&pin.path, &body) {
                return Err(bad(STALE));
            }
            if body.get(span.clone()).is_none() {
                return Err(bad("Expected a byte range inside the recorded message"));
            }
        }
        inputs.push((pin, span));
    }
    if inputs.is_empty() {
        return Err(bad(STALE));
    }
    Ok(inputs)
}

fn input(src: Source<'_>) -> Input {
    (
        Pin {
            revision: src.revision.into(),
            path: src.path.into(),
        },
        src.bytes,
    )
}

fn source((pin, span): &Input) -> Source<'_> {
    Source {
        bytes: span.clone(),
        ..pin.source()
    }
}

pub fn range(text: &str) -> Result<Range<usize>> {
    let invalid = || bad("Expected a nonempty byte range START..END");
    let (a, b) = text.split_once("..").ok_or_else(invalid)?;
    let a = a.parse().map_err(|_| invalid())?;
    let b = b.parse().map_err(|_| invalid())?;
    (a < b).then_some(a..b).ok_or_else(invalid)
}

fn binding(id: &str) -> bool {
    id.len() == 40 && id.bytes().all(|c| c.is_ascii_hexdigit())
}

fn members(h: &History, id: &str) -> Result<Vec<String>> {
    let event = h.description(id)?;
    let refs = records::field(&event, "Members: ")
        .unwrap_or(id)
        .split_whitespace()
        .map(String::from)
        .collect::<Vec<_>>();
    if refs.is_empty() {
        return Err(bad("Invalid binding"));
    }
    Ok(refs)
}

/// A kept ID, a dated path for its original text or a full `REV:PATH`, each
/// with an optional byte range. Git already supplies a portable address, so
/// accept one without creating a pin.
fn resolve(h: &History, reference: &str) -> Result<Vec<Input>> {
    if reference.contains('/') {
        let item = match reference.split_once(':') {
            Some((revision, _)) if revision.len() == 40 => input(History::passage(reference)?),
            Some((path, span)) => (h.original(path)?, Some(range(span)?)),
            None => (h.original(reference)?, None),
        };
        h.read(&source(&item))?;
        return Ok(vec![item]);
    }
    let (id, bytes) = reference.split_once(':').unwrap_or((reference, ""));
    let (id, current) = id
        .strip_suffix("@current")
        .map_or((id, false), |s| (s, true));
    let mut inputs = Vec::new();
    let editable = if binding(id) {
        for member in members(h, id)? {
            let event = h.description(&member)?;
            let doc = History::document(&member, &event)?
                .ok_or_else(|| bad("Select a Markdown reference"))?;
            inputs.push(input(doc));
        }
        true
    } else {
        let receipt = Receipt::load(h, id)?;
        inputs = receipt.inputs()?;
        matches!(receipt.status.as_str(), "pinned" | "accepted")
    };
    if current || !bytes.is_empty() {
        let [(pin, span @ None)] = inputs.as_mut_slice() else {
            return Err(bad("Select one whole document first"));
        };
        if current {
            if !editable {
                return Err(bad("No editable main document"));
            }
            pin.revision = h.tip(h.branch())?;
        }
        if !bytes.is_empty() {
            *span = Some(range(bytes)?);
        }
    }
    Ok(inputs)
}

fn list(h: &History, prefix: &str) -> Result<String> {
    if !prefix.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(bad("Use list [ID prefix]"));
    }
    let mut out = String::from("Touchstones · open ID · preview ID\n");
    for line in h
        .recent_bindings()?
        .lines()
        .filter(|l| l.starts_with(prefix))
    {
        if let Some((id, title)) = line.split_once(' ') {
            let _ = writeln!(out, "{id}  pinned  {}", title.trim());
        }
    }
    let page = h.recent(&format!("job-{prefix}"))?;
    let mut fields = page.split_terminator('\0');
    while let (Some(name), Some(body)) = (fields.next(), fields.next()) {
        let name = name.trim();
        // A full-length name is a worker branch of this runtime, with no receipt.
        let Some(id) = name.strip_prefix("job-").filter(|id| id.len() != 40) else {
            continue;
        };
        let fallback;
        let body = if body.lines().any(|l| l.trim_start().starts_with(name)) {
            body
        } else {
            fallback = h
                .receipt(name)
                .and_then(|at| h.description(&at))
                .unwrap_or_default();
            &fallback
        };
        let mut header = body
            .lines()
            .map(str::trim_start)
            .find(|l| l.starts_with(name))
            .unwrap_or("")
            .split('\t')
            .skip(1);
        let status = header.next().unwrap_or("incomplete");
        let path = records::field(body, "Body: ")
            .or_else(|| header.next())
            .unwrap_or("inspect");
        let _ = writeln!(out, "{id}  {status}  {path}");
    }
    Ok(out)
}

/// A short ID from an earlier client names a receipt on its own `job-ID`
/// branch. Reading one stays possible. Nothing here writes or repairs it.
struct Receipt {
    branch: String,
    status: String,
    path: String,
    proposal: String,
    accepted: String,
    details: String,
}

impl Receipt {
    fn load(h: &History, id: &str) -> Result<Self> {
        if id.is_empty() || id.len() > 32 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(bad("Expected a Touchstone ID, a dated path or REV:PATH"));
        }
        let branch = format!("job-{id}");
        let at = h.receipt(&branch)?;
        let raw = h.description(&at)?;
        let invalid = || bad("Incomplete assignment record · inspect branch");
        let (_, receipt) = raw
            .split_once(&format!("\n{branch}\t"))
            .ok_or_else(invalid)?;
        let (head, details) = receipt.split_once('\n').ok_or_else(invalid)?;
        let [status, path, _base, proposal, accepted] = head.split('\t').collect::<Vec<_>>()[..]
        else {
            return Err(invalid());
        };
        let mut receipt = Self {
            branch,
            status: status.into(),
            path: path.into(),
            proposal: proposal.into(),
            accepted: accepted.into(),
            details: details.into(),
        };
        if status == "proposed" && proposal.is_empty() {
            receipt.proposal = at;
            receipt.path = records::field(&raw, "Body: ").ok_or_else(invalid)?.into();
        }
        Ok(receipt)
    }

    fn inputs(&self) -> Result<Vec<Input>> {
        if self.status == "pinned" {
            return self
                .details
                .lines()
                .filter_map(|l| l.strip_prefix("Input: "))
                .map(|value| History::passage(value).map(input))
                .collect();
        }
        let revision = if self.status == "accepted" {
            &self.accepted
        } else {
            &self.proposal
        };
        if revision.is_empty() {
            return Err(bad("No result yet"));
        }
        Ok(vec![(
            Pin {
                revision: revision.clone(),
                path: self.path.clone(),
            },
            None,
        )])
    }

    fn preview(&self, h: &History, id: &str) -> Result<String> {
        let mut out = format!(
            "Touchstone {id} · {}\nBranch: {}\n",
            self.status, self.branch
        );
        if self.status == "pinned" || !self.proposal.is_empty() {
            for input in self.inputs()? {
                let _ = write!(out, "{}:{}", input.0.revision, input.0.path);
                if let Some(span) = &input.1 {
                    let _ = write!(out, ":{}..{}", span.start, span.end);
                }
                let _ = writeln!(out, "\n{}\n", h.read(&source(&input))?);
            }
        }
        out.push_str(&self.details);
        Ok(out)
    }
}

// Resolve the entire request before capturing an editor save. A private
// read of one document is not a conversation-wide publication boundary.
fn current(reference: &str) -> bool {
    reference
        .split(':')
        .next()
        .is_some_and(|id| id.ends_with("@current"))
}

fn capture(h: &History, target: &mut Input) -> Result<()> {
    let tip = h.tip(h.branch())?;
    target.0 = h.capture(
        h.branch(),
        &Source {
            revision: &tip,
            ..target.0.source()
        },
    )?;
    Ok(())
}

fn open(h: &History, action: &str, argument: &str) -> Result<String> {
    let (latest, page);
    let id = if action == "preview" && argument.is_empty() {
        latest = h.recent_bindings()?;
        if let Some(id) = latest.split_whitespace().next() {
            id
        } else {
            page = h.recent("job-")?;
            page.split('\0')
                .step_by(2)
                .filter_map(|name| name.trim().strip_prefix("job-"))
                .find(|id| id.len() != 40)
                .ok_or_else(|| bad("No Touchstones yet"))?
        }
    } else {
        argument
    };
    let mut out = format!("Touchstone {id}");
    if !binding(id) {
        if action == "preview" {
            return Receipt::load(h, id)?.preview(h, id);
        }
        let mut inputs = resolve(h, id)?;
        if action == "open" && current(id) {
            let _guard = records::lock(h)?;
            capture(h, &mut inputs[0])?;
        }
        for input in inputs {
            out.push('\n');
            out.push_str(&h.read(&source(&input))?);
        }
        return Ok(out);
    }
    for member in members(h, id)? {
        let event = h.description(&member)?;
        out.push('\n');
        if let Some(src) = History::document(&member, &event)? {
            out.push_str(&h.read(&src)?);
        } else if let Some(raw) = records::field(&event, "Output: ") {
            out.push_str(&object(raw)?.text("text")?.unwrap_or_default());
        } else {
            let _ = write!(
                out,
                "{member}  {}",
                event.lines().next().unwrap_or_default()
            );
        }
    }
    Ok(out)
}

/// Add exact text to the current whole document and cite its source.
fn append(h: &History, argument: &str) -> Result<String> {
    let (from, to) = argument
        .split_once(' ')
        .ok_or_else(|| bad("Use append SOURCE DESTINATION"))?;
    let mut inputs = resolve(h, from)?;
    let [input] = inputs.as_mut_slice() else {
        return Err(bad("Select one passage"));
    };
    let mut targets = resolve(h, &format!("{to}@current"))?;
    let _guard = records::lock(h)?;
    if current(from) {
        capture(h, input)?;
    }
    let src = source(input);
    let text = h.read(&src)?;
    capture(h, &mut targets[0])?;
    let current = source(&targets[0]);
    let mut body = h.read(&current)?;
    body.push_str(&text);
    let pin = h.accept(h.branch(), &current, &src, &body)?;
    Ok(format!(
        "Saved {}\n{}",
        pin.revision,
        h.root().join(pin.path).display()
    ))
}
