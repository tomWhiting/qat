//! Dispatch only at explicit calls. A missing completion stays unknown.
use super::{Fields, History, Result, Value, bad, field, object, quote, raw, read, records, save};
use std::borrow::Cow;
use std::fmt::Write as _;
use std::{
    env,
    fs::File,
    io::{self, Write},
    path::Path,
    process::{Child, Command, Stdio},
    thread,
};

/// By default, an output up to this size reaches the model whole. A larger one arrives
/// as its first and last lines with its size and the reference to the rest.
pub const INLINE: u64 = 32 * 1024;
const HEAD: u64 = 16 * 1024;
const TAIL: u64 = 8 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Receipt {
    Full,
    Brief,
    RefsOnly,
}

impl Receipt {
    fn requested(args: Value<'_>) -> Result<Self> {
        match (super::flag(args, "brief")?, super::flag(args, "refs_only")?) {
            (false, false) => Ok(Self::Full),
            (true, false) => Ok(Self::Brief),
            (false, true) => Ok(Self::RefsOnly),
            (true, true) => Err(bad("choose brief or refs_only, not both")),
        }
    }
}

pub fn start(
    h: &History,
    tool: &str,
    args: Value<'_>,
    pipes: &[String],
    mut meta: String,
) -> Result<String> {
    let agent = tool == "agent";
    let mut child = Command::new(env::current_exe()?);
    let task = if agent {
        args.check(&[
            "description",
            "prompt",
            "anchor",
            "instructions",
            "profile",
            "provider",
            "model",
        ])?;
        if let Some(id) = args.text("instructions")? {
            super::cli::instructions(h, &id)?;
            let _ = writeln!(meta, "Instructions: {id}");
        }
        let launcher = super::agent::route(&mut child, args)?;
        let origin = match args.text("anchor")? {
            Some(id) => id,
            None if pipes.len() == 1 => pipes[0].clone(),
            None => h.tip(h.branch())?,
        };
        h.description(&origin)?;
        let _ = writeln!(meta, "Agent: {}\nOrigin: {origin}", quote(&launcher));
        args.need("prompt")?
    } else {
        args.check(&["description", "command", "background", "brief", "refs_only"])?;
        args.need("command")?
    };
    let mode = Receipt::requested(args)?;
    let background = agent || super::flag(args, "background")?;
    if task.contains('\0') {
        return Err(bad("NUL in task"));
    }
    let profile = args
        .text("profile")?
        .as_deref()
        .map(super::profile::load)
        .transpose()?;
    let anchor = args.text("anchor")?;
    let inputs = if pipes.is_empty() {
        anchor.as_slice()
    } else {
        pipes
    };
    for source in inputs {
        let receipt = records::inspect(h, source)?;
        let response = object(&receipt)?;
        if response.text("status")?.as_deref() == Some("unknown") {
            return Err(bad("no result yet, follow the receipt first"));
        }
        // A result can be reopened on another branch without the caller's index.
        let result = response.text("result")?;
        let _ = writeln!(meta, "Input: {}", result.as_deref().unwrap_or(source));
    }
    meta.push_str(if agent {
        "Run: prompt\n"
    } else {
        "Run: command\n"
    });
    let system = if agent {
        super::profile::session(h, true)?
    } else {
        String::new()
    };
    let id = save(h, &meta)?;
    if background {
        child
            .env_remove("TS_PENDING_PROFILE")
            .env("TS_PENDING_SYSTEM", system);
        if let Some(body) = profile {
            child.env("TS_PENDING_PROFILE", body);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            child.process_group(0);
        }
        let mut worker = child
            .args(["--worker", &id])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| bad(&format!("worker launch failed for {id}: {e}")))?;
        let mut input = worker.stdin.take().expect("worker pipe");
        thread::spawn(move || {
            let _ = worker.wait();
        });
        input.write_all(task.as_bytes())?;
    } else {
        worker(h, &id, &task)?;
    }
    receipt(h, &id, &h.description(&id)?, mode)
}

