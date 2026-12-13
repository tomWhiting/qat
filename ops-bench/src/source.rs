//! Read only the curated paths from immutable Git trees. Never fall back to disk.
use std::io::{self, Read};
use std::process::{Command, Stdio};

pub const REV: &str = "5c870c675ed8697b26386eee324e684e7cea610f";
const MAX: usize = 64 * 1024;

pub struct Document {
    revision: &'static str,
    path: &'static str,
    #[expect(
        clippy::disallowed_types,
        reason = "one capped UTF-8 blob per cited file"
    )]
    body: String,
}

#[expect(
    clippy::disallowed_macros,
    reason = "bounded diagnostics for fixed repository paths"
)]
impl Document {
    #[must_use]
    pub const fn revision(&self) -> &'static str {
        self.revision
    }

    /// # Errors
    /// Requires a full object ID in this repository's SHA-1 format.
    /// Fails on a missing Git blob, invalid UTF-8 or more than 64 KiB.
    ///
    /// # Panics
    /// Panics if Git starts without the requested stdout pipe.
    pub fn at(revision: &'static str, path: &'static str) -> io::Result<Self> {
        if revision.len() != 40 || !revision.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected a full Git object ID",
            ));
        }
        let mut child = Command::new("git")
            .args([
                "--no-replace-objects",
                "--no-lazy-fetch",
                "cat-file",
                "blob",
            ])
            .arg([revision, ":", path].concat())
            .stdout(Stdio::piped())
            .spawn()?;
        let result = Self::read(
            revision,
            path,
            child.stdout.take().expect("piped Git output"),
        );
        // Close the pipe even on overflow so the producer cannot block on a full pipe.
        let status = child.wait()?;
        let doc = result?;
        if !status.success() {
            return Err(io::Error::other(format!(
                "cannot read {revision}:{path} from local Git"
            )));
        }
        Ok(doc)
    }

    #[expect(
        clippy::disallowed_types,
        reason = "bounded read plus one byte to detect overflow"
    )]
    fn read(revision: &'static str, path: &'static str, input: impl Read) -> io::Result<Self> {
        let mut body = String::new();
        if input.take(MAX as u64 + 1).read_to_string(&mut body)? > MAX {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{path} exceeds 64 KiB"),
            ));
        }
        Ok(Self {
            revision,
            path,
            body,
        })
    }

    pub fn lines(&self) -> std::str::Lines<'_> {
        self.body.lines()
    }

    /// # Errors
    /// Fails if the inclusive line range or its marker is absent.
    pub fn cite(&self, first: usize, last: usize, marker: &str) -> io::Result<Citation<'_>> {
        let mut at = 0;
        let mut start = None;
        for (index, line) in self.body.split_inclusive('\n').enumerate() {
            if index + 1 == first {
                start = Some(at);
            }
            at += line.len();
            if index + 1 == last {
                if let Some(byte) = start {
                    let text = &self.body[byte..at];
                    if text.contains(marker) {
                        return Ok(Citation {
                            revision: self.revision,
                            path: self.path,
                            first,
                            last,
                            byte,
                            text,
                        });
                    }
                }
                break;
            }
        }
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("missing citation {} lines {first}–{last}", self.path),
        ))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Citation<'a> {
    pub revision: &'static str,
    pub path: &'static str,
    pub first: usize,
    pub last: usize,
    pub byte: usize,
    pub text: &'a str,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spans_count_bytes_and_keep_line_endings() {
        let source = "π\r\nline\r\nend";
        let doc = Document::read(REV, "sample", source.as_bytes()).expect("read");
        let hit = doc.cite(2, 3, "end").expect("match");
        assert_eq!((hit.byte, hit.text), (4, "line\r\nend"));
        assert_eq!(doc.cite(1, 1, "π").expect("head").text, "π\r\n");
        for (start, end) in [(0, 1), (1, 4), (3, 2), (1, 2)] {
            assert!(doc.cite(start, end, "end").is_err());
        }
    }

    #[test]
    fn a_symbolic_revision_cannot_identify_a_citation() {
        assert!(matches!(
            Document::at("HEAD", "SPEC.md"),
            Err(error) if error.kind() == io::ErrorKind::InvalidInput
        ));
    }

    #[test]
    fn reject_truncation_and_invalid_utf8() {
        let full = io::repeat(b'a').take(MAX as u64);
        assert!(Document::read(REV, "full", full).is_ok());
        assert!(Document::read(REV, "long", io::repeat(b'a')).is_err());
        assert!(Document::read(REV, "binary", &[255][..]).is_err());
    }
}
