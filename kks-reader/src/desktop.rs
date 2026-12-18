//! Non-terminal host. The first line is a JSON string. Subsequent lines
//! are controls. A closed input ends the take, including while paused.
use super::*;
use kks_reader::json::Json;
use kks_reader::reader::{Command, Reader};
use kks_reader::rendition::{Rendition, State};
use kks_reader::transform::{Produced, produce};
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

pub fn read(args: &Args) -> io::Result<ExitCode> {
    let mut line = String::new();
    io::stdin()
        .lock()
        .take(6 * 65536 + 4)
        .read_line(&mut line)?;
    let Json::Str(text) = Json::parse(&line).map_err(fail)? else {
        return Err(fail("Expected text"));
    };
    if text.trim().is_empty() || text.len() > 65536 {
        return Err(fail("Select 1 to 65536 bytes to read"));
    }
    let mut job = job(args, mode(args, "mode", PromptMode::Direct)?)?;
    let doc = selection_document(text, job.mode);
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
    let result = play(&mut reader, index, rx, args.get("retain").is_some());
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
        if let State::Interrupted(reason) = &rendition.state {
            return Err(fail(reason.clone()));
        }
        let now = reader.now();
        // Send only real source spans. A spoken table row can differ from its
        // Markdown, in which case the entire row is the narrowest proven span.
        let range = now.sentence.and_then(|i| {
            let sentence = rendition.sentences.get(i)?;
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
            if now.exact
                && reader.doc.bytes.get(source.clone()) == Some(sentence.text.as_bytes())
                && let Some(word) = now
                    .word
                    .and_then(|w| sentence.timing.as_ref()?.words.get(w))
            {
                return Some(source.start + word.range.start..source.start + word.range.end);
            }
            Some(source)
        });
        let start = range.as_ref().map_or(0, |r| r.start);
        let length = range.map_or(0, |r| r.len());
        let spoken = now.sentence.and_then(|i| {
            let sentence = rendition.sentences.get(i)?;
            let word = now
                .word
                .filter(|_| now.exact)
                .and_then(|w| sentence.timing.as_ref()?.words.get(w));
            Some(word.map_or(0..sentence.text.len(), |w| w.range.clone()))
        });
        let state = (
            start,
            length,
            now.pos_ms / 1000,
            end,
            reader.paused(),
            now.sentence,
            now.word,
        );
        if previous != Some(state) {
            send(Json::obj(vec![
                ("offset", Json::int(start as u64)),
                ("length", Json::int(length as u64)),
                ("ms", Json::int(now.pos_ms)),
                ("total", Json::int(end)),
                ("paused", Json::Bool(reader.paused())),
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
            Event::Input(Command::Quit) => return Ok(()),
            Event::Input(command) => {
                pending = None;
                reader.apply(command);
            }
            Event::Speech(_) if partial => continue,
            Event::Speech(part) => {
                if let Produced::Spoken(_, audio) = &part
                    && rendition.pcm.len().saturating_add(audio.audio.len()) > 128 * 1024 * 1024
                {
                    return Err(fail(
                        "Reading reached the audio limit. Select a shorter passage.",
                    ));
                }
                // Send each spoken sentence once. Word ranges in later clock
                // events address its UTF-8, independent of the source document.
                if let Produced::Pending(line) = &part {
                    // Preserve each cited block independently. A summary
                    // can skip whole sections or return to an earlier one.
                    let sources = line
                        .refs
                        .iter()
                        .filter(|_| line.source.is_none())
                        .filter_map(|&id| reader.doc.index(id))
                        .map(|i| {
                            let span = &reader.doc.blocks[i].span;
                            Json::obj(vec![
                                ("offset", Json::int(span.start as u64)),
                                ("length", Json::int(span.len() as u64)),
                            ])
                        })
                        .collect();
                    send(Json::obj(vec![
                        ("spoken", Json::text(&line.text)),
                        ("sources", Json::Arr(sources)),
                    ]))?;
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
