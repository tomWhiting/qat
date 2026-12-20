//! Each linked checkout owns its index. Build the proposed tree from the expected
//! commit and prepare the user's index separately while holding its lock.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "One checkout, selected file contents, path arguments and recovery diagnostics"
)]
use super::{Edit, History, Pin, Source, git, invalid};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Read, Write};
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

pub fn private_root(root: &Path) -> io::Result<PathBuf> {
    let mut dir = fs::DirBuilder::new();
    #[cfg(unix)]
    dir.mode(0o700);
    match dir.create(root) {
        Ok(()) => (),
        Err(e)
            if e.kind() == io::ErrorKind::AlreadyExists
                && root.symlink_metadata()?.is_dir()
                && fs::read_dir(root)?.next().is_none() =>
        {
            #[cfg(unix)]
            fs::set_permissions(root, fs::Permissions::from_mode(0o700))?;
        }
        Err(e) => return Err(e),
    }
    root.canonicalize()
}

struct Scratch {
    dir: PathBuf,
    pending: bool,
}
impl Drop for Scratch {
    fn drop(&mut self) {
        if self.pending {
            return;
        }
        // Never recursively discard a moved draft on a failed publication.
        for name in ["tree", "index", "next", "intent"] {
            let _ = fs::remove_file(self.dir.join(name));
        }
        let _ = fs::remove_dir(&self.dir);
    }
}

fn read_file(path: &Path) -> io::Result<String> {
    stable_file(path, |mut file, len| {
        let mut body = String::new();
        if file.read_to_string(&mut body)? as u64 != len {
            return Err(io::Error::other("file changed during capture, retry"));
        }
        Ok(body)
    })
}

fn stable_file<T>(path: &Path, read: impl FnOnce(File, u64) -> io::Result<T>) -> io::Result<T> {
    let before = path.symlink_metadata()?;
    if !before.is_file() {
        return Err(invalid("expected a regular file"));
    }
    let file = File::open(path)?;
    #[cfg(unix)]
    let opened = file.metadata()?;
    let body = read(file, before.len())?;
    let after = path.symlink_metadata()?;
    #[cfg(unix)]
    if before.ino() != opened.ino()
        || before.dev() != opened.dev()
        || after.ino() != opened.ino()
        || after.dev() != opened.dev()
    {
        return Err(io::Error::other(
            "editor replaced file during capture, retry",
        ));
    }
    if !after.is_file() || before.len() != after.len() || before.modified()? != after.modified()? {
        return Err(io::Error::other("file changed during capture, retry"));
    }
    Ok(body)
}

impl History {
    fn location(&self, path: &str, create: bool) -> io::Result<PathBuf> {
        git::path(path)?;
        let mut dir = self.root.clone();
        for component in path.split('/').take(3) {
            dir.push(component);
            if create
                && let Err(e) = fs::create_dir(&dir)
                && e.kind() != io::ErrorKind::AlreadyExists
            {
                return Err(e);
            }
            if !dir.symlink_metadata()?.is_dir() {
                return Err(invalid("expected a real date directory"));
            }
        }
        Ok(self.root.join(path))
    }

    /// Check a dated file for display. Fail closed on links, concurrent
    /// replacement or modification, and any error accessing the checkout.
    #[must_use]
    pub fn matches(&self, path: &str, check: impl FnOnce(File, u64) -> bool) -> bool {
        self.location(path, false)
            .and_then(|path| stable_file(&path, |file, len| Ok(check(file, len))))
            .unwrap_or(false)
    }

    /// A mutable working file is suitable for display only while it
    /// matches the original. On any doubt use the pinned bytes instead.
    #[must_use]
    pub fn unchanged(&self, path: &str, body: &str) -> bool {
        self.matches(path, |mut file, len| {
            let mut page = [0; 8192];
            body.len() as u64 == len
                && body.as_bytes().chunks(page.len()).all(|chunk| {
                    let bytes = &mut page[..chunk.len()];
                    file.read_exact(bytes).is_ok() && bytes == chunk
                })
        })
    }

