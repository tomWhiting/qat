//! kks-reader: listen to a long answer, keep the original in reach.

#[cfg(feature = "mouth-client")]
#[path = "../recent/src/mouth.rs"]
mod mouth;
mod desktop;
mod history;
mod tui;

use std::collections::HashMap;
use std::ffi::OsStr;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::Ordering;

use kks_reader::adapters::ClaudeCommand;
use kks_reader::check;
use kks_reader::clock::PlaybackClock;
use kks_reader::document::{Document, Markdown, Segmenter};
use kks_reader::native::{ExecSpeech, Kokoro, Queue};
use kks_reader::rendition::PromptMode;
use kks_reader::source::{ClipboardCommand, FileSource, Source, StdinSource};
use kks_reader::speech::SpeechEngine;
use kks_reader::store::{self, DirStore, SessionStore};
use kks_reader::transform::{Direct, Model, Scripted, Transformer, prompt};
use tui::{Job, Plan};

const USAGE: &str = "\
kks-reader: hear a long answer in local Kokoro speech and keep the original in reach

  kks-reader                           the clipboard, rewritten for speech by Haiku, read aloud
  kks-reader read FILE|-               read a file or standard input aloud, as written
  kks-reader read --clipboard          read the clipboard aloud, as written
  kks-reader open DIR                  reopen a saved session: no model, no synthesis
  kks-reader recent [--side] [FILE]    rolling voice timeline, m toggles mic, w links a clip
                                       --minutes 1..60 (15), --model PATH, --side splits Rex
  kks-reader recent [--side] --messages [FILE]   browse messages and reply to a passage
  kks-reader recent [FILE] --list      find kept clips, optionally by document
  kks-reader legacy FILE.json          replay a kept kks-live recording (needs its .wav)
  kks-reader check ...                 compare recorded fixtures with expected.json, no terminal
  kks-reader source|blocks|prompt FILE|-   show the kept bytes, the blocks, the prompt

