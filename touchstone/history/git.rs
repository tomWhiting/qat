//! Git object and ref operations. Never stage the checkout as a whole.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "One Git result, arguments and error context"
)]
use super::{History, invalid};
use std::fmt::Write as _;
use std::fs::File;
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

pub fn nonce() -> u64 {
    RandomState::new().hash_one(())
}

pub fn revision(id: &str) -> io::Result<()> {
    if id.len() == 40 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        Ok(())
    } else {
        Err(invalid("expected a full lowercase SHA-1 commit ID"))
    }
}

pub fn prefix(branch: &str) -> io::Result<()> {
    if !branch
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"-_./".contains(&b))
    {
        return Err(invalid("invalid branch prefix"));
    }
    Ok(())
}

pub fn head(branch: &str) -> io::Result<String> {
    prefix(branch)?;
    if branch.split('/').any(|part| {
        !part.starts_with(|c: char| c.is_ascii_alphanumeric())
            || part.ends_with('.')
            || Path::new(part)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("lock"))
            || part.contains("..")
    }) || branch == "HEAD"
        || revision(branch).is_ok()
    {
        return Err(invalid("invalid conversation branch"));
    }
    Ok(format!("refs/heads/{branch}"))
}

fn stamp(value: &str) -> io::Result<()> {
    let bad = || invalid("expected YYYY/MM/DD/HHMMSS");
    if value.len() != 17
        || !value.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 | 10 => b == b'/',
            _ => b.is_ascii_digit(),
        })
    {
        return Err(bad());
    }
    let number = |s: &str| s.parse::<u32>().map_err(|_| bad());
    let year = number(&value[..4])?;
    let days = match number(&value[5..7])? {
        2 if year.is_multiple_of(400) || year.is_multiple_of(4) && !year.is_multiple_of(100) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        _ => return Err(bad()),
    };
    if !(1..=days).contains(&number(&value[8..10])?)
        || number(&value[11..13])? > 23
        || number(&value[13..15])? > 59
        || number(&value[15..])? > 59
    {
        return Err(bad());
    }
    Ok(())
}

pub fn path(value: &str) -> io::Result<()> {
    let bad = || invalid("expected a dated Markdown path");
    let stem = value.strip_suffix(".md").ok_or_else(bad)?;
    if let Some((date, suffix)) = stem.split_once('-') {
        // Direct submissions use a nonce so the shell can see the file
        // without waiting on Git for a name reservation.
        if suffix.len() == 16 && suffix.bytes().all(|b| b.is_ascii_hexdigit()) {
            return stamp(date);
        }
        if suffix.starts_with('0')
            || !suffix.bytes().all(|b| b.is_ascii_digit())
            || !matches!(suffix.parse::<usize>(), Ok(2..))
        {
            return Err(bad());
        }
        stamp(date)
    } else {
        stamp(stem)
    }
}

// Observation names contain only the host's encoded identity. Split long
// components without hashing so that a collision cannot retarget a read.
pub fn observation(key: &str) -> io::Result<String> {
    if key.is_empty()
        || !key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
    {
        return Err(invalid("invalid observation key"));
    }
    let mut name = String::from("refs/touchstone/seen");
    for chunk in key.as_bytes().chunks(120) {
        name.push('/');
        name.push_str(std::str::from_utf8(chunk).expect("ASCII"));
    }
    name.push_str("/id");
    Ok(name)
}

impl History {
    pub(super) fn observation(&self, key: &str) -> io::Result<String> {
        let name = observation(key)?;
        if self.branch == "main" {
            Ok(name)
        } else {
            Ok(name.replacen("/seen/", &format!("/branches/{}/", self.branch), 1))
        }
    }
    pub(super) fn command(&self) -> Command {
        #[cfg(test)]
        super::interruption::COMMANDS.update(|n| n + 1);
        let mut command = Command::new("git");
        // In particular, never inherit a hook's repository or index.
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("GIT_") {
                command.env_remove(key);
            }
        }
        command
            .current_dir(&self.root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .args([
                "--no-replace-objects",
                "--literal-pathspecs",
                "--git-dir=.git",
                "--work-tree=.",
                "-c",
                "user.name=Touchstone",
                "-c",
                "user.email=history@localhost",
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "core.fsmonitor=false",
                "-c",
                "commit.gpgSign=false",
                "-c",
                "core.fsync=all",
            ]);
        command
    }

