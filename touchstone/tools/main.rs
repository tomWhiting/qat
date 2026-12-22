//! Shell, Agent, Bind and Follow share the same immutable receipts.
#![forbid(unsafe_code)]
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "One CLI invocation owns JSON fields, process arguments and Git receipts"
)]
mod agent;
mod answers;
mod cli;
mod extensions;
mod groups;
mod jobs;
mod json;
mod pipe;
mod profile;
mod provider;
mod records;
mod references;
mod run;
mod stdio;
mod tap;

use json::{Fields, object, quote, raw};
use lodestone_json::Value;
use records::{field, save};
use std::fmt::Write as _;
use std::{
    env,
    io::{self, IsTerminal, Read},
    path::PathBuf,
    process::ExitCode,
};
use touchstone_history::History;

type Result<T> = io::Result<T>;

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, msg)
}

fn read(mut stream: impl Read) -> Result<String> {
    // A command may print anything. Keep the readable text around stray bytes.
    let mut data = Vec::new();
    stream.read_to_end(&mut data)?;
    Ok(String::from_utf8_lossy(&data).into_owned())
}

fn flag(args: Value<'_>, name: &str) -> Result<bool> {
    match args.get(name).map(raw) {
        Some("true") => Ok(true),
        Some("false") | None => Ok(false),
        _ => Err(bad(&format!("{name} must be boolean"))),
    }
}

fn call(
    h: &History,
    tool: &str,
    args: Value<'_>,
    pipes: &[String],
    origin: &str,
) -> Result<String> {
    let description = args.need("description")?;
    if description.contains(char::is_control) {
        return Err(bad("use a short one-line description"));
    }
    let mut meta = format!(
        "Action: {description}\nTool: {tool}\nCall: {}\n{origin}",
        raw(args).replace(['\n', '\r'], " ")
    );
    for source in pipes {
        let _ = writeln!(meta, "Pipe: {source}");
    }
    match tool {
        "bind" => {
            args.check(&["description", "name", "refs", "brief"])?;
            let refs = pipe::selection(h, args.get("refs"), pipes, false)?;
            if let Some(name) = args.text("name")? {
                if name.trim().is_empty() || name.contains(char::is_control) {
                    return Err(bad("expected a short one-line name"));
                }
                let _ = writeln!(meta, "Name: {name}");
            }
            let _ = writeln!(meta, "Members: {}", refs.join(" "));
            return records::bind(h, &meta, &refs, flag(args, "brief")?);
        }
        "follow" => {
            args.check(&["description", "ref", "input"])?;
            if let Some(input) = args.get("input") {
                if !pipes.is_empty() {
                    return Err(bad("explicit action ref required without piped input"));
                }
                let action = args.need("ref")?;
                let id = action
                    .strip_prefix("retry:")
                    .ok_or_else(|| bad("expected an advertised action ref"))?;
                return run::again(h, id, input, &description, origin);
            }
            let mut refs = pipe::selection(h, args.get("ref"), pipes, true)?;
            // Keep the selector in the call, but pin targets to the actual messages.
            for id in &mut refs {
                if let Some(job) = id.strip_prefix("answer:") {
                    *id = answers::resolve(h, job)?;
                }
            }
            let rows = records::follow(h, &refs)?;
            for id in refs {
                let _ = writeln!(meta, "Target: {id}");
            }
            let _ = writeln!(meta, "Items: {rows}");
        }
        "shell" | "agent" => return run::start(h, tool, args, pipes, meta),
        _ => return Err(bad("expected shell, agent, bind or follow")),
    }
    records::inspect(h, &save(h, &meta)?)
}

