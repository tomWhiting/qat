//! Explicit save and reopen. A session keeps the original bytes, every
//! rendition with its script, references, timing and audio, the prompt
//! choice and the position. Reopening needs no model and no synthesis.

use std::fs;
use std::io;
use std::path::PathBuf;

use crate::clock::PlaybackClock;
use crate::document::{BlockId, Document, Markdown, Segmenter};
use crate::json::Json;
use crate::reader::{Reader, View};
use crate::rendition::{PromptMode, Rendition, Sentence, State, Timing, Word};
use crate::speech::{WavFormat, legacy_words};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    pub doc: Document,
    pub renditions: Vec<Rendition>,
    pub active: usize,
    pub positions: Vec<u64>,
    pub view: View,
}

/// Replaceable session storage.
pub trait SessionStore {
    /// # Errors
    /// The session could not be written. An earlier save stays intact.
    fn save(&mut self, saved: &Saved) -> io::Result<()>;
    /// # Errors
    /// Nothing saved, or what was saved no longer agrees with itself.
    fn load(&mut self) -> io::Result<Saved>;
}

#[derive(Default)]
pub struct MemoryStore(pub Option<Saved>);

impl SessionStore for MemoryStore {
    fn save(&mut self, saved: &Saved) -> io::Result<()> {
        self.0 = Some(saved.clone());
        Ok(())
    }

    fn load(&mut self) -> io::Result<Saved> {
        self.0
            .clone()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "nothing saved"))
    }
}

#[must_use]
pub fn snapshot(reader: &Reader) -> Saved {
    let mut renditions = reader.renditions.clone();
    for r in &mut renditions {
        if r.state == State::Live {
            r.state = State::Interrupted("saved before the reply finished".into());
        }
    }
    Saved {
        doc: reader.doc.clone(),
        renditions,
        active: reader.active,
        positions: reader.positions.clone(),
        view: reader.view,
    }
}

/// Rebuild a reader from a saved session. Playback starts paused at the
/// saved position.
#[must_use]
pub fn reopen(saved: Saved, clock: Box<dyn PlaybackClock>, rows: usize, cols: usize) -> Reader {
    let mut reader = Reader::new(saved.doc, clock, rows, cols);
    reader.view = saved.view;
    reader.restore(saved.renditions, saved.active, saved.positions);
    reader
}

fn bad(what: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.into())
}

/// One directory per session: `session.json`, `source.bin` and one
/// `audio-N.wav` per rendition that has audio.
pub struct DirStore {
    pub dir: PathBuf,
}

