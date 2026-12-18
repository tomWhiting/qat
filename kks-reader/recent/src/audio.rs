//! Devices live in the renderer. Only recognition can fall behind capture.
use std::io::{self, Write};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant, SystemTime};

use voicecore::audio::{BandLimited, Frame, SampleRate};
use voicecore::ears::transcribe::whisper::native::{Transcript, Whisper};
use voicecore::ears::{Block, BlockReceiver, Capture, QUEUE, block_line};
use voicecore::mouth::{Playback, Ring, RingBounds, SpanId};

use crate::timeline::{History, RATE};

pub struct Mic {
    device: Capture,
    blocks: BlockReceiver,
    next: u64,
    mono: Instant,
    wall: SystemTime,
}

impl Mic {
    pub fn start() -> Result<Self, String> {
        Self::named(None)
    }

    pub fn name(&self) -> &str { self.device.device() }

    pub fn named(name: Option<&str>) -> Result<Self, String> {
        let (send, blocks) = block_line(QUEUE);
        let device = Capture::open(name, send).map_err(|e| e.to_string())?;
        let mono = Instant::now();
        let wall = SystemTime::now();
        Ok(Self { device, blocks, mono, wall, next: 0 })
    }

    pub fn drain(&mut self, history: &mut History) -> Result<(), String> {
        for _ in 0..QUEUE {
            match self.blocks.try_recv() {
                Ok(Block::Audio(samples, _, at)) if at == self.next => {
                    let offset = Duration::from_micros(at * 1_000_000 / RATE);
                    self.next += samples.len() as u64;
                    history.push(&samples, self.mono + offset, self.wall + offset);
                    self.device.recycle(samples);
                }
                Ok(Block::Audio(..)) => return Err("Input gap · mic stopped".into()),
                Ok(Block::Failed(e)) => return Err(e),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(_) => return Err("Input disconnected".into()),
            }
        }
        if self.device.counts().dropped() > 0 {
            return Err("Input lost · mic stopped".into());
        }
        Ok(())
    }
}

type Job = (u64, Vec<f32>);

pub struct Recognition {
    send: mpsc::SyncSender<Job>,
    result: mpsc::Receiver<Result<Transcript, String>>,
    pub wake: io::PipeReader,
    busy: bool,
    next: u64,
    pub through: u64,
}

impl Recognition {
    pub fn new(path: PathBuf, next: u64) -> io::Result<Self> {
        let (wake, mut notify) = io::pipe()?;
        let (send, input) = mpsc::sync_channel::<Job>(1);
        let (output, result) = mpsc::sync_channel(1);
        std::thread::Builder::new().spawn(move || {
            // Publish first. The pipe only signals readiness, never speech.
            let mut publish = |result| output.send(result).is_ok() && notify.write_all(&[1]).is_ok();
            let model = match Whisper::load(&path) {
                Ok(model) => model,
                Err(e) => {
                    publish(Err(e.to_string()));
                    return;
                }
            };
            for (at, samples) in input {
                let frame = Frame { at, samples: &samples, rate: SampleRate::DECODE };
                let read = model.transcribe(frame).map_err(|e| e.to_string());
                drop(samples);
                if !publish(read) {
                    break;
                }
            }
        })?;
        Ok(Self { send, result, wake, busy: false, next, through: next })
    }

    pub fn advance(&mut self, history: &mut History, live: bool) -> Result<(), String> {
        match self.result.try_recv() {
            Ok(read) => {
                self.busy = false;
                let transcript = read?;
                self.through = transcript.end;
                let first = history.first();
                // Never reintroduce expired text via a late result.
                if transcript.start >= first && transcript.end <= history.end {
                    history.words.extend(transcript.words);
                }
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(_) => return Err("Recognition stopped".into()),
        }
        if self.busy {
            return Ok(());
        }
        self.next = self.next.max(history.first());
        let boundary = history.breaks.iter().copied().find(|at| *at > self.next);
        let end = boundary.unwrap_or(history.end).min(self.next + RATE * 5);
        if end - self.next < RATE * 5 && boundary.is_none() && live {
            return Ok(());
        }
        if end - self.next > 200 {
            let job = (self.next, history.floats(self.next..end));
            self.send.try_send(job).map_err(|_| "Recognition unavailable")?;
            self.busy = true;
        } else if end > self.next {
            // Voicecore's reflected input pad requires at least 201 samples.
            // This trailing fraction remains in the WAV. No decode is pending.
            self.through = end;
        }
        self.next = end;
        Ok(())
    }
}

const SPAN: SpanId = SpanId(1);

pub struct Player {
    device: Playback,
    ring: Arc<Ring>,
    convert: BandLimited,
    span: Range<u64>,
    next: u64,
}

impl Player {
    pub fn start(history: &History, span: Range<u64>) -> Result<Self, String> {
        let ring = Arc::new(Ring::new(
            Arc::default(), Arc::default(),
            RingBounds { queued_samples: 24_000, blocks: 6 }, 4800,
        ));
        ring.reserve(SPAN, Arc::from(""), 0, 0);
        let convert = BandLimited::new(SampleRate::DECODE, SampleRate::SYNTH)
            .map_err(|e| format!("Replay converter: {e:?}"))?;
        let device = Playback::open(None, ring.clone()).map_err(|e| e.to_string())?;
        let mut player = Self { device, ring, convert, next: span.start, span };
        player.fill(history)?;
        Ok(player)
    }

    fn fill(&mut self, history: &History) -> Result<(), String> {
        while self.next < self.span.end && self.ring.queued_samples() < 16_000 {
            let end = self.span.end.min(self.next + RATE / 5);
            let mut out = Vec::new();
            self.convert.process_into(&history.floats(self.next..end), &mut out);
            if end == self.span.end {
                self.convert.finish(&mut out);
            }
            if !out.is_empty() && !self.ring.push(SPAN, out) {
                return Err("Playback queue refused audio".into());
            }
            self.next = end;
            if end == self.span.end {
                self.ring.end(SPAN);
            }
        }
        Ok(())
    }

    pub fn advance(&mut self, history: &History) -> Result<(u64, bool), String> {
        self.device.check().map_err(|e| e.to_string())?;
        let progress = self.ring.sound(SPAN).ok_or("Playback span lost")?;
        let at = self.span.start + progress.played * RATE / 24_000;
        if at < history.first() {
            return Err("Playback position expired".into());
        }
        if progress.closed {
            return Ok((self.span.end, true));
        }
        self.fill(history)?;
        Ok((at.min(self.span.end), false))
    }
}
