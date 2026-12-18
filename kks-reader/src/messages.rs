//! Messages already saved on this machine: the daily snapshots and the
//! clipboard copies kept by Recent. Read only. Nothing here opens a device.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Largest message offered for reading, in bytes.
pub const LIMIT: usize = 1024 * 1024;

pub struct Entry {
    pub path: PathBuf,
    /// The first words, on one line.
    pub label: String,
    when: SystemTime,
}

/// Where KKS keeps its own state.
///
/// # Errors
/// Neither `XDG_STATE_HOME` nor `HOME` is an absolute path.
pub fn state() -> io::Result<PathBuf> {
    let absolute = |key| {
        std::env::var_os(key)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    Ok(absolute("XDG_STATE_HOME")
        .or_else(|| absolute("HOME").map(|p| p.join(".local/state")))
        .ok_or_else(|| io::Error::other("Set XDG_STATE_HOME"))?
        .join("kks-reader"))
}

/// Clipboard copies saved from Recent.
///
/// # Errors
/// As [`state`].
pub fn folder() -> io::Result<PathBuf> {
    Ok(state()?.join("messages"))
}

/// # Errors
/// The message is too long, empty or not UTF-8.
pub fn check_text(bytes: &[u8]) -> io::Result<()> {
    if bytes.len() > LIMIT {
        return Err(io::Error::other("Message exceeds 1 MiB"));
    }
    if std::str::from_utf8(bytes)
        .map_err(io::Error::other)?
        .trim()
        .is_empty()
    {
        return Err(io::Error::other("Empty message"));
    }
    Ok(())
}

/// # Errors
/// The file could not be read, or [`check_text`] refuses it.
pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut bytes)?;
    check_text(&bytes)?;
    Ok(bytes)
}

fn collect(dir: &Path, entries: &mut Vec<Entry>) -> io::Result<()> {
    let files = match fs::read_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        other => other?,
    };
    for file in files {
        let file = file?;
        let path = file.path();
        if !file.file_type()?.is_file() || path.extension().is_none_or(|s| s != "md") {
            continue;
        }
        let info = file.metadata()?;
        let when = info
            .created()
            .or_else(|_| info.modified())
            .unwrap_or(UNIX_EPOCH);
        let mut snippet = [0; 256];
        let label = match File::open(&path).and_then(|mut f| f.read(&mut snippet)) {
            Ok(n) => String::from_utf8_lossy(&snippet[..n])
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
            Err(_) => "[unavailable]".into(),
        };
        entries.push(Entry { path, label, when });
    }
    Ok(())
}

/// Every saved message, newest first.
///
/// # Errors
/// A directory or its entries could not be read.
pub fn entries() -> io::Result<Vec<Entry>> {
    let mut list = Vec::new();
    collect(&folder()?, &mut list)?;
    let daily = std::env::var_os("KKS_DAILY_DIR")
        .map(PathBuf::from)
        .or_else(|| {
            // A checkout under <workspace>/projects reads its sibling notes.
            let executable = std::env::current_exe().ok()?;
            let projects = executable.ancestors().find(|p| p.ends_with("projects"))?;
            Some(projects.parent()?.join("notes/daily"))
        });
    if let Some(root) = daily.filter(|dir| dir.is_dir()) {
        for day in root.read_dir()? {
            let day = day?;
            let name = day.file_name();
            let date = name.as_encoded_bytes();
            if date.len() == 10
                && date[4] == b'-'
                && date[7] == b'-'
                && day.file_type()?.is_dir()
            {
                let dir = day.path().join("transcripts");
                if !dir.is_symlink() {
                    collect(&dir, &mut list)?;
                }
            }
        }
    }
    list.sort_by(|a, b| b.when.cmp(&a.when).then(b.path.cmp(&a.path)));
    Ok(list)
}
