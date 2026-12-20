//! Non-terminal host. The first line is a JSON string or a text and prompt object. Subsequent lines
//! are controls. A closed input ends the take, including while paused.
use super::*;
use kks_reader::json::Json;
use kks_reader::reader::{Command, Reader};
use kks_reader::rendition::{Rendition, State};
use kks_reader::transform::{Instructions, Produced, ScriptLine, produce};
use std::io::BufRead;
use std::sync::mpsc;
use std::time::Duration;

fn send(message: Json) -> io::Result<()> {
    let mut line = String::new();
    message.write(&mut line);
    let mut out = io::stdout().lock();
    writeln!(out, "{line}")?;
    out.flush()
}

pub fn history() -> io::Result<ExitCode> {
    for entry in kks_reader::messages::entries()?.into_iter().take(200) {
        if let Some(path) = entry.path.to_str() {
            send(Json::obj(vec![
                ("path", Json::text(path)),
                ("label", Json::text(&entry.label)),
            ]))?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

enum Event {
    Input(Command),
    Paused(bool),
    Seek(u64),
    Listen(Point),
    Stop,
    Speech(Produced),
}

#[derive(Clone, Copy)]
enum Point {
    Source(usize),
    Spoken(usize, usize),
}

impl Point {
    fn parse(text: &str) -> Option<Self> {
        if let Some(offset) = text.strip_prefix("from ") {
            return Some(Self::Source(offset.parse().ok()?));
        }
        let (sentence, offset) = text.strip_prefix("listen ")?.split_once(' ')?;
        Some(Self::Spoken(sentence.parse().ok()?, offset.parse().ok()?))
    }

    // Both offsets are UTF-8. Only direct speech has byte-aligned source
    // words. For a rewrite prefer a specific citation to a combined one.
    fn time(self, doc: &Document, rendition: &Rendition) -> Option<u64> {
        let lines = &rendition.sentences;
        let (line, offset) = match self {
            Self::Spoken(i, offset) => (lines.get(i)?, offset),
            Self::Source(byte) => {
                if let Some((line, start)) = lines.iter().find_map(|line| {
                    let span = line.source.as_ref()?;
                    span.contains(&byte).then_some((line, span.start))
                }) {
                    (line, byte - start)
                } else {
                    let block = doc.blocks.iter().find(|b| b.span.contains(&byte))?;
                    return lines
                        .iter()
                        .filter(|line| line.source.is_none() && line.refs.contains(&block.id))
                        .min_by_key(|line| line.refs.len())?
                        .timing
                        .as_ref()
                        .map(|t| t.start_ms);
                }
            }
        };
        if offset >= line.text.len() || !line.text.is_char_boundary(offset) {
            return None;
        }
        let timing = line.timing.as_ref()?;
        Some(
            timing
                .words
                .iter()
                .find(|word| word.range.end > offset)
                .or_else(|| timing.words.last())
                .map_or(timing.start_ms, |word| word.start_ms),
        )
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "Move the decoded selection into Document without copying its bounded UTF-8 buffer"
)]
fn selection_document(text: String, mode: PromptMode) -> Document {
    let segmenter: &dyn Segmenter = match mode {
        PromptMode::Summary | PromptMode::KeyPoints => &kks_reader::transform::Passages,
        _ => &Markdown,
    };
    Document::new("Selection", text.into_bytes(), segmenter)
}

pub fn prompts() -> io::Result<ExitCode> {
    let encode = |p: Instructions| {
        Json::obj(vec![
            ("system", Json::Str(p.system)),
            ("task", Json::Str(p.task)),
        ])
    };
    send(Json::obj(vec![
        ("full", encode(Instructions::for_mode(PromptMode::Full))),
        (
            "summary",
            encode(Instructions::for_mode(PromptMode::Summary)),
        ),
        (
            "key-points",
            encode(Instructions::for_mode(PromptMode::KeyPoints)),
        ),
        ("dictation", encode(Instructions::dictation())),
    ]))?;
    Ok(ExitCode::SUCCESS)
}

fn request(line: &str) -> io::Result<(String, Option<Instructions>)> {
    let value = Json::parse(line).map_err(fail)?;
    let (text, instructions) = if let Json::Str(text) = value {
        (text, None)
    } else {
        let field = |key| {
            value
                .get(key)
                .and_then(Json::str)
                .ok_or_else(|| fail(format!("Missing {key}")))
        };
        let system = field("system")?;
        let task = field("task")?;
        if system.trim().is_empty()
            || system.contains('\0')
            || system.len() > 32768
            || task.len() > 16384
        {
            return Err(fail("Check the system prompt (32 KiB) and task (16 KiB)"));
        }
        (
            field("text")?.to_owned(),
            Some(Instructions {
                system: system.into(),
                task: task.into(),
            }),
        )
    };
    if text.trim().is_empty() || text.len() > 65536 {
        return Err(fail("Select 1 to 65536 bytes to read"));
    }
    Ok((text, instructions))
}

fn sentence(doc: &Document, line: &ScriptLine) -> io::Result<()> {
    // Preserve each cited block independently. A summary
    // can skip whole sections or return to an earlier one.
    // Direct readings need the full sentence (or table row) independently
    // of the exact word, which moves as the playback clock advances.
    let cited = line
        .refs
        .iter()
        .filter(|_| line.source.is_none())
        .filter_map(|&id| doc.index(id))
        .map(|i| &doc.blocks[i].span);
    let sources = line
        .source
        .iter()
        .chain(cited)
        .map(|span| {
            Json::obj(vec![
                ("offset", Json::int(span.start as u64)),
                ("length", Json::int(span.len() as u64)),
            ])
        })
        .collect();
    send(Json::obj(vec![
        ("spoken", Json::text(&line.text)),
        ("sources", Json::Arr(sources)),
    ]))
}

// Keep unconfirmed words out of playback, citations and replay. The UI
// replaces this bounded tail on each update and clears it on a sentence.
fn partial(text: &str) -> io::Result<()> {
    let at = text.ceil_char_boundary(text.len().saturating_sub(1024));
    send(Json::obj(vec![("draft", Json::text(&text[at..]))]))
}

// The model can finish a passage while the engine is still speaking the
// previous one. Publish complete sentences immediately, then queue bounded
// work for the existing synthesis loop in exactly the same order.
struct Ahead(
    mpsc::Receiver<ScriptLine>,
    std::thread::JoinHandle<io::Result<kks_reader::transform::Outcome>>,
);

impl Ahead {
    fn start(doc: Document, mode: PromptMode, mut model: Box<dyn Transformer>) -> Self {
        let (send_line, lines) = mpsc::sync_channel(32);
        let task = std::thread::spawn(move || {
            let mut budget = 4 * 1024 * 1024_usize;
            model.transform_live(
                &doc,
                mode,
                &mut |line| {
                    budget = budget
                        .checked_sub(line.text.len() + 40 + 48 * line.refs.len())
                        .ok_or_else(|| fail("Spoken script exceeds the replay limit"))?;
                    sentence(&doc, &line)?;
                    send_line
                        .send(line)
                        .map_err(|_| io::ErrorKind::BrokenPipe.into())
                },
                &mut partial,
            )
        });
        Self(lines, task)
    }
}

struct Queued(Option<Ahead>);

impl Transformer for Queued {
    fn describe(&self) -> String {
        "Desktop speech queue".into()
    }
    fn provider(&self) -> Option<String> {
        None
    }
    fn transform(
        &mut self,
        _: &Document,
        _: PromptMode,
        emit: kks_reader::transform::Emit,
    ) -> io::Result<kks_reader::transform::Outcome> {
        let Ahead(lines, task) = self.0.take().ok_or_else(|| fail("Already read"))?;
        for line in lines {
            emit(line)?;
        }
        task.join().map_err(|_| fail("Reader stream stopped"))?
    }
}

// The control pipe is the lifetime of the preview. A revised or dismissed
// preview must be able to stop the provider even if it has emitted nothing.
fn preview(doc: &Document, mut rewrite: Box<dyn Transformer>, live: bool) -> io::Result<ExitCode> {
    std::thread::spawn(|| {
        let mut byte = [0];
        let _ = io::stdin().read(&mut byte);
        kks_reader::native::cancel_jobs();
    });
    let mut count = 0;
    let outcome = rewrite.transform_live(
        doc,
        PromptMode::Full,
        &mut |line| {
            if line.refs.is_empty() || !line.flags.is_empty() {
                return Err(fail("Rewrite omitted a source link"));
            }
            count += 1;
            sentence(doc, &line)
        },
        &mut |text| if live { partial(text) } else { Ok(()) },
    )?;
    if count == 0 || !outcome.complete || !outcome.flags.is_empty() {
        return Err(fail(
            "Incomplete rewrite. Check the source tags in the prompt.",
        ));
    }
    Ok(ExitCode::SUCCESS)
}

// The desktop already has the text it displayed. If the audio process
// disappears, use those exact sentences and links, never a new model job.
struct Replay(Vec<ScriptLine>);

impl Replay {
    fn parse(doc: &Document, data: &str) -> io::Result<Self> {
        let lines = Json::parse(data).map_err(fail)?;
        let rows = lines
            .arr()
            .filter(|r| !r.is_empty() && r.len() <= 16384)
            .ok_or_else(|| fail("Missing or oversized spoken script"))?;
        let mut script = Vec::with_capacity(rows.len());
        for row in rows {
            let text = row
                .get("spoken")
                .and_then(Json::str)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| fail("Missing spoken sentence"))?;
            let mut refs = Vec::new();
            for span in row
                .get("sources")
                .and_then(Json::arr)
                .ok_or_else(|| fail("Missing links"))?
            {
                let number = |name| {
                    span.get(name)
                        .and_then(Json::u64)
                        .and_then(|n| usize::try_from(n).ok())
                        .ok_or_else(|| fail("Invalid link"))
                };
                let start = number("offset")?;
                let length = number("length")?;
                let i = doc
                    .blocks
                    .binary_search_by_key(&start, |b| b.span.start)
                    .map_err(|_| fail("Unknown source passage"))?;
                if doc.blocks[i].span.len() != length {
                    return Err(fail("Source passage changed"));
                }
                refs.push(doc.blocks[i].id);
            }
            script.push(ScriptLine {
                text: text.into(),
                refs,
                flags: Vec::new(),
                source: None,
            });
        }
        Ok(Self(script))
    }
}

impl Transformer for Replay {
    fn describe(&self) -> String {
        "Spoken transcript".into()
    }

    fn provider(&self) -> Option<String> {
        None
    }

    fn transform(
        &mut self,
        _: &Document,
        _: PromptMode,
        emit: kks_reader::transform::Emit,
    ) -> io::Result<kks_reader::transform::Outcome> {
        for line in self.0.drain(..) {
            emit(line)?;
        }
        Ok(kks_reader::transform::Outcome {
            complete: true,
            flags: Vec::new(),
        })
    }
}

pub fn read(args: &Args) -> io::Result<ExitCode> {
    let mut line = String::new();
    io::stdin()
        .lock()
        .take(6 * (65536 + 32768 + 16384) + 128)
        .read_line(&mut line)?;
    let (text, custom) = request(&line)?;
    let live = args.get("live-preview").is_some() && args.get("replay").is_none();
    if args.get("text-only").is_some() {
        if args.get("consent") == Some("no") {
            return Err(fail("Dictation rewrite disabled"));
        }
        let doc = selection_document(text, PromptMode::Summary);
        let instructions = custom.unwrap_or_else(Instructions::dictation);
        return preview(
            &doc,
            transformer(args, PromptMode::Full, Some(instructions))?,
            live,
        );
    }
    let requested = mode(args, "mode", PromptMode::Direct)?;
    let (doc, mut job) = if args.get("replay").is_some() {
        let doc = selection_document(text, requested);
        line.clear();
        io::stdin()
            .lock()
            .take(4 * 1024 * 1024 + 1)
            .read_line(&mut line)?;
        if line.len() > 4 * 1024 * 1024 || !line.ends_with('\n') {
            return Err(fail("Incomplete or oversized spoken script"));
        }
        let transformer = Box::new(Replay::parse(&doc, &line)?);
        (
            doc,
            Job {
                mode: requested,
                transformer,
                engine: engine(args)?,
            },
        )
    } else {
        let job = configured_job(args, requested, custom)?;
        (selection_document(text, job.mode), job)
    };
    let mut reader = Reader::new(doc.clone(), player(args)?, 24, 80);
    let index = reader.begin(Rendition::new(
        job.mode,
        job.transformer.describe(),
        job.engine.describe(),
    ));
    let (tx, rx) = mpsc::sync_channel(4);
    let input = tx.clone();
    std::thread::spawn(move || {
        let mut lines = io::stdin().lock();
        loop {
            let mut line = String::new();
            let action = match lines.by_ref().take(32).read_line(&mut line) {
                Ok(1..=31) => match line.trim() {
                    "stop" => {
                        if input.send(Event::Stop).is_err() {
                            return;
                        }
                        continue;
                    }
                    command if command.starts_with("from ") || command.starts_with("listen ") => {
                        let Some(point) = Point::parse(command) else {
                            continue;
                        };
                        if input.send(Event::Listen(point)).is_err() {
                            return;
                        }
                        continue;
                    }
                    state @ ("hold" | "resume") => {
                        if input.send(Event::Paused(state == "hold")).is_err() {
                            return;
                        }
                        continue;
                    }
                    "pause" => Command::TogglePause,
                    "back" => Command::ScrubBack,
                    "forward" => Command::ScrubForward,
                    command if command.starts_with("seek ") => {
                        if let Ok(ms) = command[5..].parse::<u64>() {
                            if input.send(Event::Seek(ms)).is_err() {
                                return;
                            }
                            continue;
                        }
                        Command::Quit
                    }
                    _ => Command::Quit,
                },
                _ => Command::Quit,
            };
            let quit = matches!(action, Command::Quit);
            if input.send(Event::Input(action)).is_err() || quit {
                return;
            }
        }
    });
    let ahead = live && job.mode != PromptMode::Direct;
    if ahead {
        job.transformer = Box::new(Queued(Some(Ahead::start(
            doc.clone(),
            job.mode,
            job.transformer,
        ))));
    }
    std::thread::spawn(move || {
        produce(
            &doc,
            job.mode,
            &mut *job.transformer,
            &mut *job.engine,
            &mut |part| {
                let _ = tx.send(Event::Speech(part));
            },
        );
    });
    let result = play(&mut reader, index, rx, args.get("retain").is_some(), ahead);
    kks_reader::native::cancel_jobs();
    reader.close();
    result.map(|()| ExitCode::SUCCESS)
}

fn resume(reader: &mut Reader, ms: u64) {
    reader.seek(ms);
    if reader.paused() {
        reader.apply(Command::TogglePause);
    }
}

fn notice(text: &str) -> io::Result<()> {
    send(Json::obj(vec![("notice", Json::text(text))]))
}

fn unavailable() -> io::Result<()> {
    notice("No audio for this passage in this reading.")
}

// The desktop keeps one bounded rendition in memory. Release the audio
// device and temporary WAV files at rest. EOF on the control pipe always
// releases this process, including when the app exits unexpectedly.
fn parked(reader: &mut Reader, rx: &mpsc::Receiver<Event>, partial: bool) -> io::Result<bool> {
    reader.close();
    send(Json::obj(vec![
        ("idle", Json::Bool(true)),
        ("partial", Json::Bool(partial)),
    ]))?;
    while let Ok(event) = rx.recv() {
        let target = match event {
            Event::Input(Command::Quit) => break,
            Event::Listen(point) => {
                let Some(at) = point.time(&reader.doc, &reader.renditions[0]) else {
                    unavailable()?;
                    continue;
                };
                at
            }
            Event::Seek(ms) => ms,
            Event::Input(Command::TogglePause | Command::Restart) => 0,
            _ => continue,
        };
        // Reuse the same restore path as saved audio, without writing a
        // session, re-running the provider or synthesising any sentences.
        let cached = std::mem::take(&mut reader.renditions);
        reader.restore(cached, 0, vec![target]);
        reader.apply(Command::TogglePause);
        return Ok(true);
    }
    Ok(false)
}

fn play(
    reader: &mut Reader,
    index: usize,
    rx: mpsc::Receiver<Event>,
    retain: bool,
    ahead: bool,
) -> io::Result<()> {
    let mut previous = None;
    let mut partial = false;
    let mut pending: Option<(Point, bool)> = None;
    loop {
        reader.tick();
        if let Some((_, reason)) = &reader.failure {
            return Err(fail(reason.clone()));
        }
        let complete = partial || matches!(reader.renditions[index].state, State::Complete);
        if let Some((point, was_paused)) = pending {
            if let Some(at) = point.time(&reader.doc, &reader.renditions[index]) {
                pending = None;
                notice("")?;
                resume(reader, at);
                previous = None;
            } else if complete {
                pending = None;
                unavailable()?;
                if !was_paused && reader.paused() {
                    reader.apply(Command::TogglePause);
                }
            }
        }
        let rendition = &reader.renditions[index];
        let end = reader.generated_ms();
        if complete && reader.pos_ms >= end {
            if !retain || end == 0 || !parked(reader, &rx, partial)? {
                return Ok(());
            }
            previous = None;
            continue;
        }
        if !partial && let State::Interrupted(reason) = &rendition.state {
            return Err(fail(reason.clone()));
        }
        let now = reader.now();
        let current = now.sentence.and_then(|i| rendition.sentences.get(i));
        let word = current.and_then(|sentence| {
            let w = now.word.filter(|_| now.exact)?;
            sentence.timing.as_ref()?.words.get(w)
        });
        let mut source_word = false;
        // Send only real source spans. A spoken table row can differ from its
        // Markdown, in which case the entire row is the narrowest proven span.
        let range = current.and_then(|sentence| {
            let Some(source) = sentence.source.clone() else {
                // A paraphrase has no literal word alignment. Highlight a
                // single cited block only when its identity is unambiguous.
                let [id] = sentence.refs.as_slice() else {
                    return None;
                };
                return reader
                    .doc
                    .blocks
                    .iter()
                    .find(|b| b.id == *id)
                    .map(|b| b.span.clone());
            };
            if let Some(word) = word
                && reader.doc.bytes.get(source.clone()) == Some(sentence.text.as_bytes())
            {
                source_word = true;
                return Some(source.start + word.range.start..source.start + word.range.end);
            }
            Some(source)
        });
        let start = range.as_ref().map_or(0, |r| r.start);
        let length = range.map_or(0, |r| r.len());
        let spoken = current.map(|s| word.map_or(0..s.text.len(), |w| w.range.clone()));
        let state = (
            start,
            length,
            now.pos_ms / 1000,
            end,
            reader.paused(),
            now.sentence,
            now.word,
            word.is_some(),
            source_word,
        );
        if previous != Some(state) {
            send(Json::obj(vec![
                ("offset", Json::int(start as u64)),
                ("length", Json::int(length as u64)),
                ("ms", Json::int(now.pos_ms)),
                ("total", Json::int(end)),
                ("paused", Json::Bool(reader.paused())),
                ("exactWord", Json::Bool(word.is_some())),
                ("sourceWord", Json::Bool(source_word)),
                (
                    "sentence",
                    now.sentence.map_or(Json::Null, |i| Json::int(i as u64)),
                ),
                (
                    "spokenOffset",
                    Json::int(spoken.as_ref().map_or(0, |r| r.start as u64)),
                ),
                (
                    "spokenLength",
                    Json::int(spoken.map_or(0, |r| r.len() as u64)),
                ),
            ]))?;
            previous = Some(state);
        }
        let event = match reader.next_deadline_ms() {
            Some(ms) => match rx.recv_timeout(Duration::from_millis(ms.clamp(16, 200))) {
                Ok(value) => value,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(_) => return Ok(()),
            },
            None => match rx.recv() {
                Ok(value) => value,
                Err(_) => return Ok(()),
            },
        };
        if !matches!(event, Event::Speech(_)) && pending.is_some() {
            notice("")?;
        }
        match event {
            Event::Stop => {
                if !retain || end == 0 {
                    return Ok(());
                }
                if !complete {
                    partial = true;
                    kks_reader::native::cancel_jobs();
                }
                if !parked(reader, &rx, partial)? {
                    return Ok(());
                }
                pending = None;
                previous = None;
            }
            Event::Listen(point) => {
                let was_paused = pending
                    .take()
                    .map_or_else(|| reader.paused(), |(_, paused)| paused);
                if let Some(at) = point.time(&reader.doc, rendition) {
                    resume(reader, at);
                    previous = None;
                } else if complete {
                    unavailable()?;
                } else {
                    if !reader.paused() {
                        reader.apply(Command::TogglePause);
                    }
                    pending = Some((point, was_paused));
                    notice("Waiting for this passage…")?;
                }
            }
            Event::Seek(ms) => {
                if matches!(pending.take(), Some((_, false))) {
                    resume(reader, ms);
                } else {
                    reader.seek(ms);
                }
                previous = None;
            }
            Event::Paused(paused) => {
                pending = None;
                if reader.paused() != paused {
                    reader.apply(Command::TogglePause);
                }
            }
            Event::Input(Command::Quit) => return Ok(()),
            Event::Input(command) => {
                pending = None;
                reader.apply(command);
            }
            Event::Speech(_) if partial => continue,
            Event::Speech(part) => {
                // A malformed final event cannot retract already delivered
                // sentences. Drain the audio and park it for local replay,
                // without ever marking an unconfirmed rewrite complete.
                if retain && end > 0 {
                    let interrupted = match &part {
                        Produced::Failed {
                            stage: "rewrite",
                            reason,
                        } => Some(reason.clone()),
                        Produced::Done(outcome) if !outcome.complete => Some(
                            outcome
                                .flags
                                .last()
                                .cloned()
                                .unwrap_or_else(|| "Incomplete reply".into()),
                        ),
                        _ => None,
                    };
                    if let Some(reason) = interrupted {
                        reader.renditions[index].state = State::Interrupted(reason);
                        partial = true;
                        notice("Rewrite interrupted. Playing the audio received.")?;
                        continue;
                    }
                }
                if let Produced::Spoken(_, audio) = &part
                    && rendition.pcm.len().saturating_add(audio.audio.len()) > 128 * 1024 * 1024
                {
                    return Err(fail(
                        "Reading reached the audio limit. Select a shorter passage.",
                    ));
                }
                // Send each spoken sentence once. Word ranges in later clock
                // events address its UTF-8, independent of the source document.
                if !ahead && let Produced::Pending(line) = &part {
                    sentence(&reader.doc, line)?;
                }
                reader.ingest(index, part);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kks_reader::document::BlockId;

    #[test]
    fn reader_can_receive_two_linked_sentences_before_synthesis_consumes_one() {
        let doc = selection_document("First. Second.".into(), PromptMode::Summary);
        let model = Model(Scripted {
            deltas: vec![
                "<p from=\"1\">First".into(),
                ".</p><p from=\"2\">Sec".into(),
                "ond.</p>".into(),
            ],
            ..Scripted::default()
        });
        let Ahead(lines, task) = Ahead::start(doc, PromptMode::Summary, Box::new(model));
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while !task.is_finished() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(task.is_finished(), "preview blocked behind audio");
        assert!(task.join().unwrap().unwrap().complete);
        let rows = lines.into_iter().collect::<Vec<_>>();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].text, "First.");
        assert_eq!(rows[1].text, "Second.");
        assert_ne!(rows[0].refs, rows[1].refs);
        assert_eq!(rows[1].refs.len(), 1);
    }

    #[test]
    fn custom_request_replaces_both_prompts_without_losing_source_boundaries() {
        let (text, custom) =
            request(r#"{"text":"Café & tea. Next.","system":"Use this alone.","task":""}"#)
                .unwrap();
        let doc = selection_document(text, PromptMode::Summary);
        let p = custom.unwrap().request(&doc, PromptMode::Summary);
        assert_eq!(p.system, "Use this alone.");
        assert_eq!(
            p.user,
            "<source_text>\n<b id=\"1\" kind=\"paragraph\">Café &amp; tea.</b>\n<b id=\"2\" kind=\"paragraph\">Next.</b>\n</source_text>\n"
        );
        assert!(request(r#"{"text":"Hi","system":"  ","task":"ignored"}"#).is_err());
        assert!(request(r#"{"text":"Hi","system":"first\u0000second","task":""}"#).is_err());
        assert!(request(r#""plain""#).unwrap().1.is_none());
        assert!(
            request(&format!(
                r#"{{"text":"Hi","system":"{}","task":""}}"#,
                "x".repeat(32769)
            ))
            .is_err()
        );
    }

    #[test]
    fn listen_uses_spoken_word_times_across_utf8_and_table_cells() {
        use kks_reader::{clock::VirtualClock, speech::Synthetic, transform::Direct};
        let text = "Café station.\n\n| Route | Destination |\n| --- | --- |\n| Ferry | Town |";
        let doc = selection_document(text.into(), PromptMode::Direct);
        let mut reader = Reader::new(doc.clone(), Box::new(VirtualClock::default()), 24, 80);
        let index = reader.begin(Rendition::new(
            PromptMode::Direct,
            String::new(),
            String::new(),
        ));
        produce(
            &doc,
            PromptMode::Direct,
            &mut Direct,
            &mut Synthetic::new(true),
            &mut |part| {
                reader.ingest(index, part);
            },
        );
        let r = &reader.renditions[index];
        let second = r.sentences[0].timing.as_ref().unwrap().words[1].start_ms;
        for command in ["listen 0 6", "from 6"] {
            assert_eq!(Point::parse(command).unwrap().time(&doc, r), Some(second));
        }
        let last = r.sentences.last().unwrap().timing.as_ref().unwrap();
        assert_eq!(r.sentences.len(), 3);
        assert_eq!(
            Point::Source(text.find("Town").unwrap()).time(&doc, r),
            Some(last.words[1].start_ms)
        );
        assert_eq!(Point::Spoken(0, 4).time(&doc, r), None);
        assert_eq!(Point::Source(text.len()).time(&doc, r), None);
        assert_eq!(Point::Spoken(99, 0).time(&doc, r), None);
        assert!(Point::parse("listen 0 -3").is_none());
    }

    #[test]
    fn condensed_readings_address_sentences_and_table_rows_individually() {
        let text = "First café. Separate matter! Last point.\r\n\r\nName | Time\r\n--- | ---\r\nBus | 10\r\nFerry | 8";
        for mode in [PromptMode::Summary, PromptMode::KeyPoints] {
            let doc = selection_document(text.into(), mode);
            assert_eq!(doc.bytes, text.as_bytes());
            let body: Vec<_> = doc
                .blocks
                .iter()
                .map(|b| std::str::from_utf8(doc.raw(b)).unwrap())
                .collect();
            assert_eq!(
                body,
                [
                    "First café.",
                    "Separate matter!",
                    "Last point.",
                    "Name | Time",
                    "Bus | 10",
                    "Ferry | 8"
                ]
            );
            assert_eq!(doc.ids(), (1..=6).map(BlockId).collect::<Vec<_>>());
        }
        for mode in [PromptMode::Full, PromptMode::Direct] {
            assert_eq!(selection_document(text.into(), mode).blocks.len(), 2);
        }
    }
}
