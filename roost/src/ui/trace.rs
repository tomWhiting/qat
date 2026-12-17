//! Opt-in per-pane flight recorder. Never enqueue prompts, key values,
//! command output, provider identifiers or executable status text.
use super::*;
use std::{
    fs::OpenOptions,
    os::unix::fs::OpenOptionsExt,
    sync::mpsc::{self, SyncSender},
    thread::JoinHandle,
    time::{SystemTime, UNIX_EPOCH},
};

use crate::timings::LIMIT;
#[derive(Default)]
pub(super) struct Recorder {
    sink: Option<Sink>,
    input: Option<Instant>,
    fetch_us: u128,
    wire_bytes: usize,
    wraps: usize,
    wrap_bytes: usize,
    last_wrap: u64,
}

#[expect(
    clippy::disallowed_types,
    reason = "one local filename and a bounded queue of short JSON records"
)]
struct Sink {
    path: String,
    since: Instant,
    queue: SyncSender<String>,
    writer: JoinHandle<io::Result<()>>,
    lost: usize,
    paths: bool,
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one private trace file per toggle, bounded queue and file size"
)]
impl Sink {
    fn open() -> io::Result<Self> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_micros();
        let path = format!(".roost/perf-{stamp}-{}.jsonl", std::process::id());
        let paths = std::env::var("ROOST_TRACE_PATHS").as_deref() == Ok("1");
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&path)?;
        writeln!(
            file,
            r#"{{"event":"start","v":1,"unix_us":{stamp},"paths":{paths}}}"#
        )?;
        let (queue, rx) = mpsc::sync_channel::<String>(1024);
        let writer = std::thread::Builder::new().spawn(move || {
            let mut bytes = 128u64;
            for line in rx {
                bytes += line.len() as u64 + 1;
                if bytes > LIMIT {
                    return Err(io::Error::other("16 MiB recording limit reached"));
                }
                writeln!(file, "{line}")?;
            }
            Ok(())
        })?;
        Ok(Self {
            path,
            since: Instant::now(),
            queue,
            writer,
            lost: 0,
            paths,
        })
    }
    fn push(&mut self, line: String) {
        if self.queue.try_send(line).is_err() {
            self.lost += 1;
        }
    }
    fn finish(self) -> io::Result<String> {
        let _ = self
            .queue
            .send(format!(r#"{{"event":"end","dropped":{}}}"#, self.lost));
        drop(self.queue);
        self.writer
            .join()
            .map_err(|_| io::Error::other("recording writer failed"))??;
        Ok(format!("Saved {} · {} dropped", self.path, self.lost))
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        if let Some(sink) = self.sink.take() {
            let _ = sink.finish();
        }
    }
}

#[expect(
    clippy::disallowed_macros,
    reason = "bounded metadata only while recording"
)]
impl Recorder {
    pub(super) fn active(&self) -> bool {
        self.sink.is_some()
    }
    pub(super) fn start(&self) -> Option<Instant> {
        self.active().then(Instant::now)
    }
    pub(super) fn input(&mut self) {
        if self.active() {
            self.input.get_or_insert_with(Instant::now);
        }
    }
    pub(super) fn fetch(&mut self, start: Option<Instant>, n: usize) {
        if let Some(t) = start {
            self.fetch_us += t.elapsed().as_micros();
            self.wire_bytes += n;
        }
    }
    pub(super) fn wrap(&mut self, id: u64, n: usize) {
        if self.active() {
            self.wraps += 1;
            self.wrap_bytes += n;
            self.last_wrap = id;
        }
    }
    pub(super) fn source(&mut self, slot: usize, id: u64, kind: &str, body: &str) {
        let Some(sink) = self.sink.as_mut() else {
            return;
        };
        let kind = match kind {
            "agent" | "you" | "files" | "tool" | "command" | "web" | "error" | "request" => kind,
            _ => "other",
        };
        // This is the provider's first changed-file label. A shell command
        // is opaque: do not try to reconstruct its file activity from text.
        let file = if sink.paths && kind == "files" {
            body.lines()
                .next()
                .filter(|s| s.len() <= 512)
                .map(crate::json::quote)
        } else {
            None
        };
        sink.push(format!(r#"{{"event":"item","us":{},"slot":{slot},"id":{id},"kind":"{kind}","bytes":{},"first_file":{}}}"#,
            sink.since.elapsed().as_micros(),body.len(),file.as_deref().unwrap_or("null")));
    }
}

#[expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "one small frame record and local notices for a bounded recording"
)]
impl View {
    pub(super) fn toggle_record(&mut self) -> bool {
        if let Some(s) = self.trace.sink.take() {
            self.notice = s
                .finish()
                .unwrap_or_else(|e| format!("Recording stopped · {e}"));
        } else {
            let sink = match Sink::open() {
                Ok(s) => s,
                Err(e) => {
                    self.notice = format!("Cannot record · {e}");
                    return false;
                }
            };
            self.trace = Recorder::default();
            self.trace.sink = Some(sink);
            for (&id, m) in &self.messages {
                self.trace.source(self.slot, id, &m.kind, &m.body);
            }
            self.notice = "Timing capture · Ctrl-K to stop".to_string();
        }
        true
    }
    pub(super) fn frame(&mut self, started: Instant, draw: Instant, end: Instant, focus: bool) {
        let t = &mut self.trace;
        let Some(s) = t.sink.as_mut() else { return };
        let (first, offset) = self.targets.first().map_or((0, 0), |r| (r.2, r.3));
        let last = self.targets.last().map_or(0, |r| r.2);
        let input = t
            .input
            .take()
            .map(|v| end.duration_since(v).as_micros().to_string());
        s.push(format!(concat!(
            r#"{{"event":"frame","us":{},"slot":{},"rev":{},"focus":{},"cols":{},"rows":{},"items":{},"clipped":{},"first":{},"offset":{},"last":{},"#,
            r#""input_us":{},"frame_us":{},"draw_us":{},"fetch_us":{},"wire_bytes":{},"wrapped":{},"wrap_bytes":{},"last_wrap":{},"dropped":{}}}"#),
            end.duration_since(s.since).as_micros(),self.slot,self.rev,focus,self.pointer.w,self.pointer.h,self.messages.len(),self.clipped,first,offset,last,
            input.as_deref().unwrap_or("null"),end.duration_since(started).as_micros(),end.duration_since(draw).as_micros(),t.fetch_us,t.wire_bytes,t.wraps,t.wrap_bytes,t.last_wrap,s.lost));
        t.fetch_us = 0;
        t.wire_bytes = 0;
        t.wraps = 0;
        t.wrap_bytes = 0;
        t.last_wrap = 0;
        if s.writer.is_finished() {
            self.toggle_record();
        }
    }
}
