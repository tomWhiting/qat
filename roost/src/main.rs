//! Compose a local host or attach a client to an existing one.
use roost_client::{device, endpoint, history, launch, protocol};
use roost_core::{json, model, wire};
use roost_daemon as host;
use roost_terminal::{attach, timings, voice};
use std::env;
use std::io::{self, Read, Write};
use std::os::unix::process::CommandExt;
use std::process::Command;

const HELP: &str = "roost    ·    a terminal for headless agent sessions

  roost                         rejoin here or choose a new or saved session
  roost longhand|codex|claude open or rejoin that provider here
  roost login                  sign in for direct Responses on macOS
  roost lyx AGENT [--headless|--gui|--web]  follow a local Lyx session
  roost gui [N] [--web|--url]  open the optional graphical client
  roost --voicecore [attach N]  VoiceCore speech and local dictation
  roost --voicecore-shared      VoiceCore speech and shared dictation
  roost --voicecore-private     require private VoiceCore dictation
  roost voice voices            list VoiceCore voices
  roost voice mic-check         check the configured input without recording
  roost voice check [--shared]  check the service without microphone access
  roost voice verify [--shared] round-trip a fixed sentence without playback
  roost start [--json] | serve  background host | run in foreground
  roost attach [N]              join an existing host, optionally at slot N
  roost ask 'prompt'            start work headlessly and print the slot
  roost ask - | send N -        read a UTF-8 prompt from stdin
  roost timings [FILE]          summarise Ctrl-K recording (latest by default)
  roost protocol codex|claude [TEXT]  inspect compiled bindings offline (JSONL)
  roost call N METHOD [JSON|-]  native call on slot N, or 0 for Codex host
  roost capabilities            provider and supported operations
  roost longhand N [ACTION]   keep, open or list Touchstones in Longhand
  roost events N [--once]       follow current state and item revisions as JSONL
  roost events N --roster       follow slot summaries without transcript bodies
  roost reply N 'deny 42'       respond to a pending request in slot N
  roost reply N -               read one numbered response from stdin
  roost get N ITEM_ID [TURN_ID] read one message by identity
  roost export N                stream message records as JSONL
  roost search N TEXT           search history, or use - for JSONL stdin
  roost fork N [TURN_ID]        branch through an optional completed turn
  roost name N TITLE            label a slot in this workspace
  roost save | restore          save or reopen workspace IDs and labels
  roost before N TURN_ID        branch before a turn, leaving it out
  roost open THREAD_ID          attach to a live slot or resume and attach
  roost device                  list live project hosts and slots as JSON
  roost --provider claude|codex|longhand COMMAND   target a provider in this directory
  roost --provider longhand   use /model to switch Codex or Claude
  roost browse [longhand|codex|claude]   browse saved sessions, Ctrl-P for live slots
  roost sessions [--all] [--cursor TOKEN] [TITLE]  one saved page as JSON
  roost recent [TITLE]          list or filter saved sessions here
  roost resume THREAD_ID        resume a saved session in a new slot
  roost list [--json] | show N  inspect activity or recent conversation
  roost send N 'message'        start a turn or steer the active turn
  roost new                     create an empty slot and print its number
  roost tasks N                 list current and recent provider tasks
  roost catalog N               discover available skills and models
  roost skill N NAME [TEXT]     invoke a discovered skill
  roost model N ID [LEVEL]      choose a model for subsequent turns
  roost settings N              confirmed and staged conversation settings
  roost effort N LEVEL          set reasoning effort, or default
  roost permission N ID         change the approval mode from catalog N
  roost queue N TEXT            send after the current turn
  roost dequeue N | unqueue N   resume or clear pending prompts
  roost interrupt N             interrupt only that turn
  roost stop [--force]          stop host, refusing busy sessions by default

  roost demo [60]               start an isolated simulator and attach
  roost --demo start [60]       headless simulation, no Codex calls
  roost --demo list | ...       same commands on the simulator

  ^P switch   ^G waiting   ^N new   ^D detach   ^C interrupt   ^O newline   F1 help
  One device daemon with independent project and provider runtimes. ROOST_CODEX overrides cdx.";

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one OS-bounded argument list per CLI invocation"
)]
fn main() -> io::Result<()> {
    // Canonicalise only command/provider slots. Never rewrite a prompt, ID or path.
    fn canonical(mut name: String) -> String {
        if name == "longhand" {
            name.replace_range(.., "touchstone");
        }
        name
    }
    let mut args = env::args().skip(1).peekable();
    let voice = args
        .next_if(|s| voice::Voice::from_flag(s).is_some())
        .and_then(|s| voice::Voice::from_flag(&s));
    let demo = args.next_if(|s| s == "--demo").is_some();
    let mut selected = None;
    let mut lane = None;
    let mut pin = None;
    if args.next_if(|s| s == "--provider").is_some() {
        selected = Some(
            args.next()
                .map(canonical)
                .filter(|s| !demo && launch::builtin(s).is_some())
                .ok_or_else(|| io::Error::other("expected --provider codex, claude or longhand"))?,
        );
    } else if !demo
        && args.len() == 1
        && args
            .peek()
            .is_some_and(|s| s == "longhand" || launch::builtin(s).is_some())
    {
        // A name alone opens the client. "touchstone SLOT ..." is a reference command.
        selected = args.next().map(canonical);
    } else if args.next_if(|s| s == "--lane").is_some() {
        lane = Some(endpoint::lane(&args.next().unwrap_or_default())?);
    } else if args.next_if(|s| s == "--pin").is_some() {
        pin = Some(endpoint::Endpoint {
            cwd: env::current_dir()?,
            lane: endpoint::lane(&args.next().unwrap_or_default())?,
            stamp: args.next().unwrap_or_default(),
        });
    }
    let op = args.next().unwrap_or_default();
    // The numbered shorthand must not choose a Codex host with the same slot.
    if op == "longhand" && selected.is_none() && lane.is_none() && pin.is_none() && !demo {
        selected = Some("touchstone".into());
    }
    let op = canonical(op);
    // Login is explicit and never creates a project, host or session.
    if op == "login" {
        if demo || lane.is_some() || pin.is_some() || selected.is_some() || args.len() != 0 {
            return Err(io::Error::other("expected roost login"));
        }
        if !cfg!(target_os = "macos") {
            return Err(io::Error::other("Responses requires macOS"));
        }
        return Err(Command::new(launch::touchstone()?).arg("login").exec());
    }
    if op == "__device-daemon"
        && !demo
        && args.len() == 0
        && lane.is_none()
        && selected.is_none()
        && pin.is_none()
    {
        device::check_root()?;
        return host::supervise(device::project, device::register_runtime);
    }
    if op == "device" && !demo && args.len() == 0 {
        println!("{}", device::list()?);
        return Ok(());
    }
    if lane.is_some() && op != "serve" {
        return Err(io::Error::other("internal host flag"));
    }
    if (selected.is_some() || pin.is_some())
        && matches!(
            op.as_str(),
            "serve" | "gui" | "lyx" | "demo" | "route" | "observe"
        )
    {
        return Err(io::Error::other("unexpected provider flag"));
    }
    if matches!(op.as_str(), "help" | "--help" | "-h") {
        println!("{HELP}");
        return Ok(());
    }
    let demo = demo || op == "demo";
    if op == "search" && args.peek().is_some_and(|x| x == "-") {
        args.next();
        return history::run(None, 0, &op, &args.collect::<Vec<_>>().join(" "));
    }
    if op == "protocol" {
        return protocol::list(&args.collect::<Vec<_>>());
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
    if op == "explore"
        && let Some(endpoint) = pin.as_ref()
        && args.len() == 1
    {
        println!(
            "{}",
            roost_client::explorer::snapshot(endpoint, &args.next().unwrap())?
        );
        return Ok(());
    }
    let start_json = op == "start" && args.next_if(|s| s == "--json").is_some();
    if start_json && args.len() != 0 {
        return Err(io::Error::other("expected start --json"));
    }
    if op.is_empty()
        && !demo
        && selected.is_none()
        && pin.is_none()
        && env::var_os("ROOST_PROVIDER").is_none()
    {
        return roost_terminal::welcome(voice.unwrap_or_else(voice::Voice::configured));
    }
    let mut path = launch::socket(demo)?;
    if let Some(lane) = lane {
        path.set_file_name(lane);
    }
    let count = if demo && !start_json && matches!(op.as_str(), "start" | "serve" | "demo") {
        args.next().unwrap_or_else(|| "60".into())
    } else {
        if demo { "60".into() } else { "0".into() }
    };
    if op == "serve" {
        if !demo && lane.is_some() && args.peek().is_some_and(|s| s == "touchstone") {
            let (cmd, identity) = launch::local_touchstone()?;
            let spec = host::Launch {
                cmd,
                identity,
                external: true,
            };
            let address = env::current_dir()?.join(&path);
            return host::serve_with(&path, 0, Some(spec), |key| {
                device::register_runtime(&address, key).ok()
            });
        }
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
            |key| device::register(&path, key).ok(),
        );
    }
    if !matches!(
        op.as_str(),
        "" | "demo"
            | "start"
            | "attach"
            | "ask"
            | "new"
            | "browse"
            | "route"
            | "sessions"
            | "observe"
            | "open"
            | "recent"
            | "resume"
            | "list"
            | "call"
            | "catalog"
            | "model"
            | "touchstone"
            | "tasks"
            | "settings"
            | "effort"
            | "permission"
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
    if op == "new" && args.len() != 0 {
        return Err(io::Error::other("new takes no arguments"));
    }
    let requested = if matches!(op.as_str(), "browse" | "route") {
        let provider = args.next().map(canonical);
        if args.len() != 0
            || demo
            || (op == "route" && provider.is_none())
            || (selected.is_some() && provider.is_some())
            || provider
                .as_deref()
                .is_some_and(|name| launch::builtin(name).is_none())
        {
            return Err(io::Error::other("expected codex, claude or longhand"));
        }
        provider.or(selected)
    } else {
        selected
    };
    let (path, mut conn) = launch::connect(path, &op, &count, demo, requested.as_deref(), pin)?;
    if start_json {
        println!("{}", device::started(&path, &mut conn)?);
        return Ok(());
    }
    if op == "route" {
        println!("{}", device::describe(&path, &mut conn)?);
        return Ok(());
    }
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
        return attach(
            endpoint::Endpoint::local(&path)?,
            conn,
            Some(n),
            demo,
            voice.unwrap_or_else(voice::Voice::configured),
            false,
        );
    }
    if matches!(op.as_str(), "" | "demo" | "attach" | "browse") {
        let slot = args
            .next()
            .map(|s| {
                s.parse::<usize>()
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or_else(|| io::Error::other("expected a slot number"))
            })
            .transpose()?;
        return attach(
            endpoint::Endpoint::local(&path)?,
            conn,
            slot,
            demo,
            voice.unwrap_or_else(voice::Voice::configured),
            op == "browse",
        );
    }
    let mut rest = args.collect::<Vec<_>>();
    let slot = if matches!(
        op.as_str(),
        "send"
            | "call"
            | "catalog"
            | "model"
            | "settings"
            | "touchstone"
            | "tasks"
            | "effort"
            | "permission"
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
    if op == "call" {
        return protocol::call(&mut conn, slot, &rest);
    }
    let mut body = if op == "sessions" {
        // The picker supplies scope, continuation and query in one argument.
        if rest.len() == 1 && (rest[0].starts_with("all\t") || rest[0].starts_with("here\t")) {
            rest.remove(0)
        } else {
            let scope = if rest.first().is_some_and(|s| s == "--all") {
                rest.remove(0);
                "all"
            } else {
                "here"
            };
            let cursor = if rest.first().is_some_and(|s| s == "--cursor") {
                rest.remove(0);
                if rest.is_empty() || rest[0].chars().any(char::is_control) {
                    return Err(io::Error::other("expected --cursor TOKEN"));
                }
                rest.remove(0)
            } else {
                String::new()
            };
            format!("{scope}\t{cursor}\t{}", rest.join(" "))
        }
    } else if op == "get" {
        if !(1..=2).contains(&rest.len()) || rest[0].is_empty() {
            return Err(io::Error::other("expected get SLOT ITEM_ID [TURN_ID]"));
        }
        rest.join("\0")
    } else {
        rest.join(" ")
    };
    if op == "touchstone" {
        conn.set_read_timeout(Some(std::time::Duration::from_secs(150)))?;
    }
    if op == "reply" && body == "-" {
        body.clear();
        io::stdin()
            .take(model::PROMPT as u64 + 1)
            .read_to_string(&mut body)?;
    } else if matches!(op.as_str(), "send" | "ask" | "queue" | "touchstone") && body == "-" {
        body.clear();
        io::stdin().read_to_string(&mut body)?;
    }
    if body.len() > model::PROMPT && !matches!(op.as_str(), "send" | "ask" | "queue" | "touchstone")
    {
        return Err(io::Error::other("prompt exceeds 128 KiB"));
    }
    if matches!(op.as_str(), "export" | "search" | "hits" | "get") {
        return history::run(Some(conn), slot, &op, &body);
    }
    if op == "events" {
        if body == "--roster" {
            return history::roster(conn, slot, io::stdout().lock());
        }
        if !matches!(body.as_str(), "" | "--once") {
            return Err(io::Error::other("expected events SLOT [--once|--roster]"));
        }
        return history::events(conn, slot, body == "--once");
    }
    let reply = if matches!(op.as_str(), "catalog" | "model")
        && protocol::legacy_models(&wire::request(&mut conn, "capabilities", 0, "")?)
    {
        if op == "catalog" {
            protocol::legacy_catalog(&mut conn, slot)?
        } else if body.is_empty() || body.len() > 128 || body.chars().any(char::is_whitespace) {
            return Err(io::Error::other("expected one model ID"));
        } else {
            wire::request(
                &mut conn,
                "call",
                slot,
                &format!(r#"set_model {{"model":{}}}"#, json::quote(&body)),
            )?
        }
    } else {
        wire::request(
            &mut conn,
            if op == "reply" { "answer" } else { &op },
            slot,
            &body,
        )?
    };
    let mut out = io::stdout().lock();
    writeln!(out, "{}", wire::safe(&reply))
}