    /// Read the shared runtime prompt, independent of the selected worktree.
    /// # Errors
    /// Reject indirect, malformed or damaged prompt objects.
    pub fn pinned_system(&self) -> io::Result<Option<String>> {
        let row = self.git(&[
            "for-each-ref",
            "--count=1",
            "--format=%(refname) %(symref) %(objecttype) %(objectname)",
            "refs/touchstone/system",
        ])?;
        if row.is_empty() {
            return Ok(None);
        }
        let id = row
            .trim_end()
            .strip_prefix("refs/touchstone/system  blob ")
            .ok_or_else(|| invalid("invalid session prompt reference"))?;
        revision(id)?;
        let text = self.git(&["cat-file", "blob", id])?;
        if self.object(&["hash-object", "--stdin"], &text)? != id {
            return Err(invalid("damaged session prompt"));
        }
        Ok(Some(text))
    }

    /// Publish once for the entire conversation. Concurrent starters share the winner.
    /// # Errors
    /// Refuse empty or unpublishable prompts.
    pub fn pin_system(&self, text: &str) -> io::Result<String> {
        if text.trim().is_empty() || text.contains('\0') {
            return Err(invalid("invalid session prompt"));
        }
        let id = self.object(&["hash-object", "-w", "--stdin"], text)?;
        match self.git(&[
            "update-ref",
            "--no-deref",
            "refs/touchstone/system",
            &id,
            "",
        ]) {
            Ok(_) => Ok(text.to_owned()),
            Err(e) => self.pinned_system()?.ok_or(e),
        }
    }

    /// Recover the most recent native root instructions from pre-pin histories.
    /// # Errors
    /// Requires a readable main branch and intact evidence.
    pub fn last_system_event(&self) -> io::Result<Option<String>> {
        let id = self.git(&[
            "log",
            "--first-parent",
            "-1",
            "--format=%H",
            "--all-match",
            "--grep=^Event: message$",
            "--grep=^Role: user$",
            "--grep=^Observation: complete-",
            "--grep=^System: ",
            "refs/heads/main",
        ])?;
        if id.is_empty() {
            Ok(None)
        } else {
            self.description(id.trim_end()).map(Some)
        }
    }

    /// Give a worker its own ordinary checkout, adjacent to the primary one.
    /// # Errors
    /// Reject unsafe names, existing destinations and unavailable branches.
    pub fn worktree(&self, branch: &str) -> io::Result<()> {
        head(branch)?;
        if !branch.starts_with("job-") || branch.contains('/') {
            return Err(invalid("invalid worker name"));
        }
        let dir = format!("../{branch}");
        if self.root.join(&dir).symlink_metadata().is_ok() {
            return Err(invalid("worker directory already exists"));
        }
        self.git(&["worktree", "add", "--quiet", &dir, branch])?;
        Ok(())
    }

    /// Bring a new result into a linked checkout without discarding local edits.
    /// # Errors
    /// Refuses a switched branch, conflicting changes or an unrelated checkout.
    pub fn update_worktree(&self, branch: &str, old: &str, new: &str) -> io::Result<()> {
        let reference = head(branch)?;
        revision(old)?;
        revision(new)?;
        if !branch.starts_with("job-") || branch.contains('/') {
            return Err(invalid("invalid worker name"));
        }
        let dir = self.root.join("..").join(branch);
        if !dir.try_exists()? {
            return Ok(());
        }
        if !dir.symlink_metadata()?.is_dir() || !dir.join(".git").symlink_metadata()?.is_file() {
            return Err(invalid("worker checkout changed"));
        }
        let worker = Self::linked(&dir)?;
        if worker.git(&["symbolic-ref", "HEAD"])?.trim() != reference || worker.tip(branch)? != new
        {
            return Err(invalid("worker branch changed"));
        }
        worker.git(&["read-tree", "-m", "-u", old, new])?;
        Ok(())
    }

