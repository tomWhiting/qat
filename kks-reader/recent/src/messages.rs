//! Browse explicitly saved clipboard messages. A reply cites an exact source range.
mod browser;
pub use browser::{Action, Browser};

use std::fs::{self, File};
use std::io::{self, Write};
use std::ops::Range;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use kks_reader::document::{Document, Markdown};
use kks_reader::json::Json;
use kks_reader::messages::{Entry, check_text, entries, folder, read};
use kks_reader::source::{ClipboardCommand, Source};

use crate::keep::{self, Link};

fn snapshot() -> io::Result<PathBuf> {
    let mut clipboard = ClipboardCommand::default();
    if let Ok(cmd) = std::env::var("KKS_CLIPBOARD_CMD") {
        clipboard.program = cmd;
    }
    let bytes = clipboard.read()?;
    check_text(&bytes)?;
    let dir = folder()?;
    fs::DirBuilder::new().mode(0o700).recursive(true).create(&dir)?;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_err(io::Error::other)?;
    let id = format!("{}-{}", stamp.as_nanos(), std::process::id());
    let tmp = dir.join(format!(".{id}"));
    let path = dir.join(format!("{id}.md"));
    let mut file = File::options().write(true).create_new(true).mode(0o600).open(&tmp)?;
    let publish = file.write_all(&bytes)
        .and_then(|_| file.sync_all())
        .and_then(|_| fs::hard_link(&tmp, &path));
    let _ = fs::remove_file(tmp);
    publish?;
    File::open(dir)?.sync_all()?;
    Ok(path)
}

pub struct Message {
    pub link: Link,
    doc: Document,
    selected: Range<usize>,
}

impl Message {
    fn open(path: &Path) -> io::Result<Self> {
        let link = Link::new(path)?;
        let doc = Document::new(&link.path.to_string_lossy(), read(&link.path)?, &Markdown);
        let selected = doc.blocks.first().ok_or_else(|| io::Error::other("No text"))?.span.clone();
        link.current()?;
        Ok(Self { link, doc, selected })
    }

    pub fn current(&self, link: &Link) -> io::Result<()> {
        link.current()?;
        if link != &self.link || read(&link.path)? != self.doc.bytes {
            return Err(io::Error::other("Message changed · original selection held"));
        }
        Ok(())
    }

    pub fn quote(&self) -> &str {
        std::str::from_utf8(&self.doc.bytes[self.selected.clone()]).unwrap_or_default()
    }

    pub fn passage(&self, link: &Link) -> io::Result<Json> {
        self.current(link)?;
        let quote = self.quote();
        if quote.trim().is_empty() {
            return Err(io::Error::other("Select some text"));
        }
        Ok(Json::obj(vec![
            ("version", Json::Str(format!("{:016x}", self.doc.fingerprint()))),
            ("start", Json::int(self.selected.start as u64)),
            ("end", Json::int(self.selected.end as u64)),
            ("quote", Json::text(quote)),
        ]))
    }

    // Only read metadata, never load all the WAVs to assemble one response.
    fn draft(&self) -> io::Result<String> {
        self.current(&self.link)?;
        let version = format!("{:016x}", self.doc.fingerprint());
        let mut parts = Vec::new();
        for dir in keep::clips()? {
            let load = |name: &str| Json::parse(&fs::read_to_string(dir.join(name))?)
                .map_err(io::Error::other);
            let link = load("link.json")?;
            if !self.link.matches(&link) {
                continue;
            }
            let Some(p) = link.get("passage").filter(|p| **p != Json::Null) else { continue };
            if p.get("version").and_then(Json::str) != Some(&version) {
                continue;
            }
            let invalid = || io::Error::other(format!("Incomplete reply {}", dir.display()));
            let offset = |key| p.get(key).and_then(Json::u64)
                .and_then(|v| usize::try_from(v).ok()).ok_or_else(invalid);
            let start = offset("start")?;
            let quote = p.get("quote").and_then(Json::str).ok_or_else(invalid)?;
            if self.doc.bytes.get(start..offset("end")?) != Some(quote.as_bytes()) {
                return Err(invalid());
            }
            let session = load("session.json")?;
            let answer = session.get("renditions").and_then(Json::arr).and_then(|r| r.first())
                .and_then(|r| r.get("sentences")).and_then(Json::arr).and_then(|s| s.first())
                .and_then(|s| s.get("text")).and_then(Json::str).ok_or_else(invalid)?;
            let mut part = String::new();
            for line in quote.lines() {
                part.push_str("> ");
                part.push_str(line);
                part.push('\n');
            }
            part.push('\n');
            part.push_str(answer);
            if link.get("text_pending").and_then(Json::bool) == Some(true) {
                part.push_str("\n\n[Incomplete transcript]");
            }
            parts.push((start, part));
        }
        if parts.is_empty() {
            return Err(io::Error::other("No replies to this version yet"));
        }
        parts.sort_by_key(|(at, _)| *at);
        Ok(parts.into_iter().map(|(_, part)| part).collect::<Vec<_>>().join("\n\n"))
    }
}

pub fn copy(text: &str) -> io::Result<()> {
    let command = std::env::var_os("KKS_COPY_CMD").unwrap_or_else(|| "pbcopy".into());
    let mut child = Command::new(command).stdin(Stdio::piped()).stdout(Stdio::null())
        .stderr(Stdio::null()).spawn()?;
    let sent = child.stdin.take().ok_or_else(|| io::Error::other("No clipboard input"))?
        .write_all(text.as_bytes());
    let status = child.wait()?;
    sent?;
    if !status.success() {
        return Err(io::Error::other("Clipboard copy failed"));
    }
    Ok(())
}