pub fn again(
    h: &History,
    id: &str,
    input: Value<'_>,
    description: &str,
    origin: &str,
) -> Result<String> {
    let prior = h.description(id)?;
    let kind = field(&prior, "Run: ").ok_or_else(|| bad("no follow-up input offered"))?;
    if !matches!(kind, "command" | "prompt") || input.raw()[0] != b'{' {
        return Err(bad("invalid follow-up"));
    }
    input.check(&[kind])?;
    let value = quote(&input.need(kind)?);
    let mut args = format!(
        "{{\"description\":{},\"{kind}\":{value}",
        quote(description)
    );
    let original = object(field(&prior, "Call: ").ok_or_else(|| bad("missing original"))?)?;
    if original.get("background").is_some_and(|v| raw(v) == "true") {
        args.push_str(",\"background\":true");
    }
    for name in ["anchor", "profile", "provider", "model", "instructions"] {
        if let Some(v) = original.text(name)? {
            let _ = write!(args, ",\"{name}\":{}", quote(&v));
        }
    }
    args.push('}');
    let tool = if kind == "command" { "shell" } else { "agent" };
    let pipes = records::fields(&prior, "Pipe: ")
        .map(String::from)
        .collect::<Vec<_>>();
    let mut meta =
        format!("Action: {description}\nTool: {tool}\nCall: {args}\nPrevious: {id}\n{origin}");
    for pipe in &pipes {
        let _ = writeln!(meta, "Pipe: {pipe}");
    }
    start(h, tool, object(&args)?, &pipes, meta)
}

pub fn worker(h: &History, id: &str, task: &str) -> Result<String> {
    let event = h.description(id)?;
    let kind = field(&event, "Run: ").ok_or_else(|| bad("expected an action"))?;
    let args = object(field(&event, "Call: ").ok_or_else(|| bad("missing call"))?)?;
    let key = format!("tool-{id}");
    if args.need(kind)? != task || h.find_event(&key)?.is_some() {
        return Err(bad("mismatched or finished action"));
    }
    let (result, output) = match execute(h, id, &event, task, super::flag(args, "refs_only")?) {
        Ok(result) => result,
        Err(error) => (
            format!(
                "{{\"status\":\"incomplete\",\"error\":{}}}",
                quote(&error.to_string())
            ),
            None,
        ),
    };
    let meta = format!("Observation: {key}\nResult: {id}\nOutput: {result}");
    output
        .map_or_else(
            || save(h, &meta),
            |output| records::save_output(h, &meta, &output),
        )
        .map_err(|e| bad(&format!("cannot record outcome for {id}: {e}")))?;
    Ok(String::new())
}

pub fn selection(h: &History, event: &str) -> Result<String> {
    let mut data = String::new();
    for source in records::fields(event, "Input: ") {
        let receipt = records::inspect(h, source)?;
        for item in records::items(&receipt)?.children() {
            data.push_str(raw(item.value));
            data.push('\n');
        }
    }
    Ok(data)
}

// A Shell command's streams go to files as they arrive. Only the selection
// piped in is held, so a filter's unchanged rows can keep their identity.
// Text the model receives whole is recorded with the event, at no further
// cost in Git. Anything larger, or not UTF-8, is committed as files.
fn shell(
    h: &History,
    id: &str,
    command: &mut Command,
    data: &str,
    refs_only: bool,
) -> Result<(String, Option<String>)> {
    let spool = h.spool(id)?;
    let kept = spooled(command, data.to_owned(), &spool).and_then(|(status, out, err)| {
        let text = |name: &str, size: u64, limit: u64| {
            if size > limit {
                return Ok(None);
            }
            std::fs::read(spool.join(name)).map(|bytes| String::from_utf8(bytes).ok())
        };
        // A refs-only caller can read either stream by range even after a
        // clone. Commit both files, including empty ones. Only read stdout
        // here if it could carry unchanged rows from a pipe.
        let stdout = if refs_only && (data.is_empty() || !status.success()) {
            None
        } else {
            text("stdout", out, INLINE.max(data.len() as u64))?
        };
        let input = data.lines().collect::<std::collections::HashSet<_>>();
        let filtered = status.success()
            && !input.is_empty()
            && stdout
                .as_ref()
                .is_some_and(|out| !out.is_empty() && out.lines().all(|line| input.contains(line)));
        let exit = quote(&status.to_string());
        let status = if status.success() { "done" } else { "failed" };
        let start = format!("{{\"status\":\"{status}\",\"exit\":{exit},\"filtered\":{filtered}");
        if !refs_only
            && (filtered || out <= INLINE)
            && let Some(stdout) = &stdout
            && let Some(stderr) = text("stderr", err, INLINE)?
        {
            h.keep_copy(&spool, id)?;
            return Ok((
                format!(
                    "{start},\"text\":{},\"stderr\":{}}}",
                    quote(stdout),
                    quote(&stderr)
                ),
                None,
            ));
        }
        let output = h.keep_output(&spool, id)?;
        Ok((
            format!("{start},\"output\":\"{output}\",\"bytes\":{out},\"stderr_bytes\":{err}}}"),
            Some(output),
        ))
    });
    if kept.is_err() {
        let _ = std::fs::remove_dir_all(&spool);
    }
    kept
}