    /// Expose a complete Markdown prompt before delivery, without running Git.
    /// # Errors
    /// Fails on an unsafe path, name collision or write error.
    pub fn post(&self, stamp: &str, body: &str) -> io::Result<String> {
        let name = format!("{stamp}-{:016x}.md", git::nonce());
        let path = self.location(&name, true)?;
        let draft = path.with_extension("pending");
        let mut file = File::create_new(&draft)?;
        file.write_all(body.as_bytes())?;
        file.sync_all()?;
        fs::hard_link(&draft, &path)?;
        fs::remove_file(draft)?;
        Ok(name)
    }

    /// Commit exactly the prompt the caller sent, including its observation key.
    /// # Errors
    /// As for an ordinary message. A concurrent editor revision stays in place.
    pub fn commit_post(
        &self,
        expected: &str,
        path: &str,
        body: &str,
        facts: &str,
    ) -> io::Result<Pin> {
        if facts.contains('\0') {
            return Err(invalid("invalid message facts"));
        }
        let source = Source {
            revision: expected,
            path,
            bytes: None,
        };
        self.write(&self.branch, &source, body, Edit::Posted(facts))
    }

    fn prepare_index(&self, scratch: &Path, current: &Source<'_>, blob: &str) -> io::Result<()> {
        self.check_branch()?;
        let actual = self.git_dir.join("index");
        let index = scratch.join("index");
        if actual.try_exists()? {
            fs::copy(actual, &index)?;
        }
        if !self
            .index(
                &index,
                &[
                    "diff-index",
                    "--cached",
                    "--name-only",
                    current.revision,
                    "--",
                    current.path,
                ],
            )?
            .is_empty()
        {
            return Err(io::Error::other("document has staged changes"));
        }
        self.index(
            &index,
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                "100644",
                blob,
                current.path,
            ],
        )?;
        Ok(())
    }

    fn candidate(
        &self,
        dir: &Path,
        current: &Source<'_>,
        body: &str,
        edit: Edit<'_>,
    ) -> io::Result<(String, String)> {
        let index = dir.join("tree");
        let blob = self.object(&["hash-object", "-w", "--stdin"], body)?;
        self.index(&index, &["read-tree", current.revision])?;
        self.index(
            &index,
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                "100644",
                &blob,
                current.path,
            ],
        )?;
        let tree = self.index(&index, &["write-tree"])?;
        let revision = self.commit(
            tree.trim_end(),
            current.revision,
            &edit.description(current.path, body),
        )?;
        // hash-object -w may reuse a corrupt loose object. Verify the
        // proposed commit through the same path that readers will resolve.
        let (stored, bytes) = self.load(&revision, current.path)?;
        if stored != blob || bytes != body {
            return Err(invalid("stored body differs from submission"));
        }
        Ok((blob, revision))
    }

    pub(super) fn write(
        &self,
        branch: &str,
        current: &Source<'_>,
        submitted: &str,
        edit: Edit<'_>,
    ) -> io::Result<Pin> {
        git::path(current.path)?;
        if current.bytes.is_some() {
            return Err(invalid("expected a whole target document"));
        }
        self.expect_tip(branch, current.revision)?;
        let new = matches!(edit, Edit::Message(_) | Edit::Posted(_));
        let previous = if new {
            if self.blob(current.revision, current.path)?.is_some() {
                return Err(invalid("message path already exists"));
            }
            None
        } else {
            Some(self.read(current)?)
        };
        let captured;
        let body = if matches!(edit, Edit::Capture) {
            captured = read_file(&self.location(current.path, false)?)?;
            if previous.as_deref() == Some(&captured) {
                self.check_branch()?;
                self.expect_tip(branch, current.revision)?;
                return Ok(Pin {
                    revision: current.revision.to_owned(),
                    path: current.path.to_owned(),
                });
            }
            &captured
        } else {
            submitted
        };
        let nonce = git::nonce();
        let dir = self.git_dir.join(format!("touchstone-{nonce:016x}"));
        fs::create_dir(&dir)?;
        let mut scratch = Scratch {
            dir,
            pending: false,
        };
        let (blob, revision) = self.candidate(&scratch.dir, current, body, edit)?;
        let path = new.then_some(current.path);
        let facts = edit.facts();
        if branch == self.branch {
            let file = self.location(current.path, new)?;
            prepare_body(&scratch.dir, &file, previous.as_deref(), body, edit)?;
            let mut intent = File::create_new(scratch.dir.join("intent"))?;
            intent.try_lock()?;
            writeln!(
                intent,
                "touchstone {nonce:016x} {} {revision} {}",
                current.revision, current.path
            )?;
            let lock = self.git_dir.join("index.lock");
            fs::hard_link(scratch.dir.join("intent"), &lock)?;
            scratch.pending = true;
            if let Err(error) = self.prepare_index(&scratch.dir, current, &blob) {
                fs::remove_file(lock)?;
                scratch.pending = false;
                return Err(error);
            }
            #[cfg(test)]
            super::interruption::stop("prepared");
            if let Err(error) = self.publish(
                branch,
                current.revision,
                &revision,
                path,
                facts,
                Some(&mut intent),
            ) {
                if self.tip(&self.branch)? != revision {
                    fs::remove_file(lock)?;
                    scratch.pending = false;
                    return Err(error);
                }
                return Err(io::Error::other(format!(
                    "publication uncertain for {revision}, reopen before retry: {error}"
                )));
            }
            #[cfg(test)]
            super::interruption::stop("published");
            if let Err(e) = self.finish(&scratch.dir, &file, previous.as_deref(), false) {
                return Err(io::Error::other(format!(
                    "recorded {revision}, checkout incomplete, reopen and inspect {}: {e}",
                    scratch.dir.display()
                )));
            }
            scratch.pending = false;
        } else {
            self.publish(branch, current.revision, &revision, path, facts, None)?;
        }
        Ok(Pin {
            revision,
            path: current.path.to_owned(),
        })
    }

    // Recovery only owns our linked index lock. A normal Git writer may
    // have a binary index here and must never have its lock removed.
    pub(super) fn recover(&self) -> io::Result<()> {
        let lock = self.git_dir.join("index.lock");
        let mut intent = match File::open(&lock) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            result => result?,
        };
        match intent.try_lock() {
            Ok(()) => (),
            Err(fs::TryLockError::WouldBlock) => return Ok(()),
            Err(fs::TryLockError::Error(e)) => return Err(e),
        }
        #[cfg(unix)]
        {
            let owned = intent.metadata()?;
            if !lock
                .symlink_metadata()
                .is_ok_and(|meta| meta.ino() == owned.ino() && meta.dev() == owned.dev())
            {
                return Ok(());
            }
        }
        let mut bytes = [0; 512];
        let count = intent.read(&mut bytes)?;
        let marker = &bytes[..count];
        if !marker.starts_with(b"touchstone ") {
            return Ok(());
        }
        let bad = || invalid("incomplete Touchstone index lock, inspect before retry");
        let line = std::str::from_utf8(marker)
            .map_err(|_| bad())?
            .split_once('\n')
            .ok_or_else(bad)?
            .0;
        let mut fields = line.split(' ').skip(1);
        let nonce = u64::from_str_radix(fields.next().ok_or_else(bad)?, 16).map_err(|_| bad())?;
        let old = fields.next().ok_or_else(bad)?;
        let new = fields.next().ok_or_else(bad)?;
        let path = fields.next().ok_or_else(bad)?;
        git::revision(old)?;
        git::revision(new)?;
        git::path(path)?;
        let mut scratch = Scratch {
            dir: self.git_dir.join(format!("touchstone-{nonce:016x}")),
            pending: true,
        };
        if read_file(&scratch.dir.join("intent"))?.as_bytes() != marker {
            return Err(bad());
        }
        let tip = self.tip(&self.branch)?;
        if tip == old {
            fs::remove_file(lock)?;
        } else if tip == new {
            let file = self.location(path, false)?;
            let source = Source {
                revision: old,
                path,
                bytes: None,
            };
            let previous = match self.read(&source) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                result => Some(result?),
            };
            let submitted = self.read(&Source {
                revision: new,
                ..source
            })?;
            let next = scratch.dir.join("next");
            if next.try_exists()?
                && read_file(&next)? != submitted
                && (!file.try_exists()? || previous.as_deref() == Some(read_file(&file)?.as_str()))
            {
                return Err(invalid("checkout data changed during recovery"));
            }
            self.finish(&scratch.dir, &file, previous.as_deref(), true)?;
        } else {
            return Err(invalid(
                "main moved during interrupted installation, inspect .git/index.lock",
            ));
        }
        scratch.pending = false;
        Ok(())
    }

    fn finish(
        &self,
        dir: &Path,
        file: &Path,
        previous: Option<&str>,
        recovering: bool,
    ) -> io::Result<()> {
        let index = dir.join("index");
        if index.try_exists()? {
            fs::rename(index, self.git_dir.join("index"))?;
        }
        let next = dir.join("next");
        if next.try_exists()? {
            install(dir, file, previous, recovering)?;
        }
        #[cfg(test)]
        super::interruption::stop("installed");
        fs::remove_file(self.git_dir.join("index.lock"))
    }
}

