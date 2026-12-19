//! Command output is kept as files and read by position, never held whole.
//!
//! One command's streams are the two files of a parentless output commit.
//! The result event takes that commit as its second parent, so the bytes
//! stay reachable from the branch and travel with it. `--first-parent`
//! readers never see it. A plain copy of each file sits under the shared
//! Git directory, named by the output commit, for reads by position. A
//! committed output never changes, so the copy needs no change detection.
//! Where the copy is absent the same bytes stream out of the Git object.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "Git arguments, object IDs, paths and one fixed copy buffer"
)]
use super::{EVENT, History, git, invalid};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::Stdio;

/// The streams of one command, as paths in its output commit.
pub const STREAMS: [&str; 2] = ["stdout", "stderr"];

/// Bytes held at once while copying, whatever the size of the output.
pub const CHUNK: usize = 64 * 1024;

// Above this size Git writes a blob straight into a pack and streams it
// back out. Its default of 512 MiB would hold smaller outputs in memory.
const STREAMED: [&str; 4] = ["-c", "core.bigFileThreshold=1m", "-c", "core.compression=1"];

fn stream(name: &str) -> io::Result<&'static str> {
    STREAMS
        .iter()
        .copied()
        .find(|s| *s == name)
        .ok_or_else(|| invalid("expected stdout or stderr"))
}

