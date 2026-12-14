//! Streaming rewrite command. Direct reading and saved playback leave it idle.

use std::io::{self, BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use crate::transform::{DeltaSource, Incomplete, Prompt, StreamLine, stream_line};

/// `claude -p --model haiku` with the flags kks-live uses.
pub struct ClaudeCommand {
    pub program: String,
    pub model: String,
}

impl ClaudeCommand {
    #[must_use]
    pub fn new(program: &str) -> Self {
        Self {
            program: program.into(),
            model: "haiku".into(),
        }
    }
}

impl DeltaSource for ClaudeCommand {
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
                .args(["-p", "--model", &self.model])
                .args([
                    "--output-format",
                    "stream-json",
                    "--include-partial-messages",
                ])
                .args(["--verbose", "--disable-slash-commands", "--tools", ""])
                .args([
                    "--no-session-persistence",
                    "--system-prompt",
                    &prompt.system,
                ])
                .args(["--settings", "{\"disableAllHooks\":true}"])
                .env("CLAUDE_CODE_DISABLE_ADAPTIVE_THINKING", "1")
                .env("MAX_THINKING_TOKENS", "0")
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
        let mut result = Ok(());
        let mut stop = None;
        let mut end = None;
        for line in BufReader::new(stdout).lines() {
            let line = match line {
                Ok(line) => line,
                Err(e) => {
                    result = Err(e);
                    break;
                }
            };
            if line.trim().is_empty() {
                continue;
            }
            match stream_line(&line) {
                Ok(StreamLine::Delta(delta)) => {
                    if let Err(e) = emit(&delta) {
                        result = Err(e);
                        break;
                    }
                }
                Ok(StreamLine::Stop(reason)) => stop = Some(reason),
                Ok(StreamLine::Result { subtype, error }) => end = Some((subtype, error)),
                Ok(StreamLine::Other) => {}
                Err(e) => {
                    result = Err(io::Error::other(format!("reply line is not JSON: {e}")));
                    break;
                }
            }
        }
        if result.is_err() {
            // Stopping the command also closes the prompt pipe, which ends
            // the writer. Nothing here waits for it.
            child.stop();
        }
        let status = child.wait()?;
        result?;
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
