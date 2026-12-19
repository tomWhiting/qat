//! Dispatch only at explicit calls. A missing completion stays unknown.
use super::{Fields, History, Result, Value, bad, field, object, quote, raw, read, records, save};
use std::fmt::Write as _;
use std::{
    env,
    io::Write,
    process::{Command, Stdio},
    thread,
};

pub fn start(
    h: &History,
    tool: &str,
    args: Value<'_>,
    pipes: &[String],
    mut meta: String,
) -> Result<String> {
    let agent = tool == "agent";
    let task = if agent {
        args.check(&["description", "prompt", "anchor", "profile"])?;
        let launcher = super::provider::name()?;
        let origin = match args.text("anchor")? {
            Some(id) => id,
            None if pipes.len() == 1 => pipes[0].clone(),
            None => h.tip(h.branch())?,
        };
        h.description(&origin)?;
        let _ = writeln!(meta, "Agent: {}\nOrigin: {origin}", quote(&launcher));
        args.need("prompt")?
    } else {
        args.check(&["description", "command", "background"])?;
        args.need("command")?
    };
    let background = match args.get("background").map(raw) {
        Some("true") => true,
        Some("false") | None => agent,
        _ => return Err(bad("background must be boolean")),
    };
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
        let mut child = Command::new(env::current_exe()?);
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
    records::inspect(h, &id)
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
    for name in ["anchor", "profile"] {
        if let Some(v) = original.text(name)? {
            let _ = write!(args, ",\"{name}\":{}", quote(&v));
        }
    }
    args.push('}');
    let tool = if kind == "command" { "shell" } else { "agent" };
    let pipes = prior
        .lines()
        .filter_map(|l| l.strip_prefix("Pipe: "))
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
    let result = match execute(h, id, &event, task) {
        Ok(result) => result,
        Err(error) => format!(
            "{{\"status\":\"incomplete\",\"error\":{}}}",
            quote(&error.to_string())
        ),
    };
    save(
        h,
        &format!("Observation: {key}\nResult: {id}\nOutput: {result}"),
    )
    .map_err(|e| bad(&format!("cannot record outcome for {id}: {e}")))?;
    Ok(String::new())
}

pub fn selection(h: &History, event: &str) -> Result<String> {
    let mut data = String::new();
    for source in event.lines().filter_map(|l| l.strip_prefix("Input: ")) {
        let receipt = records::inspect(h, source)?;
        for item in records::items(&receipt)?.children() {
            data.push_str(raw(item.value));
            data.push('\n');
        }
    }
    Ok(data)
}

fn execute(h: &History, id: &str, event: &str, task: &str) -> Result<String> {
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
        let cmd = super::agent::assignment(
            &linked,
            id,
            task,
            name.as_deref(),
            field(event, "Input: ").is_some(),
        )?;
        history = Some(linked);
        cmd
    } else {
        let mut cmd = Command::new("bash");
        cmd.env("TOUCHSTONE_HISTORY", h.root())
            .env("TOUCHSTONE_TOOLS", env::current_exe()?)
            .args(["-c", task]);
        (cmd, String::new())
    };
    let data = selection(h, event)?;
    // Only unchanged source rows may retain their identity through a filter.
    let input = data.lines().collect::<std::collections::HashSet<_>>();
    stdin.push_str(&data);
    let (status, out, err) = capture(&mut command, stdin)?;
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
    Ok(output)
}

pub fn receipt(h: &History, id: &str, event: &str) -> Result<String> {
    let action = action(id, event)?;
    let found = h.find_event(&format!("tool-{id}"))?;
    let result = if let Some((_, body)) = &found {
        field(body, "Output: ").ok_or_else(|| bad("missing result"))?
    } else {
        r#"{"status":"unknown"}"#
    };
    let output = object(result)?;
    let status = quote(&output.need("status")?);
    let result_id = found.as_ref().map_or(id, |(rev, _)| rev);
    let items = result_items(result_id, id, output)?;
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

pub fn result_items(result_id: &str, action: &str, output: Value<'_>) -> Result<String> {
    let text = output.text("text")?.unwrap_or_default();
    // A filter may return a subset of the original JSON lines. Leave all other
    // output intact as text, including diagnostics, whitespace and final LF.
    Ok(
        if output.get("filtered").is_some_and(|v| raw(v) == "true")
            && !text.is_empty()
            && text
                .lines()
                .all(|s| object(s).is_ok_and(|v| v.get("ref").is_some()))
        {
            format!("[{}]", text.lines().collect::<Vec<_>>().join(","))
        } else {
            let links = if result_id == action {
                String::from("[]")
            } else {
                format!(r#"[{{"relation":"result_of","ref":{}}}]"#, quote(action))
            };
            format!(
                "[{{\"ref\":\"{result_id}\",\"links\":{links},\"actions\":[],{}]",
                &raw(output)[1..]
            )
        },
    )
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

pub fn capture(
    command: &mut Command,
    data: String,
) -> Result<(std::process::ExitStatus, String, Result<String>)> {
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
