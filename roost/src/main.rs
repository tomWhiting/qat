//! One local host, many independent agent conversations and terminal views.
mod bridge;
mod codex;
mod data;
mod host;
mod job;
mod json;
mod model;
mod timings;
mod transport;
mod ui;
mod voice;
mod wire;

use std::env;
use std::fs::DirBuilder;
use std::io::{self, Read, Write};
use std::os::unix::{
    fs::{DirBuilderExt, MetadataExt},
    net::UnixStream,
    process::CommandExt,
};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const HELP: &str = "roost    ·    a terminal for headless Codex threads

  roost                         start if needed and attach
  roost lyx AGENT [--headless|--gui|--web]  follow a local Lyx session
  roost gui [N] [--web|--url]  open the optional graphical client
  roost --voicecore [attach N]  VoiceCore speech and local dictation
  roost --voicecore-shared      VoiceCore speech and shared dictation
  roost --voicecore-private     require private VoiceCore dictation
  roost voice voices            list VoiceCore voices
  roost voice check [--shared]  check the service without microphone access
  roost voice verify [--shared] round-trip a fixed sentence without playback
  roost start | serve           background host | run in foreground
  roost attach [N]              join an existing host, optionally at slot N
  roost ask 'prompt'            start work headlessly and print the slot
  roost ask - | send N -        read a UTF-8 prompt from stdin
  roost timings [FILE]          summarise Ctrl-K recording (latest by default)
  roost capabilities            provider and supported operations
  roost events N [--once]       follow current state and item revisions as JSONL
  roost reply N 'deny 42'       respond to a pending request in slot N
  roost get N ITEM_ID [TURN_ID] read one message by identity
  roost export N                stream message records as JSONL
  roost search N TEXT           search history, or use - for JSONL stdin
  roost fork N [TURN_ID]        branch through an optional completed turn
  roost name N TITLE            label a slot in this workspace
  roost save | restore          save or reopen workspace IDs and labels
  roost before N TURN_ID        branch before a turn, leaving it out
  roost open THREAD_ID          attach to a live slot or resume and attach
  roost sessions [--all] [TITLE]  saved sessions and metadata as JSON
  roost recent [TITLE]          list or filter saved Codex threads here
  roost resume THREAD_ID        resume a saved Codex thread in a new slot
  roost list [--json] | show N  inspect activity or recent conversation
  roost send N 'message'        start a turn or steer the active turn
  roost catalog N               discover available skills and models
  roost skill N NAME [TEXT]     invoke a discovered skill
  roost model N ID              choose a model for subsequent turns
  roost queue N TEXT            send after the current turn
  roost dequeue N | unqueue N   resume or clear pending prompts
  roost interrupt N             interrupt only that turn
  roost stop [--force]          stop host, refusing busy sessions by default

  roost demo [60]               start an isolated simulator and attach
  roost --demo start [60]       headless simulation, no Codex calls
  roost --demo list | ...       same commands on the simulator

  ^P switch   ^G waiting   ^N new   ^D detach   ^C interrupt   ^O newline   F1 help
  One host per working directory. ROOST_CODEX overrides codex-channels.";

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "one local socket path and process UID at startup"
)]
fn socket(demo: bool) -> io::Result<PathBuf> {
    let dir = Path::new(".roost");
    match DirBuilder::new().mode(0o700).create(dir) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    let m = dir.symlink_metadata()?;
    let uid = Command::new("/usr/bin/id").arg("-u").output()?;
    if !m.is_dir()
        || m.mode() & 0o077 != 0
        || String::from_utf8_lossy(&uid.stdout).trim() != m.uid().to_string()
    {
        return Err(io::Error::other(
            "expected a private .roost directory owned by this user",
        ));
    }
    Ok(dir.join(if demo { "demo.sock" } else { "host.sock" }))
}

