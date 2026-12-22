//! Bounded foreground-client jobs. Pipe workers never hold the terminal
//! or the host lock. Voice workers wake the UI on progress and completion.
mod reference;
use crate::{model::PROMPT, voice::Route};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::{
        io::{AsRawFd, RawFd},
        net::UnixStream,
    },
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq)]
pub enum Task {
    Read,
    Dictate,
    Search,
    Recent,
    Catalog,
    Setting,
    Call,
    Activity,
    Touchstone,
    Get,
    Copy,
    Open,
    Keys,
    Status,
    Device,
    Route,
}
impl Task {
    pub fn name(self) -> &'static str {
        match self {
            Self::Read => "Speaking · F2 stop",
            Self::Dictate => "Dictating · F3 finish · Esc cancel",
            Self::Get => "Opening message",
            Self::Touchstone => "Touchstone · Esc stops waiting",
            Self::Activity => "Reading background tasks",
            Self::Call => "Waiting for provider · Esc stops waiting",
            Self::Setting => "Applying setting",
            Self::Catalog => "Discovering skills and models",
            Self::Recent => "Reading saved threads",
            Self::Search => "Searching · Esc cancel",
            Self::Device => "Finding live sessions",
            Self::Route => "Opening provider",
            Self::Status => "Status",
            Self::Copy => "Copying",
            Self::Open => "Opening link",
            Self::Keys => "Opening keybindings",
        }
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "one result per job, bounded by the draft or search limit"
)]
pub struct Job {
    pub task: Task,
    pub slot: usize,
    pub deferred: bool,
    pub comment: Option<Vec<u8>>,
    child: Child,
    route: Option<Route>,
    result: Receiver<io::Result<String>>,
    revisions: Receiver<String>,
    diagnostic: Option<Receiver<String>>,
    deadline: Instant,
    wake: Option<UnixStream>,
    recheck: Option<Instant>,
    live_words: bool,
    label: &'static str,
}
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "bounded helper output and one copied message in transit"
)]
impl Job {
    pub fn launch(
        task: Task,
        slot: usize,
        thread: &str,
        source: (&str, &str),
        text: &str,
        endpoint: &crate::endpoint::Endpoint,
        voice: crate::voice::Voice,
    ) -> io::Result<Self> {
        let (turn, item) = source;
        let mut route = None;
        let mut cwd = endpoint.cwd.as_path();
        let mut cmd = match task {
            Task::Device | Task::Route => {
                let mut c = Command::new(std::env::current_exe()?);
                if task == Task::Device {
                    c.arg("device");
                } else {
                    let (provider, folder) = text.split_once('\t').unwrap_or((text, ""));
                    if !folder.is_empty() {
                        cwd = std::path::Path::new(folder);
                    }
                    c.arg("route").arg(provider);
                }
                c
            }
            Task::Call
            | Task::Touchstone
            | Task::Activity
            | Task::Setting
            | Task::Catalog
            | Task::Recent
            | Task::Get
            | Task::Search => {
                let mut c = Command::new(std::env::current_exe()?);
                c.arg("--pin").arg(endpoint.lane).arg(&endpoint.stamp);
                if task == Task::Setting {
                    let (op, arg) = text.split_once(' ').ok_or(io::ErrorKind::InvalidInput)?;
                    c.arg(op).arg(slot.to_string()).arg(arg);
                } else if task == Task::Call {
                    let (method, _) = text.split_once(' ').unwrap_or((text, ""));
                    c.arg("call").arg(slot.to_string()).arg(method).arg("-");
                } else if task == Task::Touchstone {
                    c.arg("touchstone").arg(slot.to_string()).arg("-");
                } else if task == Task::Activity {
                    c.arg("tasks").arg(slot.to_string());
                } else if task == Task::Catalog {
                    c.arg("catalog").arg(slot.to_string());
                } else if task == Task::Recent {
                    c.arg("explore").arg(text);
                } else if task == Task::Get {
                    c.arg("get").arg(slot.to_string()).arg(item).arg(turn);
                } else {
                    c.arg("hits").arg(slot.to_string()).arg(text);
                }
                c
            }
            Task::Read | Task::Dictate => {
                let (command, selected) = voice.command(task == Task::Dictate)?;
                route = Some(selected);
                command
            }
            Task::Keys => {
                // A relative editor belongs to the launch directory. Changing
                // the active project must never change which program runs.
                cwd = std::path::Path::new(".");
                crate::ui::bindings::editor()?
            }
            Task::Open => crate::ui::open_command(text)?,
            Task::Copy | Task::Status => {
                let path = if task == Task::Copy {
                    std::env::var_os("ROOST_COPY").unwrap_or_else(|| "/usr/bin/pbcopy".into())
                } else {
                    std::env::var_os("ROOST_STATUS").unwrap_or_default()
                };
                if path.is_empty() {
                    return Err(io::Error::other(if task == Task::Copy {
                        "Copy disabled by ROOST_COPY"
                    } else {
                        "Status disabled"
                    }));
                }
                Command::new(path)
            }
        };
        let starting = route.and_then(Route::starting);
        // Keep the readers off the UI thread. Mic stages, one
        // pending hypothesis and one final result per voice job. The pipes hold no terminal state.
        let (wake, notify, ready) = if matches!(task, Task::Read | Task::Dictate) {
            let (rx, tx) = UnixStream::pair()?;
            rx.set_nonblocking(true)?;
            let stage = starting.is_some().then(|| tx.try_clone()).transpose()?;
            (Some(rx), stage, Some(tx))
        } else {
            (None, None, None)
        };
        if task == Task::Dictate {
            cmd.env("ROOST_STT_STREAM", "1");
        }
        let mut child = cmd
            .current_dir(cwd)
            .env("ROOST_THREAD", thread)
            .env("ROOST_TURN", turn)
            .env("ROOST_ITEM", item)
            .env("ROOST_SLOT", slot.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(
                if matches!(
                    task,
                    Task::Read
                        | Task::Dictate
                        | Task::Setting
                        | Task::Touchstone
                        | Task::Activity
                        | Task::Call
                        | Task::Recent
                        | Task::Device
                        | Task::Route
                ) {
                    Stdio::piped()
                } else {
                    Stdio::null()
                },
            )
            .spawn()
            .map_err(|e| match route {
                Some(route) => route.failed(format_args!("start: {e}")),
                None => e,
            })?;
        let diagnostic = child.stderr.take().map(|mut pipe| {
            let (tx, rx) = mpsc::sync_channel(1);
            let mut notify = notify;
            std::thread::spawn(move || {
                // A helper can write without a newline. Never grow the line
                // reader beyond the first KiB or block it on the terminal.
                let lines = BufReader::new(pipe.by_ref().take(1024)).split(b'\n');
                let mut failure = String::new();
                for line in lines.map_while(Result::ok) {
                    let line = String::from_utf8_lossy(&line);
                    if starting.is_some() {
                        let stage = match line.as_ref() {
                            "@roost local" => Some(b'l'),
                            "@roost listening" => Some(b'p'),
                            "@roost shared" => Some(b's'),
                            "@roost audio" => Some(b'a'),
                            "@roost speaking" => Some(b'r'),
                            _ => None,
                        };
                        if let Some(stage) = stage {
                            if let Some(socket) = &mut notify {
                                let _ = socket.write_all(&[stage]);
                            }
                            continue;
                        }
                    }
                    if failure.is_empty() {
                        let message = reason(line.trim());
                        // Reference diagnostics can contain a full revision plus
                        // the outcome. Keep the bounded first line, not a 64-char
                        // label that would cut off the outcome after the ID.
                        failure = if task == Task::Touchstone {
                            crate::wire::safe(message)
                        } else {
                            crate::wire::label(message)
                        };
                    }
                }
                let _ = tx.send(failure);
                let _ = io::copy(&mut pipe, &mut io::sink());
            });
            rx
        });
        let mut output = child.stdout.take().unwrap();
        let mut reference_input = None;
        if task != Task::Dictate {
            let mut input = child.stdin.take().unwrap();
            if !matches!(
                task,
                Task::Search
                    | Task::Open
                    | Task::Setting
                    | Task::Catalog
                    | Task::Activity
                    | Task::Recent
                    | Task::Get
                    | Task::Route
                    | Task::Device
                    | Task::Keys
            ) {
                let data = String::from(if task == Task::Call {
                    text.split_once(' ').map_or("{}", |(_, p)| p)
                } else {
                    text
                });
                let written = std::thread::spawn(move || input.write_all(data.as_bytes()));
                if task == Task::Touchstone {
                    reference_input = Some(written);
                }
            }
        }
        let (revised, revisions) = mpsc::sync_channel(1);
        let (tx, result) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let max = if task == Task::Call {
                crate::model::CONTROL_LIMIT + 1
            } else if task == Task::Recent {
                // Two saved pages, two rosters and a device snapshot.
                5 * crate::wire::LIMIT + 32768
            } else if task == Task::Status {
                4096
            } else if matches!(
                task,
                Task::Catalog | Task::Search | Task::Route | Task::Device
            ) {
                2 * 1024 * 1024
            } else {
                PROMPT
            };
            let mut s = String::new();
            let mut ready = ready;
            let reply = if task == Task::Dictate {
                read_draft(output, |draft| {
                    revised.send(draft).map_err(|_| io::ErrorKind::BrokenPipe)?;
                    ready.as_mut().unwrap().write_all(b"u")
                })
            } else if let Some(written) = reference_input {
                reference::read(output, written)
            } else if task == Task::Catalog {
                output.read_to_string(&mut s).map(|_| s)
            } else {
                output
                    .by_ref()
                    .take(max as u64 + 1)
                    .read_to_string(&mut s)
                    .and_then(|n| {
                        if n > max {
                            Err(io::Error::other("Helper output too large"))
                        } else {
                            Ok(s)
                        }
                    })
            };
            let _ = tx.send(reply);
            if let Some(mut tx) = ready {
                let _ = tx.write_all(b"f");
            }
        });
        Ok(Self {
            task,
            slot,
            child,
            deferred: false,
            comment: None,
            result,
            revisions,
            diagnostic,
            wake,
            recheck: None,
            live_words: false,
            route,
            label: starting.unwrap_or_else(|| task.name()),
            deadline: Instant::now()
                + Duration::from_secs(match task {
                    Task::Read => 1800,
                    Task::Route
                    | Task::Device
                    | Task::Setting
                    | Task::Call
                    | Task::Activity
                    | Task::Recent
                    | Task::Keys => 18,
                    Task::Status => 2,
                    _ => 300,
                }),
        })
    }
    pub fn revision(&self) -> Option<String> {
        self.revisions.try_recv().ok()
    }
    pub fn label(&self) -> &'static str {
        self.label
    }
    pub fn wake_fd(&self) -> Option<RawFd> {
        self.wake.as_ref().map(AsRawFd::as_raw_fd)
    }
    // Ask for final words while there is still time to drain the service.
    // The ordinary five-minute kill deadline also bounds a stalled helper.
    fn finish_at(&self) -> Option<Instant> {
        (self.task == Task::Dictate && self.child.stdin.is_some())
            .then(|| self.deadline - Duration::from_secs(30))
    }
    pub fn finish_due(&mut self, now: Instant) -> bool {
        if self.finish_at().is_some_and(|at| now >= at) {
            self.finish();
            self.label = "Time limit · transcribing · Esc cancel";
            return true;
        }
        false
    }
    pub fn poll_at(&self, now: Instant) -> Instant {
        let limit = self.finish_at().unwrap_or(self.deadline);
        if self.wake.is_some() {
            return limit;
        }
        self.recheck
            .unwrap_or(now + Duration::from_millis(32))
            .min(limit)
    }
    // Called only when poll reports this job's descriptor readable.
    pub fn progress(&mut self) {
        let mut byte = [0];
        if let Some(rx) = &mut self.wake {
            let _ = rx.read_exact(&mut byte);
        }
        match byte[0] {
            b'u' if self.child.stdin.is_some() => {
                self.live_words = true;
                self.label = if matches!(self.route, Some(Route::Shared)) {
                    "SHARED · Live text · Enter send · Esc cancel"
                } else {
                    "Live text · Enter send · Esc cancel"
                };
            }
            b'u' => {}
            b'r' => self.label = "Speaking · ^W r stop",
            // Audio diagnostics and words arrive over independent pipes.
            // A late stage must not overwrite live words or Finish.
            b'l' | b'p' | b's' | b'a' if self.live_words || self.child.stdin.is_none() => {}
            b'a' if matches!(self.route, Some(Route::Shared)) => {
                self.label = "SHARED · Audio arriving · waiting for words"
            }
            b'a' => self.label = "Audio arriving · waiting for words",
            b'l' => self.label = "Listening · local · ^W d finish · Esc cancel",
            b'p' => self.label = "Listening · private · ^W d finish · Esc cancel",
            b's' => self.label = "SHARED · listening · ^W d finish · Esc cancel",
            _ => {
                // stdout EOF can arrive just before the child exits.
                self.wake = None;
                self.recheck = Some(Instant::now() + Duration::from_millis(1));
            }
        }
    }
    pub fn finish(&mut self) {
        if let Some(mut input) = self.child.stdin.take() {
            self.label = "Transcribing · Esc cancel";
            let _ = input.write_all(b"\n");
        }
    }
    pub fn check(&mut self) -> Option<io::Result<String>> {
        if Instant::now() >= self.deadline {
            return Some(Err(match self.route {
                Some(route) => route.failed("timeout"),
                None => io::Error::other("Helper timed out"),
            }));
        }
        if self.wake.is_some() {
            return None;
        }
        if self.recheck.is_some_and(|t| Instant::now() >= t) {
            self.recheck = None;
        }
        match self.child.try_wait() {
            Ok(None) => None,
            Err(e) => Some(Err(e)),
            Ok(Some(status)) if !status.success() => {
                if let Some(rx) = &self.diagnostic {
                    match rx.try_recv() {
                        Ok(reason) if !reason.is_empty() => {
                            return Some(Err(io::Error::other(reason)));
                        }
                        Err(mpsc::TryRecvError::Empty) => return None,
                        _ => {}
                    }
                }
                Some(Err(match self.route {
                    Some(route) => match status.code() {
                        Some(code) => route.failed(format_args!("exit {code}")),
                        None => route.failed(status),
                    },
                    None => io::Error::other("Helper failed · check command or provider"),
                }))
            }
            Ok(Some(_)) => match self.result.try_recv() {
                Ok(Ok(text)) if self.comment.is_some() && reference::clipped_comment(&text) => {
                    Some(Err(io::Error::other(
                        "Comment unconfirmed · check history before retrying",
                    )))
                }
                Ok(r) => Some(r),
                Err(mpsc::TryRecvError::Empty) => None,
                _ => Some(Err(io::Error::other("Helper output lost"))),
            },
        }
    }
}
// Zero-delimited cumulative hypotheses, then a plain final transcript at
// EOF. A helper that only writes its final text needs no changes.
#[expect(
    clippy::disallowed_types,
    reason = "one bounded recognition update per pipe"
)]
fn read_draft(
    source: impl Read,
    mut update: impl FnMut(String) -> io::Result<()>,
) -> io::Result<String> {
    let mut reader = BufReader::new(source);
    loop {
        let mut frame = Vec::new();
        reader
            .by_ref()
            .take(PROMPT as u64 + 1)
            .read_until(0, &mut frame)?;
        let partial = frame.last() == Some(&0);
        if partial {
            frame.pop();
        }
        if frame.len() > PROMPT {
            return Err(io::Error::other("Dictation exceeds 128 KiB"));
        }
        let text =
            String::from_utf8(frame).map_err(|_| io::Error::other("Invalid UTF-8 in dictation"))?;
        if !partial {
            return Ok(text);
        }
        update(text)?;
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Roost's own commands report a refusal in debug form. Show the reason itself.
fn reason(line: &str) -> &str {
    line.strip_prefix("Error: Custom { kind: Other, error: \"")
        .and_then(|rest| rest.strip_suffix("\" }"))
        .unwrap_or(line)
}

#[test]
fn a_refusal_is_shown_without_its_debug_wrapper() {
    let line = r#"Error: Custom { kind: Other, error: "codex does not offer Touchstone actions" }"#;
    assert_eq!(reason(line), "codex does not offer Touchstone actions");
    for other in [
        "No microphone available",
        r#"Error: Os { code: 2, kind: NotFound, message: "No such file or directory" }"#,
        r#"Error: Custom { kind: Other, error: "cut short"#,
    ] {
        assert_eq!(reason(other), other);
    }
}

#[test]
fn streaming_helper_protocol() {
    let mut seen = false;
    let text = read_draft(&b"hello\0hello\nthere"[..], |draft| {
        assert_eq!(draft, "hello");
        seen = true;
        Ok(())
    })
    .unwrap();
    assert!(seen);
    assert_eq!(text, "hello\nthere");
    assert_eq!(read_draft(&b"plain"[..], |_| panic!()).unwrap(), "plain");
    assert!(read_draft(&b"\xff\0"[..], |_| panic!()).is_err());
    assert!(read_draft(io::repeat(b'x'), |_| panic!()).is_err());
}