    pub(super) fn git(&self, args: &[&str]) -> io::Result<String> {
        run(self.command(), args, "")
    }

    pub(super) fn index(&self, index: &Path, args: &[&str]) -> io::Result<String> {
        let mut command = self.command();
        command.env("GIT_INDEX_FILE", index);
        run(command, args, "")
    }

    pub(super) fn object(&self, args: &[&str], data: &str) -> io::Result<String> {
        let output = run(self.command(), args, data)?;
        let id = output.trim_end();
        revision(id)?;
        Ok(id.to_owned())
    }

    // Ask for the commit type and the exact ls-tree blob in one invocation.
    // The path must already have passed the regular-file mode check. Git
    // appends a single LF after the payload, including for an empty object.
    pub(super) fn contents(&self, commit: &str, blob: Option<&str>) -> io::Result<String> {
        revision(commit)?;
        let (query, header) = if let Some(id) = blob {
            revision(id)?;
            (format!("info {commit}\ncontents {id}\n"), "commit\nblob\n")
        } else {
            (format!("contents {commit}\n"), "commit\n")
        };
        let mut data = run(
            self.command(),
            &["cat-file", "--batch-command=%(objecttype)"],
            &query,
        )?;
        if !data.starts_with(header) || data.pop() != Some('\n') {
            return Err(invalid(
                "missing pinned object or unexpected Git object type",
            ));
        }
        data.drain(..header.len());
        Ok(data)
    }

    pub(super) fn check_commit(&self, id: &str) -> io::Result<()> {
        revision(id)?;
        if self.git(&["cat-file", "-t", id])? != "commit\n" {
            return Err(invalid("expected a commit"));
        }
        Ok(())
    }

    pub(super) fn check_branch(&self) -> io::Result<()> {
        if self.git(&["symbolic-ref", "HEAD"])? != format!("refs/heads/{}\n", self.branch) {
            return Err(invalid("checkout switched branches"));
        }
        Ok(())
    }

    pub(super) fn expect_tip(&self, branch: &str, expected: &str) -> io::Result<()> {
        revision(expected)?;
        if self.tip(branch)? != expected {
            return Err(io::Error::other(
                "stale branch tip, review current revision",
            ));
        }
        Ok(())
    }

    pub(super) fn blob(&self, commit: &str, path: &str) -> io::Result<Option<String>> {
        let entry = self.git(&["ls-tree", "-z", commit, "--", path])?;
        if entry.is_empty() {
            return Ok(None);
        }
        let id = entry
            .strip_prefix("100644 blob ")
            .and_then(|s| s.strip_suffix(&format!("\t{path}\0")))
            .ok_or_else(|| invalid("expected a regular Markdown file"))?;
        revision(id)?;
        Ok(Some(id.to_owned()))
    }

    // Rebuild reservations from the child's first-parent creations, not the
    // parent's refs (which also cover later turns and private workers). Keep
    // the original ID even if the file has since been edited or deleted.
    pub(super) fn reserve_prefix(&self, start: &str) -> io::Result<()> {
        // No inherited observation index. Use the ordinary Git-only lookup.
        let mut transaction = format!("delete refs/touchstone/index-base {start}\n");
        self.context(|pins, batch| {
            for pin in pins {
                // description verifies the first Body against the single added
                // dated file. Reject conflicting fields rather than picking one.
                let event = batch.description(&pin)?;
                let one = |prefix: &str| {
                    let mut values = event.lines().filter_map(|line| line.strip_prefix(prefix));
                    let value = values.next()?;
                    values.next().is_none().then_some(value)
                };
                let (Some("message"), Some(path)) = (one("Event: "), one("Body: ")) else {
                    return Err(invalid("ambiguous message creation"));
                };
                writeln!(
                    transaction,
                    "create refs/touchstone/messages/{path} {}",
                    pin.revision
                )
                .expect("write to string");
            }
            Ok(())
        })?;
        run(
            self.command(),
            &["update-ref", "--no-deref", "--stdin"],
            &transaction,
        )
        .map(drop)
    }