/// Copy up to `len` bytes through one fixed buffer. Returns the count copied.
///
/// # Errors
/// Reports the first read or write failure.
pub fn copy(from: &mut impl Read, len: u64, to: &mut impl Write) -> io::Result<u64> {
    let mut buf = vec![0_u8; CHUNK];
    let mut done = 0;
    while done < len {
        let want = usize::try_from(len - done).map_or(CHUNK, |n| n.min(CHUNK));
        match from.read(&mut buf[..want]) {
            Ok(0) => break,
            Ok(n) => {
                to.write_all(&buf[..n])?;
                done += n as u64;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => (),
            Err(e) => return Err(e),
        }
    }
    Ok(done)
}

// A kept stream is never written again.
fn protect(spool: &Path) -> io::Result<()> {
    for name in STREAMS {
        let file = spool.join(name);
        let mut mode = fs::metadata(&file)?.permissions();
        mode.set_readonly(true);
        fs::set_permissions(file, mode)?;
    }
    Ok(())
}

impl History {
    // Linked checkouts share one object store, so they share the copies.
    // Opening a linked checkout verified that its own Git directory sits two
    // levels below the shared one. Every other history owns the shared one.
    // Nothing on disk is consulted again here.
    fn outputs(&self) -> PathBuf {
        let common = if self.git_dir.parent() == Some(self.root.as_path()) {
            &self.git_dir
        } else {
            self.git_dir.ancestors().nth(2).unwrap_or(&self.git_dir)
        };
        common.join("touchstone").join("outputs")
    }

    // The plain copy of one stream, opened without trusting a link. Each
    // directory below the Git directory and the file itself must be the real
    // thing, and the file opened must be the one that was checked. Anything
    // else counts as no copy, so the caller reads Git's object instead.
    fn copy_of(&self, output: &str, name: &str) -> io::Result<Option<(PathBuf, File)>> {
        git::revision(output)?;
        let name = stream(name)?;
        let outputs = self.outputs();
        let dir = outputs.join(output);
        let path = dir.join(name);
        let Ok(checked) = path.symlink_metadata() else {
            return Ok(None);
        };
        let real = |dir: &Path| dir.symlink_metadata().is_ok_and(|m| m.file_type().is_dir());
        if !checked.file_type().is_file()
            || !real(&dir)
            || !real(&outputs)
            || !outputs.parent().is_some_and(real)
        {
            return Ok(None);
        }
        let Ok(file) = File::open(&path) else {
            return Ok(None);
        };
        let opened = file.metadata()?;
        #[cfg(unix)]
        let same = {
            use std::os::unix::fs::MetadataExt;
            opened.dev() == checked.dev() && opened.ino() == checked.ino()
        };
        #[cfg(not(unix))]
        let same = opened.len() == checked.len();
        Ok((same && opened.is_file() && real(&dir)).then_some((path, file)))
    }

    /// A fresh private directory for the streams of one action. Write
    /// `stdout` and `stderr` there, then hand it to [`History::keep_output`].
    ///
    /// # Errors
    /// Requires a full action ID and a writable Git directory.
    pub fn spool(&self, action: &str) -> io::Result<PathBuf> {
        git::revision(action)?;
        let dir = self.outputs().join(format!("pending-{action}"));
        if dir.symlink_metadata().is_ok() {
            fs::remove_dir_all(&dir)?;
        }
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    /// Commit both spooled streams and return the output commit. Git hashes
    /// the files from disk in bounded memory. The spool becomes the plain
    /// copy for reads by position.
    ///
    /// # Errors
    /// Requires both stream files and a successful object write.
    pub fn keep_output(&self, spool: &Path, action: &str) -> io::Result<String> {
        git::revision(action)?;
        let files = STREAMS.map(|name| spool.join(name));
        let [out, err] = &files;
        let (Some(out), Some(err)) = (out.to_str(), err.to_str()) else {
            return Err(invalid("expected a UTF-8 history path"));
        };
        let mut command = self.command();
        command.args(STREAMED);
        let ids = git::run(
            command,
            &["hash-object", "-w", "--no-filters", "--", out, err],
            "",
        )?;
        let mut listing = String::new();
        for (id, name) in ids.lines().zip(STREAMS) {
            git::revision(id)?;
            let _ = writeln!(listing, "100644 blob {id}\t{name}");
        }
        if ids.lines().count() != STREAMS.len() {
            return Err(invalid("expected one object per stream"));
        }
        let tree = self.object(&["mktree"], &listing)?;
        let commit = self.object(
            &["commit-tree", &tree],
            &format!("Output of {action}\n\nEvent: output\nResult-For: {action}\n"),
        )?;
        protect(spool)?;
        let kept = self.outputs().join(&commit);
        if kept.symlink_metadata().is_ok() {
            fs::remove_dir_all(spool)?;
        } else {
            fs::rename(spool, kept)?;
        }
        Ok(commit)
    }

    /// Keep the spooled streams as the plain copy for an action whose text
    /// is recorded with its event. Nothing is committed here.
    ///
    /// # Errors
    /// Requires both stream files.
    pub fn keep_copy(&self, spool: &Path, action: &str) -> io::Result<()> {
        git::revision(action)?;
        protect(spool)?;
        let kept = self.outputs().join(action);
        if kept.symlink_metadata().is_ok() {
            fs::remove_dir_all(&kept)?;
        }
        fs::rename(spool, kept)
    }

    /// Record evidence in a same-tree commit that also keeps an output
    /// commit reachable as its second parent.
    ///
    /// # Errors
    /// Refuses NUL, a missing output, a stale tip or failed publication.
    pub fn output_event(
        &self,
        branch: &str,
        expected: &str,
        metadata: &str,
        output: &str,
    ) -> io::Result<String> {
        if metadata.contains('\0') {
            return Err(invalid("NUL in metadata"));
        }
        self.check_commit(output)?;
        self.expect_tip(branch, expected)?;
        let tree = self.object(&["rev-parse", &format!("{expected}^{{tree}}")], "")?;
        if branch == self.branch && self.git_dir.join("index.lock").try_exists()? {
            return Err(io::Error::other("checkout busy, reopen before retrying"));
        }
        let id = self.object(
            &["commit-tree", &tree, "-p", expected, "-p", output],
            &format!("Record output\n{EVENT}{metadata}"),
        )?;
        if self.metadata(&id)? != metadata {
            return Err(invalid("stored metadata differs from submission"));
        }
        self.publish(branch, expected, &id, None, metadata, None)?;
        Ok(id)
    }

    /// The plain file holding exactly one stream's bytes, while this
    /// repository still has its copy. The file is read-only and never changes.
    /// A link, a directory or anything else in its place is no copy.
    /// It is named by the output commit, or by the action when the text was
    /// recorded with the event.
    ///
    /// # Errors
    /// Requires a full commit ID and a stream name.
    pub fn output_file(&self, output: &str, name: &str) -> io::Result<Option<PathBuf>> {
        Ok(self.copy_of(output, name)?.map(|(path, _)| path))
    }

    /// Size of one stream in bytes, without reading it.
    ///
    /// # Errors
    /// Missing output or stream.
    pub fn output_len(&self, output: &str, name: &str) -> io::Result<u64> {
        if let Some((_, file)) = self.copy_of(output, name)? {
            return Ok(file.metadata()?.len());
        }
        let size = self.git(&["cat-file", "-s", &format!("{output}:{}", stream(name)?)])?;
        size.trim_end()
            .parse()
            .map_err(|_| invalid("unreadable output size"))
    }

    /// Copy a half-open byte range of one stream through a fixed buffer.
    /// The plain copy is read by position. Without it Git streams the object
    /// and the bytes before the range are discarded as they pass.
    ///
    /// # Errors
    /// Refuses a range outside the stream and reports read or write failures.
    pub fn copy_output(
        &self,
        output: &str,
        name: &str,
        range: Range<u64>,
        to: &mut impl Write,
    ) -> io::Result<u64> {
        let total = self.output_len(output, name)?;
        if range.start > range.end || range.end > total {
            return Err(invalid("range outside the recorded output"));
        }
        let len = range.end - range.start;
        let done = if let Some((_, mut file)) = self.copy_of(output, name)? {
            file.seek(SeekFrom::Start(range.start))?;
            copy(&mut file, len, to)?
        } else {
            let mut command = self.command();
            command.args(STREAMED);
            let mut child = command
                .args(["cat-file", "blob", &format!("{output}:{name}")])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()?;
            let mut pipe = child
                .stdout
                .take()
                .ok_or_else(|| io::Error::other("git gave no output pipe"))?;
            let result = copy(&mut pipe, range.start, &mut io::sink())
                .and_then(|_| copy(&mut pipe, len, to));
            // The rest of the object is not wanted. Always reap.
            drop(pipe);
            let _ = child.kill();
            child.wait()?;
            result?
        };
        if done == len {
            Ok(done)
        } else {
            Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "recorded output ended early",
            ))
        }
    }

    /// Read a small range into memory. The caller bounds the range.
    ///
    /// # Errors
    /// As for [`History::copy_output`].
    pub fn read_output(&self, output: &str, name: &str, range: Range<u64>) -> io::Result<Vec<u8>> {
        let mut data = Vec::new();
        self.copy_output(output, name, range, &mut data)?;
        Ok(data)
    }
}
