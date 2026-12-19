//! Shell, Agent, Bind and Follow share the same immutable receipts.
#![forbid(unsafe_code)]
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "One CLI invocation owns bounded JSON fields, process arguments and Git receipts"
)]
mod json;
mod pipe;
mod profile;
mod records;
mod run;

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
const LIMIT: usize = 1 << 20;
fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, msg)
}

fn read(mut stream: impl Read) -> Result<String> {
    let mut data = String::new();
    stream
        .by_ref()
        .take(LIMIT as u64 + 1)
        .read_to_string(&mut data)?;
    if data.len() > LIMIT {
        return Err(bad("input exceeds 1 MiB"));
    }
    Ok(data)
}

fn call(h: &History, tool: &str, args: Value<'_>, pipes: &[String]) -> Result<String> {
    let description = args.need("description")?;
    if description.len() > 512 || description.contains(char::is_control) {
        return Err(bad("use a short one-line description"));
    }
    let mut meta = format!(
        "Action: {description}\nTool: {tool}\nCall: {}\n",
        raw(args).replace(['\n', '\r'], " ")
    );
    for source in pipes {
        let _ = writeln!(meta, "Pipe: {source}");
    }
    match tool {
        "bind" => {
            args.check(&["description", "name", "refs"])?;
            let refs = pipe::selection(h, args.get("refs"), pipes, false)?;
            if let Some(name) = args.text("name")? {
                if name.trim().is_empty() || name.contains(char::is_control) || name.len() > 512 {
                    return Err(bad("expected a short one-line name"));
                }
                let _ = writeln!(meta, "Name: {name}");
            }
            let _ = writeln!(meta, "Members: {}", refs.join(" "));
            return records::bind(h, &meta, &refs);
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
                return run::again(h, id, input, &description);
            }
            let refs = pipe::selection(h, args.get("ref"), pipes, true)?;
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

fn main() -> ExitCode {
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
            eprintln!("ts: {err}");
            ExitCode::FAILURE
        }
    }
}
fn invoke() -> Result<String> {
    let mut args = env::args().skip(1);
    let tool = args.next().unwrap_or_default();
    if matches!(tool.as_str(), "" | "--help" | "-h") {
        return Ok(include_str!("usage.txt").into());
    }
    if tool == "--prompt" {
        return Ok(include_str!("system.md").into());
    }
    let root = PathBuf::from(
        env::var_os("TOUCHSTONE_HISTORY")
            .ok_or_else(|| bad("set TOUCHSTONE_HISTORY to a private conversation checkout"))?,
    );
    if tool == "init" {
        History::create(&root)?;
        return Ok(String::new());
    }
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
    let h = if root.join(".git").symlink_metadata()?.is_file() {
        History::linked(&root)?
    } else {
        History::open(&root)?
    };
    if tool == "--worker" {
        return run::worker(
            &h,
            &args.next().ok_or_else(|| bad("missing ID"))?,
            &args.next().ok_or_else(|| bad("missing task"))?,
        );
    }
    let arg = args.next().ok_or_else(|| bad("expected JSON arguments"))?;
    if args.next().is_some() || arg.len() > LIMIT {
        return Err(bad("expected one JSON argument object"));
    }
    pipe::dispatch(&h, &tool, json::parse(&arg)?, &input)
}