impl Edit<'_> {
    const fn facts(&self) -> &str {
        if let Self::Message(facts) | Self::Posted(facts) = self {
            facts
        } else {
            ""
        }
    }
    fn description(&self, path: &str, body: &str) -> String {
        let kind = match self {
            Self::Message(_) | Self::Posted(_) => "message",
            Self::Revision => "revision",
            Self::Capture => "save",
            Self::Accept(_) => "accept",
        };
        let label = self
            .facts()
            .lines()
            .find_map(|line| line.strip_prefix("Role: "))
            .unwrap_or(kind);
        let summary = super::subject(
            body.lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or(path),
        );
        let mut event = format!("{label} · {summary}\n\nEvent: {kind}\nBody: {path}\n");
        if let Self::Message(facts) | Self::Posted(facts) = self {
            event.push_str(facts);
        }
        if let Self::Accept(source) = self {
            let _ = writeln!(event, "Source: {}:{}", source.revision, source.path);
            if let Some(range) = &source.bytes {
                let _ = writeln!(event, "Bytes: {}..{}", range.start, range.end);
            }
        }
        event
    }
}

// Rename the exact displaced file into private storage before checking it.
// Link into an empty name only, never overwrite a racing editor replacement.
fn install(dir: &Path, file: &Path, previous: Option<&str>, recovering: bool) -> io::Result<()> {
    let displaced = dir.join("previous");
    if recovering && file.try_exists()? {
        let actual = read_file(file)?;
        if displaced.try_exists()? {
            if previous == Some(read_file(&displaced)?.as_str()) {
                fs::remove_file(displaced)?;
            } else {
                return Err(io::Error::other(format!(
                    "two concurrent drafts, inspect {}",
                    displaced.display()
                )));
            }
            return Ok(());
        }
        if previous != Some(&actual) {
            return Ok(());
        }
    }
    if let Some(old) = previous {
        if !displaced.try_exists()? {
            fs::rename(file, &displaced)?;
            #[cfg(test)]
            super::interruption::stop("displaced");
        }
        if !read_file(&displaced).is_ok_and(|text| text == old) {
            fs::hard_link(&displaced, file)?;
            fs::remove_file(displaced)?;
            return Err(io::Error::other("concurrent editor save preserved"));
        }
    }
    fs::hard_link(dir.join("next"), file)?;
    fs::remove_file(dir.join("next"))?;
    if previous.is_some() {
        fs::remove_file(displaced)?;
    }
    Ok(())
}

fn prepare_body(
    dir: &Path,
    file: &Path,
    previous: Option<&str>,
    body: &str,
    edit: Edit<'_>,
) -> io::Result<()> {
    // Never install over an edit made after the prompt became visible.
    if matches!(edit, Edit::Posted(_)) {
        return Ok(());
    }
    let capture = matches!(edit, Edit::Capture);
    let replace = match previous {
        None if file.symlink_metadata().is_ok() => {
            return Err(invalid("pending file at message path"));
        }
        None => true,
        Some(old) => {
            let actual = read_file(file)?;
            if actual != body && (capture || actual != old) {
                return Err(io::Error::other(
                    "pending editor change, capture and review again",
                ));
            }
            actual != body
        }
    };
    if replace {
        let mut next = File::create_new(dir.join("next"))?;
        next.write_all(body.as_bytes())?;
        next.sync_all()?;
    }
    Ok(())
}