fn execute(
    h: &History,
    id: &str,
    event: &str,
    task: &str,
    refs_only: bool,
) -> Result<(String, Option<String>)> {
    let mut history = None;
    let (mut command, mut stdin) = if let Some(origin) = field(event, "Origin: ") {
        let branch = format!("job-{id}");
        h.fork(&branch, origin)?;
        h.worktree(&branch)?;
        let root = h
            .root()
            .parent()
            .ok_or_else(|| bad("missing history parent"))?
            .join(branch);
        let linked = History::linked(&root)?;
        let name = object(field(event, "Call: ").ok_or_else(|| bad("missing agent args"))?)?
            .text("profile")?;
        // Leave Call.prompt untouched: reconstructing prior context must not
        // replay this assignment's directions. Text never sets tool policy.
        let scoped;
        let input = if let Some(pin) = field(event, "Instructions: ") {
            let directions = super::cli::instructions(h, pin)?;
            scoped = format!("{directions}\n\n---\n\n{task}");
            &scoped
        } else {
            task
        };
        let cmd = super::agent::assignment(
            &linked,
            id,
            input,
            name.as_deref(),
            field(event, "Input: ").is_some(),
        )?;
        history = Some(linked);
        cmd
    } else {
        let mut cmd = Command::new("bash");
        if env::var("TOUCHSTONE_PROVIDER").as_deref() == Ok("responses") {
            cmd.env_remove("OPENAI_API_KEY");
        }
        cmd.env("TOUCHSTONE_HISTORY", h.root())
            .env("TOUCHSTONE_TOOLS", env::current_exe()?)
            .env("LONGHAND", env::current_exe()?)
            .args(["-c", task]);
        (cmd, String::new())
    };
    let data = selection(h, event)?;
    if history.is_none() {
        return shell(h, id, &mut command, &data, refs_only);
    }
    // Only unchanged source rows may retain their identity through a filter.
    let input = data.lines().collect::<std::collections::HashSet<_>>();
    stdin.push_str(&data);
    let child = start_capture(&mut command, &stdin)?;
    let (status, out, err) = capture(child, stdin)?;
    if let Some(linked) = history {
        super::agent::message(
            &linked,
            "assistant",
            &out,
            &format!("Result-For: {id}\nExit: {status}\n"),
        )?;
    }
    let filtered = status.success()
        && !input.is_empty()
        && !out.is_empty()
        && out.lines().all(|line| input.contains(line));
    let exit = quote(&status.to_string());
    let status = if status.success() { "done" } else { "failed" };
    let output = format!(
        "{{\"status\":\"{status}\",\"exit\":{exit},\"filtered\":{filtered},\"text\":{},\"stderr\":{}}}",
        quote(&out),
        quote(&err?)
    );
    Ok((output, None))
}

// Drain one stream to its file through a fixed buffer, up to EOF.
fn drain(mut from: impl io::Read, path: &Path) -> Result<u64> {
    let mut file = File::create(path)?;
    touchstone_history::copy(&mut from, u64::MAX, &mut file)
}