The first frame is the document itself. The first sentence plays as soon as it exists.
Speech and playback run on this machine. Rewriting is the one step that leaves it: with no
command, or with --mode full, summary, key-points or untagged, the whole document goes to
the rewriting command at once (default `claude -p --model haiku`, Anthropic's Haiku).
--mode direct, the default for `read`, sends nothing anywhere. So does --consent no.

Each part is a choice, by option or by environment variable
  source    FILE, -, --clipboard     --clipboard-cmd PATH  KKS_CLIPBOARD_CMD  (pbpaste)
  rewrite   --mode MODE              --rewrite-cmd PATH    KKS_REWRITE_CMD    (claude)
                                     --rewrite-model NAME  KKS_REWRITE_MODEL  (haiku)
            --deltas FILE.jsonl      a recorded reply instead of a model
  speech    --engine koko|exec       KKS_SPEECH            (koko, word-timed Kokoro)
            --speech-cmd PROGRAM     KKS_SPEECH_CMD        with exec: run as PROGRAM OUT.wav,
                                     sentence on stdin, writes OUT.wav (mono float32) and
                                     OUT.tsv (word, start_sec, end_sec), exits 0
            --koko-cmd PATH          KKS_KOKO_CMD          (koko)
            --koko-home DIR          KKS_KOKO_HOME         (~/.kokoro)
            --voice STYLE            KKS_VOICE             (af_aoede.6+af_heart.2+ff_siwis.2)
            --speed N                KKS_SPEED             (1.3)
  player    --player mpv             KKS_PLAYER            (mpv)
            --mpv-cmd PROGRAM        KKS_MPV_CMD           any program speaking mpv's JSON
                                     control on its standard input   KKS_MPV_ARGS adds arguments
  session   --session DIR  where w saves (default: local state under kks-reader)
            --add MODE     with open: another rendition
  trace     --trace FILE   one line per frame

Keys
  Space pause   t original/spoken   f follow the voice   ? help   q quit
  j k arrows wheel line   PgUp PgDn b page   g G top/bottom
  h l sentence   r replay   a start again   [ ] five seconds   click bar or word
  n next rendition   w save   i toggle word emphasis
  Tab or a press on the left edge: saved messages, Enter reads one beside this, o replies in Rex
";

struct Args {
    positional: Vec<String>,
    options: HashMap<String, String>,
}

impl Args {
    fn parse(raw: &[String]) -> Self {
        let mut positional = Vec::new();
        let mut options = HashMap::new();
        let mut i = 0;
        while i < raw.len() {
            if let Some(name) = raw[i].strip_prefix("--") {
                let value = raw.get(i + 1).filter(|v| !v.starts_with("--"));
                if name == "clipboard" || value.is_none() {
                    options.insert(name.to_owned(), String::new());
                } else if let Some(value) = value {
                    options.insert(name.to_owned(), value.clone());
                    i += 1;
                }
            } else {
                positional.push(raw[i].clone());
            }
            i += 1;
        }
        Self {
            positional,
            options,
        }
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.options.get(name).map(String::as_str)
    }

    fn path(&self, name: &str) -> Option<PathBuf> {
        self.get(name).map(PathBuf::from)
    }
}

/// A choice given as an option, else by its environment variable.
fn choice(args: &Args, option: &str, variable: &str) -> Option<String> {
    args.get(option)
        .map(str::to_owned)
        .or_else(|| std::env::var(variable).ok().filter(|v| !v.is_empty()))
}

fn fail(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn text(path: &Path) -> io::Result<String> {
    std::fs::read_to_string(path).map_err(|e| fail(format!("{}: {e}", path.display())))
}

fn source(args: &Args) -> io::Result<Document> {
    let named = args.positional.get(1).map(String::as_str);
    // With no command at all, the clipboard is the document.
    let bare = args.positional.is_empty();
    let mut source: Box<dyn Source> = if bare || args.get("clipboard").is_some() {
        Box::new(ClipboardCommand {
            program: choice(args, "clipboard-cmd", "KKS_CLIPBOARD_CMD")
                .unwrap_or_else(|| "pbpaste".into()),
        })
    } else {
        match named {
            Some("-") => Box::new(StdinSource),
            Some(path) => Box::new(FileSource(path.into())),
            None => return Err(fail("give a file, - for standard input, or --clipboard")),
        }
    };
    let bytes = source.read()?;
    Ok(Document::new(&source.origin(), bytes, &Markdown))
}

/// The speech adapter, by name. Each adapter's program, model directory,
/// voice and speed are choices too. Checked before the terminal is taken,
/// so a missing model is a plain message and not a failure in the reader.
fn engine(args: &Args) -> io::Result<Box<dyn SpeechEngine>> {
    let name = choice(args, "engine", "KKS_SPEECH").unwrap_or_else(|| "koko".into());
    if args.get("word-clock").is_some() || args.get("audio").is_some() {
        return Err(fail(
            "--word-clock and --audio belong to `check` and `legacy`: reading synthesises \
             its own audio",
        ));
    }
    #[cfg(feature = "mouth-client")]
    if name == "voicecore" {
        return mouth::engine();
    }
    if name == "exec" {
        // Any program: no Kokoro model is looked for.
        let program = choice(args, "speech-cmd", "KKS_SPEECH_CMD").ok_or_else(|| {
            fail("--engine exec needs --speech-cmd PROGRAM or KKS_SPEECH_CMD (see help)")
        })?;
        return Ok(Box::new(ExecSpeech::new(&program)));
    }
    if name != "koko" {
        return Err(fail(format!(
            "no speech adapter named {name}. Available: koko (word-timed Kokoro) and exec \
             (any program, see help)."
        )));
    }
    let home = choice(args, "koko-home", "KKS_KOKO_HOME").map_or_else(
        || PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".kokoro"),
        PathBuf::from,
    );
    let kokoro = Kokoro::new(
        &choice(args, "koko-cmd", "KKS_KOKO_CMD").unwrap_or_else(|| "koko".into()),
        home,
        &choice(args, "voice", "KKS_VOICE")
            .unwrap_or_else(|| "af_aoede.6+af_heart.2+ff_siwis.2".into()),
        &choice(args, "speed", "KKS_SPEED").unwrap_or_else(|| "1.3".into()),
    );
    for needed in [kokoro.model(), kokoro.voices()] {
        if !needed.is_file() {
            return Err(fail(format!(
                "{} is missing. The word-timed model and voices are needed to speak. \
                 Point --koko-home or KKS_KOKO_HOME at the directory that holds models/.",
                needed.display()
            )));
        }
    }
    Ok(Box::new(kokoro))
}

/// The player adapter, by name. It starts with the first audio, inside the
/// renderer.
fn player(args: &Args) -> io::Result<Box<dyn PlaybackClock>> {
    let name = choice(args, "player", "KKS_PLAYER").unwrap_or_else(|| "mpv".into());
    if name != "mpv" {
        return Err(fail(format!(
            "no player adapter named {name}. Available: mpv. Another program with mpv's \
             JSON control interface can be named with --mpv-cmd."
        )));
    }
    let extra = std::env::var("KKS_MPV_ARGS").unwrap_or_default();
    Ok(Box::new(Queue::new(
        &choice(args, "mpv-cmd", "KKS_MPV_CMD").unwrap_or_else(|| "mpv".into()),
        extra.split_whitespace().map(str::to_owned).collect(),
    )))
}

/// Choose the transformation. A rewriting mode sends the document to the
/// rewriting command at once, as kks-live does: no question and nothing
/// printed. `--mode direct` and `--consent no` keep everything local.
fn job(args: &Args, mode: PromptMode) -> io::Result<Job> {
    configured_job(args, mode, None)
}

fn configured_job(
    args: &Args,
    mode: PromptMode,
    instructions: Option<kks_reader::transform::Instructions>,
) -> io::Result<Job> {
    let transformer = transformer(args, mode, instructions)?;
    let local = mode == PromptMode::Direct || args.get("consent") == Some("no");
    Ok(Job {
        mode: if local { PromptMode::Direct } else { mode },
        transformer,
        engine: engine(args)?,
    })
}

fn transformer(
    args: &Args,
    mode: PromptMode,
    instructions: Option<kks_reader::transform::Instructions>,
) -> io::Result<Box<dyn Transformer>> {
    let local = mode == PromptMode::Direct || args.get("consent") == Some("no");
    let transformer: Box<dyn Transformer> = if local {
        Box::new(Direct)
    } else if let Some(path) = args.path("deltas") {
        Box::new(Model(
            Scripted::from_jsonl(&text(&path)?, &path.display().to_string()).map_err(fail)?,
        ))
    } else {
        let mut rewriter = ClaudeCommand::new(
            &choice(args, "rewrite-cmd", "KKS_REWRITE_CMD").unwrap_or_else(|| "claude".into()),
        );
        if let Some(model) = choice(args, "rewrite-model", "KKS_REWRITE_MODEL") {
            rewriter.model = model;
        }
        rewriter.instructions = instructions;
        Box::new(Model(rewriter))
    };
    Ok(transformer)
}

fn mode(args: &Args, name: &str, default: PromptMode) -> io::Result<PromptMode> {
    match args.get(name) {
        None => Ok(default),
        Some(text) => PromptMode::parse(text)
            .filter(|m| *m != PromptMode::Legacy)
            .ok_or_else(|| fail(format!("unknown mode {text}"))),
    }
}

fn plan(args: &Args) -> io::Result<Plan> {
    let command = args.positional.first().map_or("", String::as_str);
    let mut plan = Plan {
        doc: Document::unavailable(""),
        saved: None,
        job: None,
        clock: player(args)?,
        session: args.path("session"),
        trace: args.path("trace"),
        note: String::new(),
        owner_pid: std::process::id(),
        workers_before_fork: 0,
    };
    match command {
        // No command: the clipboard, with a full rewrite on offer.
        "" => {
            plan.doc = source(args)?;
            plan.job = Some(job(args, mode(args, "mode", PromptMode::Full)?)?);
        }
        "read" => {
            plan.doc = source(args)?;
            plan.job = Some(job(args, mode(args, "mode", PromptMode::Direct)?)?);
        }
        "open" => {
            let dir = args
                .positional
                .get(1)
                .map(PathBuf::from)
                .ok_or_else(|| fail("give the session directory"))?;
            let saved = DirStore { dir: dir.clone() }.load()?;
            plan.doc = saved.doc.clone();
            if args.get("add").is_some() {
                if !saved.doc.available {
                    return Err(fail(
                        "this session kept no original to make a new rendition from",
                    ));
                }
                plan.job = Some(job(args, mode(args, "add", PromptMode::Summary)?)?);
            }
            plan.saved = Some(saved);
            plan.session.get_or_insert(dir);
        }
        "legacy" => {
            let json = args
                .positional
                .get(1)
                .map(PathBuf::from)
                .ok_or_else(|| fail("give the kept .json timing file"))?;
            let wav = args
                .path("audio")
                .unwrap_or_else(|| json.with_extension("wav"));
            let audio = std::fs::read(&wav).map_err(|e| {
                fail(format!(
                    "{} is needed to replay {} and could not be read: {e}. Nothing was changed. \
                     Put the audio beside the timing file or pass --audio FILE.wav.",
                    wav.display(),
                    json.display()
                ))
            })?;
            let saved = store::import_legacy(&json.display().to_string(), &text(&json)?, &audio)
                .map_err(fail)?;
            plan.doc = saved.doc.clone();
            plan.saved = Some(saved);
        }
        "demo" => {
            return Err(fail(
                "there is no demo: `kks-reader read FILE` reads a real file aloud",
            ));
        }
        other => return Err(fail(format!("unknown command {other}\n\n{USAGE}"))),
    }
    Ok(plan)
}

fn run_check(args: &Args) -> io::Result<ExitCode> {
    let need = |name: &str| {
        args.path(name)
            .ok_or_else(|| fail(format!("check needs --{name}")))
    };
    let source = std::fs::read(need("source")?)?;
    let mut deltas = Scripted::from_jsonl(&text(&need("deltas")?)?, "")
        .map_err(fail)?
        .deltas;
    if let Some(path) = args.path("substitute") {
        let other = Scripted::from_jsonl(&text(&path)?, "")
            .map_err(fail)?
            .deltas;
        deltas = check::substitute(&deltas, &other).map_err(fail)?;
        println!("substituted the matching passage from {}", path.display());
    }
    let wav = match args.path("audio") {
        Some(path) => Some(std::fs::read(path)?),
        None => None,
    };
    let result = check::run(
        &source,
        deltas,
        &text(&need("word-clock")?)?,
        wav.as_deref(),
        &text(&need("expected")?)?,
    );
    let (lines, failure) = match result {
        Ok(lines) => (lines, None),
        Err((lines, failure)) => (lines, Some(failure)),
    };
    for line in lines {
        println!("{line}");
    }
    Ok(match failure {
        None => {
            println!("PASS: the reader agrees with the expected fixture");
            ExitCode::SUCCESS
        }
        Some(failure) => {
            println!("{failure}");
            ExitCode::from(1)
        }
    })
}

fn inspect(args: &Args) -> io::Result<ExitCode> {
    let doc = source(args)?;
    let mut out = io::stdout().lock();
    match args.positional[0].as_str() {
        "source" => out.write_all(&doc.bytes)?,
        "blocks" => {
            writeln!(
                out,
                "{} ({} bytes), {}",
                doc.origin,
                doc.bytes.len(),
                doc.segmenter
            )?;
            for b in &doc.blocks {
                let raw = String::from_utf8_lossy(doc.raw(b));
                writeln!(
                    out,
                    "{}\t{}..{}\t{}\t{:?}",
                    b.id,
                    b.span.start,
                    b.span.end,
                    b.kind.name(),
                    raw
                )?;
            }
            writeln!(out, "\n{}", Markdown.limits())?;
        }
        _ => {
            let p = prompt(&doc, mode(args, "mode", PromptMode::Full)?);
            writeln!(out, "--- system\n{}\n--- user\n{}", p.system, p.user)?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(feature = "mouth-client")]
    if !matches!(raw.first().map(String::as_str), Some("mouth-voices" | "desktop-read")) {
        eprintln!("Use the Voicecore helper through Reader.");
        return ExitCode::FAILURE;
    }
    let args = Args::parse(&raw);
    let help = args.get("help").is_some() || raw.iter().any(|a| a == "-h");
    let result = match args.positional.first().map(String::as_str) {
        Some("help") => {
            print!("{USAGE}");
            Ok(ExitCode::SUCCESS)
        }
        _ if help => {
            print!("{USAGE}");
            Ok(ExitCode::SUCCESS)
        }
        Some("check") => run_check(&args),
        #[cfg(feature = "mouth-client")]
        Some("mouth-voices") => mouth::discover(&raw),
        Some("desktop-prompts") => desktop::prompts(),
        Some("desktop-read") => desktop::read(&args),
        Some("desktop-history") => desktop::history(),
        Some("recent") if raw.first().is_some_and(|arg| arg == "recent") => recent(&raw[1..]),
        Some("recent") => Err(fail("put recent before its options")),
        Some("source" | "blocks" | "prompt") => inspect(&args),
        _ => interactive(&args),
    };
    result.unwrap_or_else(|e| {
        eprintln!("kks-reader: {e}");
        ExitCode::from(2)
    })
}

// Only the side pane needs Voicecore and its device dependencies, so it
// is a separate program.
fn recent_program() -> io::Result<PathBuf> {
    let sibling = std::env::current_exe()?.with_file_name("kks-recent");
    let program = std::env::var_os("KKS_RECENT_CMD").map(PathBuf::from).unwrap_or_else(|| {
        if sibling.is_file() {
            return sibling;
        }
        #[cfg(target_os = "macos")]
        if let Some(home) = std::env::home_dir() {
            let installed = home.join("Applications/KKS Dictate.app/Contents/Helpers/kks-recent");
            if installed.is_file() {
                return installed;
            }
        }
        PathBuf::from("kks-recent")
    });
    if program.is_absolute() && !program.is_file() {
        return Err(fail(format!("{} is missing (install kks-recent or set KKS_RECENT_CMD)", program.display())));
    }
    Ok(program)
}

/// The command that opens Recent beside this Rex pane. `outside` says what
/// to do without Rex.
///
/// # Errors
/// Not in a Rex pane, or Recent has not been built.
pub fn recent_split(
    outside: &str,
    args: impl IntoIterator<Item = impl AsRef<OsStr>>,
) -> io::Result<std::process::Command> {
    let pane = std::env::var_os("REX_BLOCK").filter(|v| !v.is_empty())
        .ok_or_else(|| fail(outside))?;
    let program = recent_program()?;
    let mut split = std::process::Command::new("rex");
    split.arg("split").arg("-s").arg(&pane).arg("-b").arg(&pane)
        .args(["--ratio", "35", "--shell=none", "--label", "Recent", "--cwd"])
        .arg(std::env::current_dir()?);
    for name in [
        "KKS_EARS_MODEL", "KKS_DICTATION", "KKS_VOICE_PORT", "KKS_VOICE_CHANNELS",
        "KKS_CONSENTED_VOICES", "KKS_REPLACEMENTS", "KKS_CLIPBOARD_CMD", "KKS_COPY_CMD",
        "KKS_DAILY_DIR", "XDG_STATE_HOME", "XDG_CONFIG_HOME",
    ] {
        if std::env::var_os(name).is_some() {
            split.arg("--env").arg(name);
        }
    }
    split.arg("--").arg(program).args(args);
    Ok(split)
}

// Replace this process before acquiring the terminal.
fn recent(args: &[String]) -> io::Result<ExitCode> {
    use std::os::unix::process::CommandExt;
    if let [first, rest @ ..] = args
        && first == "--side"
    {
        use std::io::IsTerminal;
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
            return Err(io::Error::other("use --side from your Rex pane"));
        }
        return Err(recent_split("outside Rex, omit --side", rest)?.exec());
    }
    let program = recent_program()?;
    let error = std::process::Command::new(&program).args(args).exec();
    Err(io::Error::other(format!("{}: {error}", program.display())))
}

fn interactive(args: &Args) -> io::Result<ExitCode> {
    let mut plan = plan(args)?;
    let Some(terminal) = qat_terminal::probe_with::<tui::Host>()? else {
        return Err(fail(
            "this needs a foreground terminal. Without one, use `kks-reader check`, \
             `blocks` or `prompt`, or the library directly.",
        ));
    };
    let (mut report, mut reporter) = io::pipe()?;
    plan.workers_before_fork = tui::WORKERS.load(Ordering::SeqCst);
    // SAFETY: nothing above starts a thread or a child process, so this
    // process is single-threaded here, as `Terminal::run` requires. Sources
    // are read synchronously, and adapters only start their programs on
    // first use, which happens inside the renderer after the fork. No lock
    // on stdout is held. Signal dispositions are the defaults.
    let outcome = unsafe { terminal.run(|control| tui::interact(control, plan, &mut reporter)) };
    drop(reporter);
    let mut said = String::new();
    drop(report.read_to_string(&mut said));
    eprint!("{said}");
    match outcome? {
        Some(false) => Ok(ExitCode::SUCCESS),
        Some(true) => Ok(ExitCode::from(3)),
        None => Err(fail("the terminal refused to switch modes")),
    }
}
