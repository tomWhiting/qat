//! Bounded foreground-client jobs. Pipe workers never hold the terminal
//! or the host lock. The UI polls only while a helper is active.
use crate::model::PROMPT;
use std::{
    io::{self, Read, Write},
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
    Get,
    Copy,
    Status,
}
impl Task {
    pub fn name(self) -> &'static str {
        match self {
            Self::Read => "Speaking · F2 stop",
            Self::Dictate => "Dictating · F3 finish · Esc cancel",
            Self::Get => "Opening message",
            Self::Catalog => "Discovering skills and models",
            Self::Recent => "Reading saved threads",
            Self::Search => "Searching · Esc cancel",
            Self::Status => "Status",
            Self::Copy => "Copying",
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
    child: Child,
    result: Receiver<io::Result<String>>,
    diagnostic: Option<Receiver<String>>,
    deadline: Instant,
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
        turn: &str,
        item: &str,
        text: &str,
        demo: bool,
    ) -> io::Result<Self> {
        let mut cmd = match task {
            Task::Catalog | Task::Recent | Task::Get | Task::Search => {
                let mut c = Command::new(std::env::current_exe()?);
                if demo {
                    c.arg("--demo");
                }
                if task == Task::Catalog {
                    c.arg("catalog").arg(slot.to_string());
                } else if task == Task::Recent {
                    c.arg("recent");
                } else if task == Task::Get {
                    c.arg("get").arg(slot.to_string()).arg(item).arg(turn);
                } else {
                    c.arg("hits").arg(slot.to_string()).arg(text);
                }
                c
            }
            _ => {
                let (var, default) = match task {
                    Task::Status => ("ROOST_STATUS", ""),
                    Task::Read => ("ROOST_TTS", "/usr/bin/say"),
                    Task::Dictate => ("ROOST_STT", ""),
                    _ => ("ROOST_COPY", "/usr/bin/pbcopy"),
                };
                let program = std::env::var_os(var)
                    .or_else(|| {
                        if task != Task::Dictate {
                            return None;
                        }
                        let helper = std::env::current_exe()
                            .ok()?
                            .with_file_name("roost-dictate");
                        helper.is_file().then(|| helper.into_os_string())
                    })
                    .unwrap_or_else(|| default.into());
                if program.is_empty() {
                    return Err(io::Error::other(match task {
                        Task::Dictate => "Set ROOST_STT or build plugins/dictate",
                        Task::Copy => "Copy disabled by ROOST_COPY",
                        _ => "Speech disabled by ROOST_TTS",
                    }));
                }
                Command::new(program)
            }
        };
        let mut child = cmd
            .env("ROOST_THREAD", thread)
            .env("ROOST_TURN", turn)
            .env("ROOST_ITEM", item)
            .env("ROOST_SLOT", slot.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(if task == Task::Dictate {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .spawn()?;
        let diagnostic = child.stderr.take().map(|mut pipe| {
            let (tx, rx) = mpsc::sync_channel(1);
            std::thread::spawn(move || {
                let mut buf = [0; 512];
                let n = pipe.read(&mut buf).unwrap_or(0);
                let first = String::from_utf8_lossy(&buf[..n]);
                let _ = tx.send(crate::wire::label(first.lines().next().unwrap_or("")));
                let _ = io::copy(&mut pipe, &mut io::sink());
            });
            rx
        });
        let mut output = child.stdout.take().unwrap();
        if task != Task::Dictate {
            let mut input = child.stdin.take().unwrap();
            if !matches!(
                task,
                Task::Search | Task::Catalog | Task::Recent | Task::Get
            ) {
                let data = String::from(text);
                std::thread::spawn(move || {
                    let _ = input.write_all(data.as_bytes());
                });
            }
        }
        let (tx, result) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let max = if task == Task::Status {
                4096
            } else if matches!(task, Task::Catalog | Task::Search) {
                2 * 1024 * 1024
            } else {
                PROMPT
            };
            let mut s = String::new();
            let reply = output
                .by_ref()
                .take(max as u64 + 1)
                .read_to_string(&mut s)
                .and_then(|n| {
                    if n > max {
                        Err(io::Error::other("Helper output too large"))
                    } else {
                        Ok(s)
                    }
                });
            let _ = tx.send(reply);
        });
        Ok(Self {
            task,
            slot,
            child,
            result,
            diagnostic,
            deadline: Instant::now()
                + Duration::from_secs(match task {
                    Task::Read => 1800,
                    Task::Status => 2,
                    _ => 300,
                }),
        })
    }
    pub fn finish(&mut self) {
        if let Some(mut input) = self.child.stdin.take() {
            let _ = input.write_all(b"\n");
        }
    }
    pub fn check(&mut self) -> Option<io::Result<String>> {
        if Instant::now() >= self.deadline {
            return Some(Err(io::Error::other("Helper timed out")));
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
                Some(Err(io::Error::other(
                    "Helper failed · check command or provider",
                )))
            }
            Ok(Some(_)) => match self.result.try_recv() {
                Ok(r) => Some(r),
                Err(mpsc::TryRecvError::Empty) => None,
                _ => Some(Err(io::Error::other("Helper output lost"))),
            },
        }
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
