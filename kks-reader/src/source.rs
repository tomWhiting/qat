//! Where a document comes from. Every source hands back the bytes exactly
//! as it found them.

use std::io::{self, Read};
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Replaceable source.
pub trait Source {
    fn origin(&self) -> String;
    /// # Errors
    /// The text could not be read. The message says what to do next.
    fn read(&mut self) -> io::Result<Vec<u8>>;
}

pub struct FileSource(pub PathBuf);

impl Source for FileSource {
    fn origin(&self) -> String {
        format!("file {}", self.0.display())
    }

    fn read(&mut self) -> io::Result<Vec<u8>> {
        std::fs::read(&self.0)
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", self.0.display())))
    }
}

pub struct StdinSource;

impl Source for StdinSource {
    fn origin(&self) -> String {
        "standard input".into()
    }

    fn read(&mut self) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        io::stdin().lock().read_to_end(&mut bytes)?;
        Ok(bytes)
    }
}

pub struct MemorySource {
    pub origin: String,
    pub bytes: Vec<u8>,
}

impl Source for MemorySource {
    fn origin(&self) -> String {
        self.origin.clone()
    }

    fn read(&mut self) -> io::Result<Vec<u8>> {
        Ok(self.bytes.clone())
    }
}

/// The clipboard, through a paste command. Only an explicit request builds
/// one. It runs the command once per `read` and keeps nothing itself: the
/// caller holds the snapshot.
pub struct ClipboardCommand {
    pub program: String,
}

impl Default for ClipboardCommand {
    fn default() -> Self {
        Self {
            program: "pbpaste".into(),
        }
    }
}

impl Source for ClipboardCommand {
    fn origin(&self) -> String {
        format!("clipboard snapshot ({})", self.program)
    }

    fn read(&mut self) -> io::Result<Vec<u8>> {
        let output = Command::new(&self.program)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|e| {
                io::Error::new(e.kind(), format!("could not run {}: {e}", self.program))
            })?;
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "{} failed with {}",
                self.program, output.status
            )));
        }
        if output.stdout.iter().all(u8::is_ascii_whitespace) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the clipboard is empty: copy the text first, or give a file path instead",
            ));
        }
        Ok(output.stdout)
    }
}