/// Run a command with both streams kept as files in `spool`. Returns the
/// exit status and the size of each stream. Nothing of either is held.
fn spooled(
    command: &mut Command,
    data: String,
    spool: &Path,
) -> Result<(std::process::ExitStatus, u64, u64)> {
    let mut child = command
        .env_remove("TS_PENDING_PROFILE")
        .env_remove("TS_PENDING_SYSTEM")
        .stdin(if data.is_empty() {
            Stdio::null()
        } else {
            Stdio::piped()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let stdin = child.stdin.take();
    let stderr = child.stderr.take().expect("piped");
    let stdout = child.stdout.take().expect("piped");
    let writer = stdin.map(|mut pipe| thread::spawn(move || pipe.write_all(data.as_bytes())));
    let path = spool.join("stderr");
    let errors = thread::spawn(move || drain(stderr, &path));
    let out = drain(stdout, &spool.join("stdout"));
    let status = child.wait()?;
    let err = errors.join().expect("stderr reader");
    if let Some(writer) = writer
        && let Err(e) = writer.join().expect("stdin writer")
        && e.kind() != io::ErrorKind::BrokenPipe
    {
        return Err(e);
    }
    Ok((status, out?, err?))
}

// The length of `data` without a character cut off at its end.
const fn whole(data: &[u8]) -> usize {
    match std::str::from_utf8(data) {
        Err(e) if e.error_len().is_none() => e.valid_up_to(),
        _ => data.len(),
    }
}

struct Shown {
    text: String,
    head: u64,
    tail: Option<(u64, String)>,
}

// What one stream contributes inline. Read by position, cut at line ends
// where the window has one and never inside a character.
fn shown(h: &History, output: &str, name: &str, bytes: u64) -> Result<Shown> {
    if bytes <= INLINE {
        let data = h.read_output(output, name, 0..bytes)?;
        return Ok(Shown {
            text: String::from_utf8_lossy(&data).into_owned(),
            head: bytes,
            tail: None,
        });
    }
    let mut head = h.read_output(output, name, 0..HEAD)?;
    let cut = head
        .iter()
        .rposition(|b| *b == b'\n')
        .map_or_else(|| whole(&head), |i| i + 1);
    head.truncate(cut);
    let tail = h.read_output(output, name, bytes - TAIL..bytes)?;
    let skip = tail
        .iter()
        .position(|b| *b == b'\n')
        .filter(|i| i + 1 < tail.len())
        .map_or_else(
            || {
                tail.iter()
                    .take(3)
                    .take_while(|b| **b & 0xC0 == 0x80)
                    .count()
            },
            |i| i + 1,
        );
    Ok(Shown {
        text: String::from_utf8_lossy(&head).into_owned(),
        head: head.len() as u64,
        tail: Some((
            bytes - TAIL + skip as u64,
            String::from_utf8_lossy(&tail[skip..]).into_owned(),
        )),
    })
}

/// A stored result as the receipt shows it. Text recorded with the event
/// passes through, with the plain copy of each stream where one is kept. A
/// result kept as files gains bounded text read from them, the size of each
/// stream and the references that reach every byte.
pub fn expanded(h: &History, action: &str, stored: Value<'_>) -> Result<String> {
    let Some(output) = stored.text("output")? else {
        let mut item = String::from(raw(stored));
        let mut files = String::new();
        for name in touchstone_history::STREAMS {
            if let Some(path) = h.output_file(action, name)? {
                let _ = write!(
                    files,
                    "{}\"{name}\":{{\"bytes\":{},\"file\":{}}}",
                    if files.is_empty() { "" } else { "," },
                    h.output_len(action, name)?,
                    quote(&path.to_string_lossy())
                );
            }
        }
        if !files.is_empty() {
            item.pop();
            let _ = write!(item, ",\"output\":{{{files}}}}}");
        }
        return Ok(item);
    };
    file_item(h, stored, &output, true)
}

fn file_item(h: &History, stored: Value<'_>, output: &str, preview: bool) -> Result<String> {
    let mut item = String::from("{");
    for key in ["status", "exit", "filtered"] {
        if let Some(value) = stored.get(key) {
            let _ = write!(item, "\"{key}\":{},", raw(value));
        }
    }
    let mut streams = String::new();
    let mut tails = String::new();
    let mut note = String::new();
    for (name, size, text, tail) in [
        ("stdout", "bytes", "text", "tail"),
        ("stderr", "stderr_bytes", "stderr", "stderr_tail"),
    ] {
        let bytes = stored
            .get(size)
            .and_then(|v| raw(v).parse::<u64>().ok())
            .ok_or_else(|| bad("missing output size"))?;
        let _ = write!(
            streams,
            ",\"{name}\":{{\"ref\":\"{output}:{name}\",\"bytes\":{bytes}"
        );
        if !preview {
            streams.push('}');
            continue;
        }
        let part = shown(h, output, name, bytes)?;
        let _ = write!(item, "\"{text}\":{},", quote(&part.text));
        if let Some(path) = h.output_file(output, name)? {
            let _ = write!(streams, ",\"file\":{}", quote(&path.to_string_lossy()));
        }
        streams.push('}');
        if let Some((start, last)) = part.tail {
            let _ = write!(tails, ",\"{tail}\":{}", quote(&last));
            let _ = write!(
                note,
                "{name} is {bytes} bytes: {text} holds bytes 0..{} and {tail} holds bytes {start}..{bytes}, the other {} are not shown. ",
                part.head,
                start - part.head
            );
        }
    }
    let _ = write!(item, "\"output\":{{\"ref\":\"{output}\"{streams}}}{tails}");
    if !note.is_empty() {
        let _ = write!(
            note,
            "Nothing was discarded. Follow {output}:stdout:START..END (or stderr) for any byte range. In Shell, \\\"$TOUCHSTONE_TOOLS\\\" read {output}:stdout writes every byte to a pipe."
        );
        let _ = write!(item, ",\"note\":\"{note}\"");
    }
    item.push('}');
    Ok(item)
}

/// An output commit, a stream and an optional byte range.
type Passage<'a> = (&'a str, &'a str, Option<(u64, u64)>);

/// `COMMIT:stdout` or `COMMIT:stderr`, with an optional `:START..END`.
pub fn output_ref(reference: &str) -> Option<Passage<'_>> {
    let mut parts = reference.splitn(3, ':');
    let (commit, name) = (parts.next()?, parts.next()?);
    if commit.len() != 40
        || !commit.bytes().all(|b| b.is_ascii_hexdigit())
        || !touchstone_history::STREAMS.contains(&name)
    {
        return None;
    }
    let span = match parts.next() {
        Some(span) => {
            let (start, end) = span.split_once("..")?;
            Some((start.parse().ok()?, end.parse().ok()?))
        }
        None => None,
    };
    Some((commit, name, span))
}

fn span(h: &History, reference: &str) -> Result<(String, &'static str, u64, u64, u64)> {
    let (commit, name, span) = output_ref(reference).ok_or_else(|| {
        bad("expected COMMIT:stdout or COMMIT:stderr with an optional :START..END")
    })?;
    let name = if name == "stdout" { "stdout" } else { "stderr" };
    let total = h.output_len(commit, name)?;
    let (start, end) = span.unwrap_or((0, total));
    if start > end || end > total || (span.is_some() && start == end) {
        return Err(bad(&format!(
            "expected a nonempty byte range inside 0..{total}"
        )));
    }
    Ok((commit.into(), name, start, end, total))
}

/// Follow a byte range of recorded output. One answer carries at most
/// [`INLINE`] bytes, says how many there are and names the next range.
pub fn passage(h: &History, reference: &str) -> Result<String> {
    let (commit, name, start, end, total) = span(h, reference)?;
    let stop = end.min(start + INLINE);
    let mut data = h.read_output(&commit, name, start..stop)?;
    if stop < total {
        let keep = whole(&data);
        if keep > 0 {
            data.truncate(keep);
        }
    }
    let stop = start + data.len() as u64;
    let next = if stop < end {
        format!(",\"next\":\"{commit}:{name}:{stop}..{end}\"")
    } else {
        String::new()
    };
    Ok(format!(
        "{{\"ref\":{},\"title\":\"{name} bytes {start}..{stop} of {total}\",\"links\":[{{\"ref\":\"{commit}\",\"relation\":\"source\"}}],\"actions\":[],\"text\":{},\"bytes\":{total},\"range\":[{start},{stop}]{next}}}",
        quote(reference),
        quote(&String::from_utf8_lossy(&data))
    ))
}

/// Write a byte range of recorded output to stdout, exactly and unheld.
pub fn read_out(h: &History, reference: &str) -> Result<()> {
    let (commit, name, start, end, _) = span(h, reference)?;
    #[cfg(unix)]
    let mut out = {
        use std::os::fd::AsFd;
        File::from(io::stdout().as_fd().try_clone_to_owned()?)
    };
    #[cfg(not(unix))]
    let mut out = io::stdout().lock();
    match h.copy_output(&commit, name, start..end, &mut out) {
        // A reader that has seen enough may close the pipe.
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => Err(e),
        _ => Ok(()),
    }
}

pub fn receipt(h: &History, id: &str, event: &str, mode: Receipt) -> Result<String> {
    let found = h.find_event(&format!("tool-{id}"))?;
    let result = if let Some((_, body)) = &found {
        field(body, "Output: ").ok_or_else(|| bad("missing result"))?
    } else {
        r#"{"status":"unknown"}"#
    };
    let output = object(result)?;
    let status = quote(&output.need("status")?);
    let result_id = found.as_ref().map_or(id, |(rev, _)| rev);
    // Brief keeps both streams intact, falling back to the usual receipt
    // for failures, filters and files. RefsOnly names the streams instead.
    // Unknown and incomplete runs have no streams: keep their diagnostics.
    let compact = match mode {
        Receipt::Brief
            if output.get("status").is_some_and(|v| v.equals_str("done"))
                && output.get("filtered").is_some_and(|v| raw(v) == "false")
                && output.get("output").is_none()
                && output.get("text").is_some() =>
        {
            Some(Cow::Borrowed(result))
        }
        Receipt::RefsOnly => output
            .text("output")?
            .map(|commit| file_item(h, output, &commit, false).map(Cow::Owned))
            .transpose()?,
        _ => None,
    };
    if let Some(item) = compact {
        return Ok(format!(
            r#"{{"ref":"{id}","links":[],"result":"{result_id}","status":{status},"items":[{{"ref":"{result_id}","links":[],"actions":[],{}],"actions":[]}}"#,
            &item[1..]
        ));
    }
    let action = action(id, event)?;
    let items = result_items(h, result_id, id, output)?;
    let mut links = records::links(event);
    if let Some((id, _)) = &found {
        records::push_edge(&mut links, "result", id);
    }
    let complete = found
        .as_ref()
        .map_or_else(|| String::from("null"), |(rev, _)| quote(rev));
    Ok(format!(
        r#"{{"ref":"{id}","links":{links},"result":{complete},"status":{status},"items":{items},"actions":[{action}]}}"#
    ))
}

pub fn result_items(
    h: &History,
    result_id: &str,
    action: &str,
    stored: Value<'_>,
) -> Result<String> {
    // A filter may return a subset of the original JSON lines. Its rows are
    // the result, so take them from the whole stream however the streams
    // were stored. Text shown in part never stands in for them.
    if stored.get("filtered").is_some_and(|v| raw(v) == "true") {
        let whole = match stored.text("output")? {
            Some(output) => {
                let bytes = stored
                    .get("bytes")
                    .and_then(|v| raw(v).parse::<u64>().ok())
                    .ok_or_else(|| bad("missing output size"))?;
                String::from_utf8(h.read_output(&output, "stdout", 0..bytes)?).ok()
            }
            None => stored.text("text")?,
        };
        if let Some(text) = whole
            && !text.is_empty()
            && text
                .lines()
                .all(|s| object(s).is_ok_and(|v| v.get("ref").is_some()))
        {
            return Ok(format!("[{}]", text.lines().collect::<Vec<_>>().join(",")));
        }
    }
    // Leave all other output intact as text, including diagnostics,
    // whitespace and final LF, or as the bounded account of its files.
    let expanded = expanded(h, action, stored)?;
    let links = if result_id == action {
        String::from("[]")
    } else {
        format!(r#"[{{"relation":"result_of","ref":{}}}]"#, quote(action))
    };
    Ok(format!(
        "[{{\"ref\":\"{result_id}\",\"links\":{links},\"actions\":[],{}]",
        &expanded[1..]
    ))
}

pub fn action(id: &str, event: &str) -> Result<String> {
    let kind = field(event, "Run: ").ok_or_else(|| bad("no action offered"))?;
    if !matches!(kind, "command" | "prompt") {
        return Err(bad("unknown action kind"));
    }
    Ok(format!(
        r#"{{"ref":"retry:{id}","description":"Start a new attempt with a replacement {kind}","input":{{"type":"object","properties":{{"{kind}":{{"type":"string","minLength":1}}}},"required":["{kind}"],"additionalProperties":false}}}}"#
    ))
}

pub fn start_capture(command: &mut Command, data: &str) -> Result<Child> {
    command
        .env_remove("TS_PENDING_PROFILE")
        .env_remove("TS_PENDING_SYSTEM")
        .stdin(if data.is_empty() {
            Stdio::null()
        } else {
            Stdio::piped()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
}

pub fn capture(
    mut child: Child,
    data: String,
) -> Result<(std::process::ExitStatus, String, Result<String>)> {
    let stdin = child.stdin.take();
    let stderr = child.stderr.take().expect("piped");
    let stdout = child.stdout.take().expect("piped");
    let writer = stdin.map(|mut pipe| thread::spawn(move || pipe.write_all(data.as_bytes())));
    let errors = thread::spawn(move || read(stderr));
    let out = read(stdout);
    let status = child.wait()?;
    let err = errors.join().expect("stderr reader");
    if let Some(writer) = writer
        && let Err(e) = writer.join().expect("stdin writer")
        && e.kind() != std::io::ErrorKind::BrokenPipe
    {
        return Err(e);
    }
    Ok((status, out?, err))
}