/// The same worker serves both the Longhand CLI and existing ts launchers.
pub fn main() -> ExitCode {
    match invoke() {
        Ok(output) => {
            if !output.is_empty() {
                println!("{output}");
            }
            if output.starts_with('[')
                && json::parse(&output)
                    .is_ok_and(|v| v.children().any(|c| c.value.get("error").is_some()))
            {
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("longhand: {err}");
            ExitCode::FAILURE
        }
    }
}
fn open(root: &std::path::Path) -> Result<History> {
    if root.join(".git").symlink_metadata()?.is_file() {
        History::linked(root)
    } else {
        History::open(root)
    }
}
fn history() -> Result<History> {
    let path = env::var_os("TOUCHSTONE_HISTORY").ok_or_else(|| bad("missing session history"))?;
    open(std::path::Path::new(&path))
}

fn invoke() -> Result<String> {
    let mut args = env::args().skip(1);
    let tool = args.next().unwrap_or_default();
    // A test command must never fall through to a real transport, even
    // when the caller launches the wrong build of ts.
    #[cfg(not(feature = "responses-fixture"))]
    if env::var_os("TOUCHSTONE_RESPONSES_FIXTURE").is_some() {
        return Err(bad("Responses fixture requires a pipe-only test build"));
    }
    #[cfg(feature = "responses-fixture")]
    if tool == "--check-responses-fixture" {
        return Ok("pipe-only".into());
    }
    if matches!(tool.as_str(), "" | "--help" | "-h") {
        return Ok(include_str!("usage.txt").into());
    }
    if tool == "ext" {
        // Extension arguments may be arbitrary Unix filenames, not text.
        return extensions::run(env::args_os().skip(2));
    }
    #[cfg(target_os = "macos")]
    if tool == "login" {
        if args.next().is_some() {
            return Err(bad("Usage: longhand login"));
        }
        return provider::login();
    }
    if tool == "--infer" {
        let size = args.next().unwrap_or_default();
        let len = args.next();
        let persistent = len.is_some();
        match provider::infer(&size, len.as_deref()) {
            Ok(answer) if !persistent => print!("{answer}"),
            Err(e) if persistent => println!(
                r#"{{"error":{},"rejected":{}}}"#,
                quote(&e.to_string()),
                e.kind() == io::ErrorKind::ConnectionRefused
            ),
            Err(e) => return Err(e),
            _ => (),
        }
        return Ok(String::new());
    }
    if tool == "--mcp" {
        provider::serve()?;
        return Ok(String::new());
    }
    if tool == "--stdio" {
        stdio::serve()?;
        return Ok(String::new());
    }
    if tool == "--prompt" && env::var_os("TOUCHSTONE_HISTORY").is_none() {
        return profile::system();
    }
    if tool == "init" && env::var_os("TOUCHSTONE_HISTORY").is_none() {
        return Ok(touchstone_history::begin()?.root().display().to_string());
    }
    let root = PathBuf::from(
        env::var_os("TOUCHSTONE_HISTORY")
            .ok_or_else(|| bad("select a session with TOUCHSTONE_HISTORY or run longhand init"))?,
    );
    if tool == "init" {
        History::create(&root)?;
        return Ok(String::new());
    }
    let h = open(&root)?;
    if tool == "--prompt" {
        return profile::session(&h, false);
    }
    if tool == "tap" {
        return tap::capture(&h, args);
    }
    // Recorded output goes to the pipe as bytes. Reading dispatches nothing.
    if tool == "read" {
        let (Some(reference), None) = (args.next(), args.next()) else {
            return Err(bad("usage: longhand read COMMIT:STREAM[:START..END]"));
        };
        run::read_out(&h, &reference)?;
        return Ok(String::new());
    }
    let mut args = args.peekable();
    // Preserve the JSON bind and its receipt pipeline alongside the plain CLI.
    if tool == "members"
        || (tool == "bind"
            && !args
                .peek()
                .is_some_and(|arg| arg.trim_start().starts_with(['{', '['])))
    {
        // Join publication before selecting the branch tip for --last.
        drop(records::lock(&h)?);
        return groups::run(&h, &tool, args);
    }
    if matches!(
        tool.as_str(),
        "text" | "passage" | "show" | "ps" | "answer" | "find-comments" | "older-comments"
    ) || (tool == "agent" && args.peek().is_some_and(|s| s.starts_with('-')))
    {
        return cli::run(&h, &tool, args);
    }
    dispatch_json(&h, &tool, args)
}

fn dispatch_json(
    h: &History,
    tool: &str,
    mut args: impl Iterator<Item = String>,
) -> Result<String> {
    let input = if io::stdin().is_terminal() {
        String::new()
    } else {
        read(io::stdin())?
    };
    // A failed upstream process must not turn a pipeline into a fresh dispatch.
    #[cfg(unix)]
    if input.is_empty() {
        use std::os::{fd::AsFd, unix::fs::FileTypeExt};
        let fd = io::stdin().as_fd().try_clone_to_owned()?;
        if std::fs::File::from(fd).metadata()?.file_type().is_fifo() {
            return Err(bad("empty input pipe"));
        }
    }
    if tool == "--worker" {
        return run::worker(h, &args.next().ok_or_else(|| bad("missing ID"))?, &input);
    }
    // Join any pending prompt publication before choosing a branch origin
    // or looking up messages. Never hold the lock across tool execution.
    drop(records::lock(h)?);
    let arg = args.next().ok_or_else(|| bad("expected JSON arguments"))?;
    if args.next().is_some() {
        return Err(bad("expected one JSON argument object"));
    }
    pipe::dispatch(h, tool, json::parse(&arg)?, &input)
}