fn start(path: &Path, demo: bool, count: &str) -> io::Result<UnixStream> {
    if let Ok(s) = UnixStream::connect(path) {
        return Ok(s);
    }
    // Serialise cold starts. Concurrent submissions should wait for the
    // first handshake, never start a dozen competing app servers.
    let guard = std::fs::File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path.with_extension("start"))?;
    guard.lock()?;
    if let Ok(s) = UnixStream::connect(path) {
        return Ok(s);
    }
    let mut cmd = Command::new(env::current_exe()?);
    if demo {
        cmd.arg("--demo");
    }
    let mut child = cmd
        .args(["serve", count])
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let until = Instant::now() + Duration::from_secs(8);
    loop {
        if let Ok(s) = UnixStream::connect(path) {
            return Ok(s);
        }
        if child.try_wait()?.is_some() {
            return Err(io::Error::other(
                "host could not start. Run serve in the foreground for diagnostics",
            ));
        }
        if Instant::now() > until {
            return Err(io::Error::other(
                "host still starting. Try attach or check serve",
            ));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
#[expect(
    clippy::disallowed_types,
    reason = "one OS-bounded argument list per CLI invocation"
)]
fn main() -> io::Result<()> {
    let mut args = env::args().skip(1).peekable();
    let voice = args
        .next_if(|s| voice::Voice::from_flag(s).is_some())
        .and_then(|s| voice::Voice::from_flag(&s))
        .unwrap_or_default();
    let demo = args.next_if(|s| s == "--demo").is_some();
    let op = args.next().unwrap_or_default();
    if matches!(op.as_str(), "help" | "--help" | "-h") {
        println!("{HELP}");
        return Ok(());
    }
    let demo = demo || op == "demo";
    if op == "search" && args.peek().is_some_and(|x| x == "-") {
        args.next();
        return data::run(None, 0, &op, &args.collect::<Vec<_>>().join(" "));
    }
    if op == "voice" {
        return voice::inspect(args);
    }
    if op == "timings" {
        if args.len() > 1 {
            return Err(io::Error::other("expected timings [FILE]"));
        }
        return timings::run(args.next());
    }
    if op == "lyx" {
        if demo || args.len() == 0 {
            return Err(io::Error::other(
                "expected lyx AGENT [--headless|--gui|--web]",
            ));
        }
        let adapter = env::current_exe()?
            .canonicalize()?
            .with_file_name("roost-lyx");
        if !adapter.is_file() {
            return Err(io::Error::other(
                "build the optional roost-plugins package alongside roost",
            ));
        }
        return Err(Command::new(adapter).args(args).exec());
    }
    if op == "gui" {
        // GUI assets live beside the executable. No browser or audio
        // dependencies enter the headless host or the terminal.
        let exe = env::current_exe()?.canonicalize()?;
        let bridge = exe.with_file_name("roost-gui").join("bridge.mjs");
        if !bridge.is_file() {
            return Err(io::Error::other(
                "Build the optional renderer with gui/build",
            ));
        }
        let mut cmd = Command::new("node");
        cmd.arg(bridge).arg(exe);
        if demo {
            cmd.arg("--demo");
        }
        return Err(cmd.args(args).exec());
    }
    let path = socket(demo)?;
    let count = if demo && matches!(op.as_str(), "start" | "serve" | "demo") {
        args.next().unwrap_or_else(|| "60".into())
    } else {
        if demo { "60".into() } else { "0".into() }
    };
    if op == "serve" {
        return host::serve(
            &path,
            if demo {
                count
                    .parse::<usize>()
                    .ok()
                    .filter(|n| (1..=128).contains(n))
                    .ok_or_else(|| io::Error::other("demo size 1 to 128"))?
            } else {
                0
            },
        );
    }
    if !matches!(
        op.as_str(),
        "" | "demo"
            | "start"
            | "attach"
            | "ask"
            | "sessions"
            | "observe"
            | "open"
            | "recent"
            | "resume"
            | "list"
            | "catalog"
            | "model"
            | "skill"
            | "queue"
            | "dequeue"
            | "unqueue"
            | "events"
            | "reply"
            | "show"
            | "capabilities"
            | "export"
            | "search"
            | "get"
            | "hits"
            | "before"
            | "fork"
            | "name"
            | "save"
            | "restore"
            | "send"
            | "interrupt"
            | "stop"
    ) {
        return Err(io::Error::other(HELP));
    }
    if op == "observe" && (demo || env::var_os("ROOST_PROVIDER").is_none()) {
        return Err(io::Error::other("use a read-only provider launcher"));
    }
    let mut conn = if matches!(
        op.as_str(),
        "" | "demo"
            | "start"
            | "ask"
            | "open"
            | "observe"
            | "sessions"
            | "recent"
            | "resume"
            | "restore"
    ) {
        start(&path, demo, &count)?
    } else {
        UnixStream::connect(&path)
            .map_err(|_| io::Error::other("no host in this directory. Run start first"))?
    };
    conn.set_read_timeout(Some(Duration::from_secs(10)))?;
    conn.set_write_timeout(Some(Duration::from_secs(5)))?;
    if op == "open" {
        let id = args
            .next()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| io::Error::other("Expected open THREAD_ID"))?;
        if args.next().is_some() {
            return Err(io::Error::other("Expected one thread ID"));
        }
        let n = wire::request(&mut conn, "open", 0, &id)?
            .parse()
            .map_err(|_| io::Error::other("Invalid slot"))?;
        return ui::attach(conn, Some(n), demo, voice);
    }
    if matches!(op.as_str(), "" | "demo" | "attach") {
        let slot = args
            .next()
            .map(|s| {
                s.parse::<usize>()
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or_else(|| io::Error::other("expected a slot number"))
            })
            .transpose()?;
        return ui::attach(conn, slot, demo, voice);
    }
    let mut rest = args.collect::<Vec<_>>();
    let slot = if matches!(
        op.as_str(),
        "send"
            | "catalog"
            | "model"
            | "skill"
            | "queue"
            | "dequeue"
            | "unqueue"
            | "events"
            | "reply"
            | "show"
            | "interrupt"
            | "export"
            | "search"
            | "get"
            | "hits"
            | "before"
            | "fork"
            | "name"
    ) {
        if rest.is_empty() {
            return Err(io::Error::other("missing slot"));
        }
        rest.remove(0)
            .parse::<usize>()
            .map_err(|_| io::Error::other("invalid slot"))?
    } else {
        0
    };
    let mut body = if op == "sessions" {
        // The picker supplies scope, continuation and query in one argument.
        if rest.len() == 1 && (rest[0].starts_with("all\t") || rest[0].starts_with("here\t")) {
            rest.remove(0)
        } else {
            let mut s = if rest.first().is_some_and(|s| s == "--all") {
                rest.remove(0);
                String::from("all\t\t")
            } else {
                String::from("here\t\t")
            };
            s.push_str(&rest.join(" "));
            s
        }
    } else if op == "get" {
        if !(1..=2).contains(&rest.len()) || rest[0].is_empty() {
            return Err(io::Error::other("expected get SLOT ITEM_ID [TURN_ID]"));
        }
        rest.join("\0")
    } else {
        rest.join(" ")
    };
    if matches!(op.as_str(), "send" | "ask" | "queue") && body == "-" {
        body.clear();
        io::stdin()
            .lock()
            .take((model::PROMPT + 1) as u64)
            .read_to_string(&mut body)?;
    }
    if body.len() > model::PROMPT {
        return Err(io::Error::other("prompt exceeds 128 KiB"));
    }
    if matches!(op.as_str(), "export" | "search" | "hits" | "get") {
        return data::run(Some(conn), slot, &op, &body);
    }
    if op == "events" {
        if !matches!(body.as_str(), "" | "--once") {
            return Err(io::Error::other("expected events SLOT [--once]"));
        }
        return data::events(conn, slot, body == "--once");
    }
    let reply = wire::request(
        &mut conn,
        if op == "reply" { "answer" } else { &op },
        slot,
        &body,
    )?;
    let mut out = io::stdout().lock();
    writeln!(out, "{}", wire::safe(&reply))
}
