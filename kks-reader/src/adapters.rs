//! Streaming rewrite command. Direct reading and saved playback leave it idle.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use crate::rendition::PromptMode;
use crate::transform::{DeltaSource, Incomplete, Instructions, Prompt, StreamLine, stream_line};

#[derive(Default)]
struct Reply {
    stop: Option<String>,
    end: Option<(String, bool)>,
}

// Keep reading while the consumer is blocked synthesising one sentence.
// Discard metadata here. Only bounded pieces of actual text queue up.
fn drain(stdout: impl Read, tx: mpsc::SyncSender<String>) -> io::Result<Reply> {
    const MAX_LINE: u64 = 8 * 1024 * 1024;
    let mut input = BufReader::new(stdout);
    let mut reply = Reply::default();
    let mut line = String::new();
    loop {
        line.clear();
        let n = input.by_ref().take(MAX_LINE + 1).read_line(&mut line)?;
        if n == 0 {
            return Ok(reply);
        }
        if n as u64 > MAX_LINE {
            return Err(io::Error::other("rewrite event exceeds 8 MiB"));
        }
        if line.trim().is_empty() {
            continue;
        }
        match stream_line(&line)
            .map_err(|e| io::Error::other(format!("reply line is not JSON: {e}")))?
        {
            StreamLine::Delta(delta) => {
                let mut tail = delta.as_str();
                while !tail.is_empty() {
                    let (piece, rest) = tail.split_at(tail.floor_char_boundary(1024));
                    tx.send(piece.to_owned())
                        .map_err(|_| io::ErrorKind::BrokenPipe)?;
                    tail = rest;
                }
            }
            StreamLine::Stop(reason) => reply.stop = Some(reason),
            StreamLine::Result { subtype, error } => reply.end = Some((subtype, error)),
            StreamLine::Other => {}
        }
    }
}

/// `claude -p --model haiku` with the flags kks-live uses.
pub struct ClaudeCommand {
    pub program: String,
    pub model: String,
    pub instructions: Option<Instructions>,
}

impl ClaudeCommand {
    #[must_use]
    pub fn new(program: &str) -> Self {
        Self {
            program: program.into(),
            model: "haiku".into(),
            instructions: None,
        }
    }
}

impl DeltaSource for ClaudeCommand {
    fn instructions(&self, mode: PromptMode) -> Instructions {
        self.instructions
            .clone()
            .unwrap_or_else(|| Instructions::for_mode(mode))
    }

    fn describe(&self) -> String {
        format!("{} -p --model {}", self.program, self.model)
    }

    fn provider(&self) -> Option<String> {
        Some(format!(
            "Anthropic ({} model) through the command `{}`",
            self.model, self.program
        ))
    }

    fn deltas(
        &mut self,
        prompt: &Prompt,
        emit: &mut dyn FnMut(&str) -> io::Result<()>,
    ) -> io::Result<()> {
        let child = crate::native::Job::start(
            Command::new(&self.program)
                .env_remove("KKS_MOUTH_TOKEN")
                .args(["-p", "--model", &self.model])
                .args([
                    "--output-format",
                    "stream-json",
                    "--include-partial-messages",
                ])
                .args(["--verbose", "--disable-slash-commands", "--tools", ""])
                .args([
                    "--safe-mode",
                    "--setting-sources",
                    "",
                    "--strict-mcp-config",
                ])
                .args([
                    "--no-session-persistence",
                    "--system-prompt",
                    &prompt.system,
                ])
                .args(["--settings", "{\"disableAllHooks\":true}"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null()),
        )
        .map_err(|e| io::Error::new(e.kind(), format!("could not start {}: {e}", self.program)))?;
        let (input, output) = child.take_pipes();
        // Send the prompt beside the reply: a large prompt and a large reply
        // can each fill a pipe, and neither side may wait on the other.
        let (sent_tx, sent) = mpsc::channel();
        if let Some(mut stdin) = input {
            let user = prompt.user.clone();
            std::thread::spawn(move || drop(sent_tx.send(stdin.write_all(user.as_bytes()))));
        } else {
            drop(sent_tx.send(Err(io::Error::other("no prompt pipe"))));
        }
        let Some(stdout) = output else {
            child.stop();
            return Err(io::Error::other("no reply pipe"));
        };
        // Up to two MiB of text ahead of playback. On consumer error,
        // dropping the receiver and Job releases the sender and the child.
        let (tx, rx) = mpsc::sync_channel(2048);
        let reader = std::thread::spawn(move || drain(stdout, tx));
        for delta in rx {
            emit(&delta)?;
        }
        let Reply { stop, end } = reader
            .join()
            .map_err(|_| io::Error::other("rewrite stream reader stopped"))??;
        let status = child.wait()?;
        if !status.success() {
            return Err(io::Error::other(format!(
                "{} ended with {status}",
                self.program
            )));
        }
        // The command has exited, so the writer ends as soon as the pipe
        // closes. The deadline only covers a descendant still holding it.
        match sent.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                return Err(io::Error::new(
                    e.kind(),
                    format!("could not send the whole prompt: {e}"),
                ));
            }
            Err(_) => return Err(io::Error::other("the prompt was not taken up")),
        }
        match end {
            None => {
                return Err(Incomplete::error(format!(
                    "{} exited without a final result event: reply treated as incomplete",
                    self.program
                )));
            }
            Some((subtype, true)) => {
                return Err(io::Error::other(format!(
                    "{} reported {subtype}",
                    self.program
                )));
            }
            Some(_) => {}
        }
        match stop {
            Some(reason) if !matches!(reason.as_str(), "end_turn" | "stop_sequence") => {
                Err(Incomplete::error(format!(
                    "reply stopped early: reported stop reason {reason}"
                )))
            }
            _ => Ok(()),
        }
    }
}