impl SessionStore for DirStore {
    fn save(&mut self, saved: &Saved) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        if saved.doc.available {
            fs::write(self.dir.join("source.bin"), &saved.doc.bytes)?;
        }
        let mut renditions = Vec::new();
        for (i, r) in saved.renditions.iter().enumerate() {
            let audio = match r.format {
                Some(format) if !r.pcm.is_empty() => {
                    let name = format!("audio-{}.wav", i + 1);
                    fs::write(self.dir.join(&name), format.file(&r.pcm))?;
                    Json::Str(name)
                }
                _ => Json::Null,
            };
            renditions.push(rendition_json(r, audio));
        }
        let blocks = saved
            .doc
            .blocks
            .iter()
            .map(|b| {
                Json::Arr(vec![
                    Json::int(u64::from(b.id.0)),
                    Json::int(b.span.start as u64),
                    Json::int(b.span.end as u64),
                    Json::text(b.kind.name()),
                ])
            })
            .collect();
        let root = Json::obj(vec![
            ("format", Json::text("kks-reader-session/1")),
            ("origin", Json::text(&saved.doc.origin)),
            ("available", Json::Bool(saved.doc.available)),
            ("source_bytes", Json::int(saved.doc.bytes.len() as u64)),
            (
                "fingerprint",
                Json::Str(format!("{:016x}", saved.doc.fingerprint())),
            ),
            ("segmenter", Json::text(&saved.doc.segmenter)),
            ("blocks", Json::Arr(blocks)),
            ("active", Json::int(saved.active as u64)),
            ("view", Json::text(saved.view.name())),
            (
                "positions",
                Json::Arr(saved.positions.iter().map(|p| Json::int(*p)).collect()),
            ),
            ("renditions", Json::Arr(renditions)),
        ]);
        let mut text = String::new();
        root.write(&mut text);
        text.push('\n');
        // The index is replaced last and in one step.
        let staged = self.dir.join("session.json.new");
        fs::write(&staged, text)?;
        fs::rename(staged, self.dir.join("session.json"))
    }

    fn load(&mut self) -> io::Result<Saved> {
        let index = self.dir.join("session.json");
        let text = fs::read_to_string(&index).map_err(|e| {
            io::Error::new(
                e.kind(),
                format!("no saved session at {}: {e}", index.display()),
            )
        })?;
        let root = Json::parse(&text).map_err(|e| bad(format!("session.json: {e}")))?;
        if root.get("format").and_then(Json::str) != Some("kks-reader-session/1") {
            return Err(bad("session.json is not a kks-reader session"));
        }
        let origin = root.get("origin").and_then(Json::str).unwrap_or("saved");
        let doc = if root.get("available").and_then(Json::bool) == Some(true) {
            let bytes = fs::read(self.dir.join("source.bin")).map_err(|e| {
                io::Error::new(e.kind(), format!("the saved original is missing: {e}"))
            })?;
            let segmenter = Markdown;
            if root.get("segmenter").and_then(Json::str) != Some(segmenter.name()) {
                return Err(bad("the session was segmented by an unknown segmenter"));
            }
            let doc = Document::new(origin, bytes, &segmenter);
            let expected = root.get("fingerprint").and_then(Json::str);
            if expected != Some(format!("{:016x}", doc.fingerprint()).as_str()) {
                return Err(bad("the saved original has changed since it was saved"));
            }
            let saved: Vec<(u64, u64, u64)> = root
                .get("blocks")
                .and_then(Json::arr)
                .unwrap_or(&[])
                .iter()
                .filter_map(|b| {
                    let b = b.arr()?;
                    Some((b.first()?.u64()?, b.get(1)?.u64()?, b.get(2)?.u64()?))
                })
                .collect();
            let found: Vec<(u64, u64, u64)> = doc
                .blocks
                .iter()
                .map(|b| (u64::from(b.id.0), b.span.start as u64, b.span.end as u64))
                .collect();
            if saved != found {
                return Err(bad("block identities no longer match the saved ones"));
            }
            doc
        } else {
            Document::unavailable(origin)
        };
        let mut renditions = Vec::new();
        for (i, entry) in root
            .get("renditions")
            .and_then(Json::arr)
            .unwrap_or(&[])
            .iter()
            .enumerate()
        {
            let mut r =
                rendition_from(entry).map_err(|e| bad(format!("rendition {}: {e}", i + 1)))?;
            if let Some(name) = entry.get("audio").and_then(Json::str) {
                if name.contains(['/', '\\']) {
                    return Err(bad("audio name leaves the session directory"));
                }
                let file = fs::read(self.dir.join(name)).map_err(|e| {
                    io::Error::new(
                        e.kind(),
                        format!(
                            "{name} is missing from {}: {e}. The saved script and timing are \
                             untouched. Restore the file to reopen this session.",
                            self.dir.display()
                        ),
                    )
                })?;
                let (format, pcm) =
                    WavFormat::parse(&file).map_err(|e| bad(format!("{name}: {e}")))?;
                r.format = Some(format);
                r.pcm = pcm.to_vec();
            }
            r.verify(&doc)
                .map_err(|e| bad(format!("rendition {} rejected: {e}", i + 1)))?;
            renditions.push(r);
        }
        let positions = root
            .get("positions")
            .and_then(Json::arr)
            .unwrap_or(&[])
            .iter()
            .filter_map(Json::u64)
            .collect();
        Ok(Saved {
            doc,
            renditions,
            active: root.get("active").and_then(Json::u64).unwrap_or(0) as usize,
            positions,
            view: if root.get("view").and_then(Json::str) == Some("original") {
                View::Original
            } else {
                View::Spoken
            },
        })
    }
}

fn strings(items: &[String]) -> Json {
    Json::Arr(items.iter().map(|s| Json::text(s)).collect())
}

fn rendition_json(r: &Rendition, audio: Json) -> Json {
    let (state, reason) = match &r.state {
        State::Complete => ("complete", String::new()),
        State::Live => ("interrupted", "saved before the reply finished".into()),
        State::Interrupted(why) => ("interrupted", why.clone()),
        State::Failed { stage, reason } => ("failed", format!("{stage}: {reason}")),
    };
    let sentences = r
        .sentences
        .iter()
        .map(|s| {
            let timing = s.timing.as_ref().map_or(Json::Null, |t| {
                Json::obj(vec![
                    ("start", Json::int(t.start_ms)),
                    ("end", Json::int(t.end_ms)),
                    ("exact", Json::Bool(t.exact_words)),
                    (
                        "words",
                        Json::Arr(
                            t.words
                                .iter()
                                .map(|w| {
                                    Json::Arr(vec![
                                        Json::int(w.range.start as u64),
                                        Json::int(w.range.end as u64),
                                        Json::int(w.start_ms),
                                        Json::int(w.end_ms),
                                    ])
                                })
                                .collect(),
                        ),
                    ),
                ])
            });
            Json::obj(vec![
                ("text", Json::text(&s.text)),
                (
                    "refs",
                    Json::Arr(s.refs.iter().map(|id| Json::int(u64::from(id.0))).collect()),
                ),
                ("flags", strings(&s.flags)),
                (
                    "source",
                    s.source.as_ref().map_or(Json::Null, |r| {
                        Json::Arr(vec![Json::int(r.start as u64), Json::int(r.end as u64)])
                    }),
                ),
                ("timing", timing),
            ])
        })
        .collect();
    Json::obj(vec![
        ("mode", Json::text(r.mode.name())),
        ("provider", Json::text(&r.provider)),
        ("engine", Json::text(&r.engine)),
        ("state", Json::text(state)),
        ("reason", Json::Str(reason)),
        ("flags", strings(&r.flags)),
        ("audio", audio),
        ("sentences", Json::Arr(sentences)),
    ])
}

