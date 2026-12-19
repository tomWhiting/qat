//! Cold provider context. Ask Git for creation pins in first-parent order,
//! check the named objects, then read one payload at a time over one pipe.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "One row of full IDs per pin and a single outstanding Git response"
)]
use super::{History, git, invalid};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::process::{ChildStdin, ChildStdout, Stdio};

/// The single dated file created by a message commit.
pub struct Message {
    /// Full immutable commit ID.
    pub revision: String,
    /// Checked against the commit's Body field.
    path: String,
    blob: String,
}

/// One synchronous request at a time. A full pipe can never block both ends.
pub struct Batch {
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl History {
    /// Only one process can deliver a turn for this session.
    /// # Errors
    /// The session is busy or the checkout cannot be locked.
    pub fn turn_lock(&self) -> io::Result<std::fs::File> {
        let lock = std::fs::File::options()
            .append(true)
            .create(true)
            .open(self.git_dir.join("ts-turn"))?;
        lock.try_lock()
            .map_err(|_| invalid("session already in use"))?;
        Ok(lock)
    }

    pub(super) fn resume_context(
        &self,
        expected: &str,
        key: &str,
        read: impl FnOnce(&Self, Vec<Message>, &mut Batch) -> io::Result<()>,
    ) -> io::Result<Option<String>> {
        let _guard = self.publication_lock()?;
        if std::fs::read(self.git_dir.join("HEAD"))? != b"ref: refs/heads/main\n" {
            return Err(invalid("checkout switched branches"));
        }
        self.recover()?;
        let refs = self.git(&[
            "for-each-ref",
            "--sort=refname",
            "--format=%(refname) %(symref) %(objecttype) %(objectname)",
            "refs/heads/main",
            "refs/heads/owner",
            "refs/touchstone/system",
        ])?;
        let bad = || invalid("invalid session references");
        let mut refs = refs.lines();
        let tip = refs
            .next()
            .and_then(|s| s.strip_prefix("refs/heads/main  commit "))
            .ok_or_else(bad)?;
        let owner = refs
            .next()
            .and_then(|s| s.strip_prefix("refs/heads/owner  commit "))
            .ok_or_else(bad)?;
        let system = refs
            .next()
            .map(|s| {
                s.strip_prefix("refs/touchstone/system  blob ")
                    .ok_or_else(bad)
            })
            .transpose()?;
        if refs.next().is_some() {
            return Err(bad());
        }
        git::revision(tip)?;
        let mut check = String::new();
        for id in [Some(owner), system].into_iter().flatten() {
            git::revision(id)?;
            check.push_str(id);
            check.push('\n');
        }
        let replay = self.may_have(key)?;
        self.snapshot((!replay).then_some(tip), check, |pins, batch| {
            let commit = batch.get(owner, "commit")?;
            let data = commit
                .split_once("\n\n")
                .and_then(|(_, event)| event.split_once('\n'))
                .and_then(|(_, rest)| rest.strip_prefix(super::EVENT));
            if data != Some(expected) {
                return Err(invalid(
                    "session belongs to a different project or provider",
                ));
            }
            if !replay {
                read(self, pins, batch)?;
            }
            system.map(|id| batch.get(id, "blob")).transpose()
        })
    }

    /// Inspect original message pins, newest first, without a process per message.
    /// # Errors
    /// Reject damaged objects or an ambiguous message creation.
    pub fn context<T>(
        &self,
        read: impl FnOnce(Vec<Message>, &mut Batch) -> io::Result<T>,
    ) -> io::Result<T> {
        self.snapshot(Some(&git::head(&self.branch)?), String::new(), read)
    }

    fn creation_pins(&self, tip: &str, check: &mut String) -> io::Result<Vec<Message>> {
        let log = self.git(&[
            "log",
            "--first-parent",
            "--no-renames",
            "--raw",
            "-t",
            "--no-abbrev",
            "-z",
            "--format=%H%x00%T",
            "--grep=^Event: message$",
            tip,
        ])?;
        let mut fields = log.split_terminator('\0');
        let mut pins = Vec::new();
        let bad = || invalid("invalid message creation in Git history");
        while let Some(revision) = fields.next() {
            let tree = fields.next().ok_or_else(bad)?;
            // A valid blob can still be the wrong blob if a dated
            // subdirectory was substituted. -t exposes the whole path.
            let mut add = |id: &str| -> io::Result<()> {
                git::revision(id)?;
                check.push_str(id);
                check.push('\n');
                Ok(())
            };
            add(revision)?;
            add(tree)?;
            let (path, blob) = loop {
                let change = fields.next().ok_or_else(bad)?;
                let path = fields.next().ok_or_else(bad)?;
                let mut parts = change.split_ascii_whitespace();
                let old = parts.next();
                let mode = parts.next();
                let id = parts.nth(1).ok_or_else(bad)?;
                add(id)?;
                match (old, mode, parts.next()) {
                    (_, Some("040000"), Some("M" | "A")) => (),
                    (Some(":000000"), Some("100644"), Some("A")) => break (path, id),
                    _ => return Err(bad()),
                }
            };
            git::path(path)?;
            pins.push(Message {
                revision: revision.into(),
                path: path.into(),
                blob: blob.into(),
            });
        }
        Ok(pins)
    }

    fn snapshot<T>(
        &self,
        tip: Option<&str>,
        mut check: String,
        read: impl FnOnce(Vec<Message>, &mut Batch) -> io::Result<T>,
    ) -> io::Result<T> {
        let pins = match tip {
            Some(tip) => self.creation_pins(tip, &mut check)?,
            None => Vec::new(),
        };
        // cat-file alone can return substituted bytes under the requested name.
        // Name every consumed object explicitly, including non-tip commits.
        git::run(
            self.command(),
            &[
                "rev-list",
                "--objects",
                "--verify-objects",
                "--quiet",
                "--max-count=0",
                "--stdin",
            ],
            &check,
        )?;
        drop(check);
        self.batch(|batch| read(pins, batch))
    }

    fn batch<T>(&self, read: impl FnOnce(&mut Batch) -> io::Result<T>) -> io::Result<T> {
        let mut child = self
            .command()
            .args(["cat-file", "--batch"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut batch = Batch {
            input: child.stdin.take().expect("piped stdin"),
            output: BufReader::new(child.stdout.take().expect("piped stdout")),
        };
        let result = read(&mut batch);
        drop(batch);
        if !child.wait()?.success() {
            return Err(invalid("cannot read context objects"));
        }
        result
    }
}

impl Batch {
    fn get(&mut self, id: &str, kind: &str) -> io::Result<String> {
        let bad = || invalid("missing or malformed Git batch response");
        git::revision(id)?;
        writeln!(self.input, "{id}")?;
        let mut line = String::new();
        self.output.read_line(&mut line)?;
        let len = line
            .trim_end()
            .strip_prefix(&format!("{id} {kind} "))
            .and_then(|s| s.parse::<u64>().ok())
            .ok_or_else(bad)?;
        let mut text = String::new();
        if self.output.by_ref().take(len).read_to_string(&mut text)? as u64 != len {
            return Err(bad());
        }
        let mut end = [0];
        self.output.read_exact(&mut end)?;
        if end != *b"\n" {
            return Err(bad());
        }
        Ok(text)
    }

    /// Read the facts of a verified creation.
    /// # Errors
    /// A missing commit or mismatched path.
    pub fn description(&mut self, pin: &Message) -> io::Result<String> {
        let mut text = self.get(&pin.revision, "commit")?;
        let start = text
            .find("\n\n")
            .ok_or_else(|| invalid("missing commit description"))?;
        text.drain(..start + 2);
        if text.lines().find_map(|l| l.strip_prefix("Body: ")) != Some(&pin.path) {
            return Err(invalid("message path does not match its commit"));
        }
        Ok(text)
    }

    /// Read the original bytes, independent of the working copy.
    /// # Errors
    /// A missing or unreadable blob.
    pub fn body(&mut self, pin: &Message) -> io::Result<String> {
        self.get(&pin.blob, "blob")
    }
}

/// A warm turn may reuse a verified session while the same files identify
/// the same checkout and pins. Changes (including git gc) take the cold path.
#[derive(PartialEq, Eq)]
pub struct Identity([Option<(u64, u64, i64, i64)>; 6]);

impl History {
    /// Capture the filesystem identity of the session's routing evidence.
    /// # Errors
    /// Reject inaccessible or indirect checkout metadata.
    pub fn identity(&self) -> io::Result<Identity> {
        use std::os::unix::fs::MetadataExt;
        if !self.root.symlink_metadata()?.is_dir()
            || !self.git_dir.symlink_metadata()?.is_dir()
            || self.root.canonicalize()? != self.root
        {
            return Err(invalid("session checkout replaced"));
        }
        let mut files = [None; 6];
        for (slot, path) in files.iter_mut().zip([
            "config",
            "HEAD",
            "refs/heads/owner",
            "refs/touchstone/system",
            "refs/touchstone/index-base",
            "packed-refs",
        ]) {
            match self.git_dir.join(path).symlink_metadata() {
                Ok(m) if m.is_file() => *slot = Some((m.dev(), m.ino(), m.ctime(), m.ctime_nsec())),
                Ok(_) => return Err(invalid("expected regular checkout metadata")),
                Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                Err(e) => return Err(e),
            }
        }
        Ok(Identity(files))
    }

    /// Absence in an intact observation index rules out a replay. Fall
    /// back to the authoritative lookup on a hit or in an older checkout.
    /// # Errors
    /// Invalid identity or unreadable index.
    pub fn may_have(&self, key: &str) -> io::Result<bool> {
        let name = self.observation(key)?;
        let base = "refs/touchstone/index-base";
        let loose = self.git_dir.join(&name);
        match loose.symlink_metadata() {
            Ok(m) if m.is_file() => {
                git::revision(std::fs::read_to_string(loose)?.trim_end())?;
                return Ok(true);
            }
            Ok(_) => return Err(invalid("invalid observation reference")),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e),
        }
        let mut indexed = self.git_dir.join(base).try_exists()?;
        let packed = self.git_dir.join("packed-refs");
        if packed.try_exists()? {
            let mut reader = BufReader::new(std::fs::File::open(packed)?);
            let mut line = String::new();
            while reader.read_line(&mut line)? != 0 {
                // Git can silently skip malformed entries during a prefix
                // lookup. A damaged observation must never invite a retry.
                if !line.starts_with(['#', '^']) {
                    let bad = || invalid("invalid packed reference");
                    let (id, entry) = line
                        .strip_suffix('\n')
                        .and_then(|s| s.split_once(' '))
                        .ok_or_else(bad)?;
                    git::revision(id)?;
                    if !entry.starts_with("refs/") || entry.bytes().any(|c| c <= b' ') {
                        return Err(bad());
                    }
                    if entry == name {
                        return Ok(true);
                    }
                    indexed |= entry == base;
                }
                line.clear();
            }
        }
        Ok(!indexed)
    }
}
