//! Only explicit, linked clips enter the KKS session store.
use std::fs::{self, File};
use std::io;
use std::ops::Range;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use kks_reader::document::Document;
use kks_reader::json::Json;
use kks_reader::reader::View;
use kks_reader::rendition::{PromptMode, Rendition, Sentence, State, Timing, Word};
use kks_reader::speech::WavFormat;
use kks_reader::store::{DirStore, Saved, SessionStore};

use crate::timeline::{History, Transcript};

pub fn root() -> io::Result<PathBuf> {
    Ok(kks_reader::messages::state()?.join("recent"))
}

#[derive(PartialEq)]
pub struct Link {
    pub path: PathBuf,
    device: u64,
    inode: u64,
}

impl Link {
    pub fn new(file: &Path) -> io::Result<Self> {
        let path = file.canonicalize()?;
        let info = path.metadata()?;
        if !info.is_file() || path.to_str().is_none() {
            return Err(io::Error::other("Link an existing file with a UTF-8 path"));
        }
        Ok(Self { path, device: info.dev(), inode: info.ino() })
    }

    pub fn current(&self) -> io::Result<()> {
        if &Self::new(&self.path)? != self {
            return Err(io::Error::other("File replaced · link again"));
        }
        Ok(())
    }

    pub fn matches(&self, obj: &Json) -> bool {
        obj.get("file").and_then(Json::str) == self.path.to_str()
            && obj.get("device").and_then(Json::str) == Some(self.device.to_string().as_str())
            && obj.get("inode").and_then(Json::str) == Some(self.inode.to_string().as_str())
    }
}

pub fn clips() -> io::Result<Vec<PathBuf>> {
    let dir = root()?;
    if !dir.try_exists()? {
        return Ok(Vec::new());
    }
    let mut clips = Vec::new();
    for entry in dir.read_dir()? {
        let entry = entry?;
        if entry.file_type()?.is_dir() && !entry.file_name().as_encoded_bytes().starts_with(b".") {
            clips.push(entry.path());
        }
    }
    clips.sort();
    Ok(clips)
}

pub fn list(file: Option<&Path>) -> io::Result<()> {
    let filter = file.map(Link::new).transpose()?;
    for path in clips()? {
        let json = fs::read_to_string(path.join("link.json"))?;
        let obj = Json::parse(&json).map_err(io::Error::other)?;
        let target = obj.get("file").and_then(Json::str)
            .ok_or_else(|| io::Error::other("Missing file link"))?;
        if filter.as_ref().is_some_and(|link| !link.matches(&obj)) {
            continue;
        }
        println!("{path:?}  →  {target:?}");
    }
    Ok(())
}

fn session(history: &History, span: Range<u64>, link: &Link, transcript: &Transcript) -> Saved {
    let mut rendition = Rendition::new(
        PromptMode::Legacy, "Voicecore".into(), "microphone".into(),
    );
    let mut text = transcript.text.clone();
    let mut timing = Timing {
        start_ms: 0,
        end_ms: (span.end - span.start) / 16,
        words: Vec::new(),
        exact_words: transcript.live && !transcript.pending && !transcript.estimated,
    };
    for (range, lo, hi) in &transcript.anchors {
        timing.words.push(Word {
            range: range.clone(),
            start_ms: (lo - span.start) / 16,
            end_ms: (hi - span.start) / 16,
        });
    }
    timing.exact_words &= !timing.words.is_empty();
    if text.is_empty() {
        text.push_str("[audio]");
    }
    rendition.sentences.push(Sentence {
        text, timing: Some(timing), flags: vec![], refs: vec![], source: None,
    });
    rendition.pcm = history.range(span).flat_map(i16::to_le_bytes).collect();
    rendition.format = Some(WavFormat { channels: 1, rate: 16_000, bits: 16 });
    rendition.state = State::Complete;
    Saved {
        doc: Document::unavailable(&link.path.to_string_lossy()),
        renditions: vec![rendition],
        active: 0,
        positions: vec![0],
        view: View::Spoken,
    }
}

pub fn save(history: &mut History, span: Range<u64>, link: &Link,
            reply: Option<&crate::messages::Message>, pending_text: bool) -> io::Result<String> {
    link.current()?;
    history.expire();
    if span.start < history.first() || span.end > history.end || span.end.saturating_sub(span.start) < 16 {
        return Err(io::Error::other("Range unavailable · mark again"));
    }
    if history.breaks.iter().any(|at| *at > span.start && *at < span.end) {
        return Err(io::Error::other("Choose one continuous recording"));
    }
    let transcript = history.transcript(span.clone());
    let saved = session(history, span.clone(), link, &transcript);
    let passage = reply.map(|m| m.passage(link)).transpose()?;
    let root = root()?;
    let mut builder = fs::DirBuilder::new();
    builder.mode(0o700).recursive(true).create(&root)?;
    let time = SystemTime::now().duration_since(UNIX_EPOCH).map_err(io::Error::other)?;
    let id = format!("{}-{}", time.as_nanos(), std::process::id());
    let pending = root.join(format!(".{id}"));
    let dest = root.join(&id);
    builder.recursive(false).create(&pending)?;
    let result = (|| {
        let mut record = String::new();
        Json::obj(vec![
            ("file", Json::text(&link.path.to_string_lossy())),
            ("device", Json::Str(link.device.to_string())),
            ("inode", Json::Str(link.inode.to_string())),
            ("first_sample", Json::int(span.start)),
            ("end_sample", Json::int(span.end)),
            ("rate", Json::int(16_000)),
            ("passage", passage.unwrap_or(Json::Null)),
            ("text_pending", Json::Bool(pending_text)),
            ("original_transcript", if transcript.raw != transcript.text {
                Json::Str(transcript.raw)
            } else { Json::Null }),
        ]).write(&mut record);
        fs::write(pending.join("link.json"), record)?;
        DirStore { dir: pending.clone() }.save(&saved)?;
        for name in ["link.json", "audio-1.wav", "session.json"] {
            File::open(pending.join(name))?.sync_all()?;
        }
        File::open(&pending)?.sync_all()?;
        link.current()?;
        if let Some(message) = reply {
            message.current(link)?;
        }
        fs::rename(&pending, &dest)
    })();
    if let Err(error) = result {
        let _ = fs::remove_dir_all(&pending);
        return Err(error);
    }
    File::open(&root)?.sync_all()
        .map_err(|_| io::Error::other("Clip published · directory sync failed"))?;
    Ok(id)
}