    // A creation ref reserves the dated path across branches. It is written
    // in the same Git transaction as the branch advance, never on a stale CAS.
    pub(super) fn allocate(&self, date: &str) -> io::Result<String> {
        stamp(date)?;
        let refs = self.git(&[
            "for-each-ref",
            "--sort=version:refname",
            "--format=%(refname:lstrip=3)",
            &format!("refs/touchstone/messages/{date}*"),
        ])?;
        if refs.is_empty() {
            return Ok(format!("{date}.md"));
        }
        // A fork can inherit 1 and 3 without a worker's 2. Start at the
        // usual count + 1, then skip occupied suffixes in numeric order.
        let mut next = refs.lines().count() + 1;
        let mut candidate = format!("{date}-{next}.md");
        for reserved in refs.lines() {
            if reserved == candidate {
                next += 1;
                candidate = format!("{date}-{next}.md");
            }
        }
        Ok(candidate)
    }

    pub(super) fn commit(
        &self,
        tree: &str,
        expected: &str,
        description: &str,
    ) -> io::Result<String> {
        revision(tree)?;
        self.object(&["commit-tree", tree, "-p", expected], description)
    }

    pub(super) fn publish(
        &self,
        branch: &str,
        expected: &str,
        commit: &str,
        new_path: Option<&str>,
        facts: &str,
        intent: Option<&mut File>,
    ) -> io::Result<()> {
        let mut transaction = format!("update {} {commit} {expected}\n", head(branch)?);
        if branch == self.branch {
            for key in facts
                .lines()
                .filter_map(|l| l.strip_prefix("Observation: "))
            {
                let name = self.observation(key)?;
                // A recorded body has a single original. Metadata cursors
                // (such as the last delivery in a turn) can move.
                let op = if new_path.is_some() {
                    "create"
                } else {
                    "update"
                };
                writeln!(transaction, "{op} {name} {commit}").expect("write to string");
            }
        }
        if let Some(path) = new_path {
            let _ = writeln!(
                transaction,
                "create refs/touchstone/messages/{path} {commit}"
            );
        }
        let args = ["update-ref", "--no-deref", "--stdin"];
        let result = if let Some(file) = intent {
            // Pass the locked descriptor through to Git. If our process dies
            // while Git is still publishing, recovery must not race the child.
            use std::io::{Seek, SeekFrom};
            let offset = file.stream_position()?;
            file.write_all(transaction.as_bytes())?;
            file.sync_all()?;
            file.seek(SeekFrom::Start(offset))?;
            let status = self
                .command()
                .args(args)
                .stdin(file.try_clone()?)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()?;
            if status.success() {
                Ok(())
            } else {
                Err(io::Error::other(format!(
                    "git update-ref failed ({status})"
                )))
            }
        } else {
            run(self.command(), &args, &transaction).map(drop)
        };
        if let Err(error) = result {
            self.expect_tip(branch, expected)?;
            if let Some(path) = new_path
                && self
                    .object(
                        &[
                            "show-ref",
                            "--verify",
                            "--hash",
                            &format!("refs/touchstone/messages/{path}"),
                        ],
                        "",
                    )
                    .is_ok()
            {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "message path just reserved",
                ));
            }
            return Err(io::Error::other(format!(
                "publication failed, check ref locks: {error}"
            )));
        }
        Ok(())
    }
}

// Git reads this one input before emitting its one output. Always reap, even on malformed UTF-8.
pub fn run(mut command: Command, args: &[&str], data: &str) -> io::Result<String> {
    let mut child = command
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let written = child
        .stdin
        .take()
        .expect("piped stdin")
        .write_all(data.as_bytes());
    let mut output = String::new();
    let read = child
        .stdout
        .take()
        .expect("piped stdout")
        .read_to_string(&mut output);
    let status = child.wait()?;
    written?;
    read?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "git {} failed ({status})",
            args[0]
        )));
    }
    Ok(output)
}