fn rendition_from(j: &Json) -> Result<Rendition, String> {
    let text = |key: &str| j.get(key).and_then(Json::str).unwrap_or("").to_owned();
    let list = |j: &Json, key: &str| -> Vec<String> {
        j.get(key)
            .and_then(Json::arr)
            .unwrap_or(&[])
            .iter()
            .filter_map(|s| s.str().map(str::to_owned))
            .collect()
    };
    let mode = PromptMode::parse(&text("mode")).ok_or("unknown prompt mode")?;
    let mut r = Rendition::new(mode, text("provider"), text("engine"));
    r.flags = list(j, "flags");
    r.state = match text("state").as_str() {
        "complete" => State::Complete,
        "failed" => State::Failed {
            stage: "saved".into(),
            reason: text("reason"),
        },
        _ => State::Interrupted(text("reason")),
    };
    let range = |v: &Json| -> Option<std::ops::Range<usize>> {
        let v = v.arr()?;
        Some(v.first()?.u64()? as usize..v.get(1)?.u64()? as usize)
    };
    for s in j
        .get("sentences")
        .and_then(Json::arr)
        .ok_or("no sentences")?
    {
        let timing = match s.get("timing") {
            Some(t @ Json::Obj(_)) => {
                let mut words = Vec::new();
                for w in t.get("words").and_then(Json::arr).unwrap_or(&[]) {
                    let w = w.arr().filter(|w| w.len() == 4).ok_or("bad word")?;
                    words.push(Word {
                        range: range(&Json::Arr(w[..2].to_vec())).ok_or("bad word range")?,
                        start_ms: w[2].u64().ok_or("bad word time")?,
                        end_ms: w[3].u64().ok_or("bad word time")?,
                    });
                }
                Some(Timing {
                    start_ms: t.get("start").and_then(Json::u64).ok_or("bad timing")?,
                    end_ms: t.get("end").and_then(Json::u64).ok_or("bad timing")?,
                    exact_words: t.get("exact").and_then(Json::bool).unwrap_or(false),
                    words,
                })
            }
            _ => None,
        };
        let mut refs = Vec::new();
        for id in s.get("refs").and_then(Json::arr).unwrap_or(&[]) {
            let id = id
                .u64()
                .and_then(|n| u32::try_from(n).ok())
                .ok_or("bad reference")?;
            refs.push(BlockId(id));
        }
        r.sentences.push(Sentence {
            text: s
                .get("text")
                .and_then(Json::str)
                .ok_or("sentence without text")?
                .to_owned(),
            refs,
            flags: list(s, "flags"),
            source: s.get("source").and_then(range),
            timing,
        });
    }
    Ok(r)
}

/// Turn a kept kks-live recording (word clock and WAV) into a session.
/// Those recordings never kept the original, so the document is marked
/// unavailable and the word times stay estimates, as kks-play made them.
///
/// # Errors
/// Malformed timing or audio.
pub fn import_legacy(origin: &str, json: &str, wav: &[u8]) -> Result<Saved, String> {
    let words = legacy_words(json)?;
    let (format, pcm) = WavFormat::parse(wav)?;
    let mut r = Rendition::new(
        PromptMode::Legacy,
        "kept kks-live recording".into(),
        "kept audio".into(),
    );
    let mut current = None;
    for (text, start, end, index) in words {
        if current != Some(index) {
            current = Some(index);
            r.sentences.push(Sentence {
                text: String::new(),
                refs: Vec::new(),
                flags: Vec::new(),
                source: None,
                timing: Some(Timing {
                    start_ms: start,
                    end_ms: end,
                    words: Vec::new(),
                    exact_words: false,
                }),
            });
        }
        let Some(sentence) = r.sentences.last_mut() else {
            continue;
        };
        if !sentence.text.is_empty() {
            sentence.text.push(' ');
        }
        let at = sentence.text.len();
        sentence.text.push_str(&text);
        if let Some(timing) = sentence.timing.as_mut() {
            timing.end_ms = end;
            timing.words.push(Word {
                range: at..at + text.len(),
                start_ms: start,
                end_ms: end,
            });
        }
    }
    r.state = State::Complete;
    r.format = Some(format);
    r.pcm = pcm.to_vec();
    let doc = Document::unavailable(origin);
    r.verify(&doc)?;
    Ok(Saved {
        doc,
        renditions: vec![r],
        active: 0,
        positions: vec![0],
        view: View::Spoken,
    })
}
