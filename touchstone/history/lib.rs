//! History owns revision lookup and the exact bytes read from storage.
#![forbid(unsafe_code)]

use touchstone::Source;

/// Already retrieved by the caller. The repository reader must establish
/// provenance before constructing this view.
#[derive(Debug)]
pub struct Snapshot<'a> {
    pub revision: &'a str,
    pub path: &'a str,
    pub body: &'a str,
}

impl<'a> Snapshot<'a> {
    /// Never substitute a newer body or round a selection to a character boundary.
    #[must_use]
    pub fn select(&self, source: &Source<'_>) -> Option<&'a str> {
        if self.revision != source.revision || self.path != source.path {
            return None;
        }
        match &source.bytes {
            None => Some(self.body),
            Some(range) if range.is_empty() => None,
            Some(range) => self.body.get(range.clone()),
        }
    }
}

mod checkout;
mod context;
pub use context::{Batch, Identity, Message};
mod git;
mod home;
mod output;
pub use home::{begin, home, item_key, resume, resume_turn, session, sessions, stamp};
pub use output::{CHUNK, STREAMS, copy};

#[derive(Clone, Copy)]
enum Edit<'a> {
    Message(&'a str),
    Posted(&'a str),
    Revision,
    Capture,
    Accept(&'a Source<'a>),
}

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const EVENT: &str = "\nEvent: metadata\n\n";

#[expect(clippy::disallowed_types, reason = "Brief single-line Git subject")]
fn subject(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(72).collect()
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

/// Private Git checkout. All calls block and belong off the render thread.
#[derive(Debug)]
#[expect(
    clippy::disallowed_types,
    reason = "One canonical checkout path per recorder"
)]
pub struct History {
    root: PathBuf,
    git_dir: PathBuf,
    branch: String,
}

/// An immutable whole document in this repository.
#[expect(
    clippy::disallowed_types,
    reason = "Returned pins own one object ID and dated path"
)]
#[derive(Debug, Clone, PartialEq)]
pub struct Pin {
    pub revision: String,
    pub path: String,
}

impl Eq for Pin {}

impl Pin {
    #[must_use]
    pub fn source(&self) -> Source<'_> {
        Source {
            revision: &self.revision,
            path: &self.path,
            bytes: None,
        }
    }
}

/// Whole documents for side-by-side review. No automatic resolution.
#[derive(Debug)]
#[expect(
    clippy::disallowed_types,
    reason = "Three UTF-8 snapshots for comparison"
)]
pub struct Comparison {
    pub base: String,
    pub current: String,
    pub proposal: String,
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "Git arguments and owned results for the requested sources or listing"
)]
impl History {
    /// Initialise a new conversation in a new or empty directory.
    ///
    /// # Errors
    /// Fails on existing contents, filesystem errors or Git failure.
    pub fn create(root: &Path) -> io::Result<Self> {
        let root = checkout::private_root(root)?;
        let history = Self {
            git_dir: root.join(".git"),
            branch: "main".into(),
            root,
        };
        history.git(&[
            "init",
            "-q",
            "--template=",
            "--object-format=sha1",
            "--initial-branch=main",
        ])?;
        let tree = history.object(&["mktree"], "")?;
        let start = history.object(
            &["commit-tree", &tree],
            &format!("Start conversation\n\nRepository: {:016x}\n", git::nonce()),
        )?;
        history.fork("main", &start)?;
        history.git(&["update-ref", "refs/touchstone/index-base", &start])?;
        // Keep manual repacks on the same streaming threshold as Shell output.
        history.git(&["config", "--local", "core.bigFileThreshold", "1m"])?;
        history.git(&["config", "--local", "touchstone.version", "1"])?;
        Ok(history)
    }

    /// Reopen without rewriting a pending editor save.
    ///
    /// # Errors
    /// Requires an initialised conversation checkout on main.
    pub fn open(root: &Path) -> io::Result<Self> {
        let history = Self::checkout(root)?;
        history.check_branch()?;
        history.recover()?;
        history.tip("main")?;
        Ok(history)
    }

    fn checkout(root: &Path) -> io::Result<Self> {
        let root = fs::canonicalize(root)?;
        let history = Self {
            git_dir: root.join(".git"),
            branch: "main".into(),
            root,
        };
        if !history.root.join(".git").symlink_metadata()?.is_dir()
            || history.git(&["config", "--local", "--get", "touchstone.version"])? != "1\n"
        {
            return Err(invalid("expected a Touchstone checkout"));
        }
        Ok(history)
    }

    /// Open a linked assignment checkout. Require Git's reciprocal link
    /// and a shared repository in the same private directory.
    /// # Errors
    /// Refuse displaced, unrelated or switched worktrees.
    pub fn linked(root: &Path) -> io::Result<Self> {
        let bad = || invalid("expected a linked assignment checkout");
        let root = fs::canonicalize(root)?;
        let branch = root
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(bad)?
            .to_owned();
        git::head(&branch)?;
        let link = root.join(".git");
        if !branch.starts_with("job-") || !link.symlink_metadata()?.is_file() {
            return Err(bad());
        }
        let text = fs::read_to_string(&link)?;
        let git_dir = fs::canonicalize(text.trim_end().strip_prefix("gitdir: ").ok_or_else(bad)?)?;
        let common = git_dir.ancestors().nth(2).ok_or_else(bad)?;
        if common.file_name() != Some(".git".as_ref())
            || common.ancestors().nth(2) != root.parent()
            || git_dir.parent() != Some(common.join("worktrees").as_path())
            || fs::canonicalize(fs::read_to_string(git_dir.join("gitdir"))?.trim_end())? != link
            || fs::read_to_string(git_dir.join("commondir"))?.trim() != "../.."
        {
            return Err(bad());
        }
        let history = Self {
            root,
            git_dir,
            branch,
        };
        history.check_branch()?;
        history.recover()?;
        Ok(history)
    }

    /// Canonical directory of the current working checkout.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Branch whose index and working files belong to this checkout.
    #[must_use]
    pub fn branch(&self) -> &str {
        &self.branch
    }

    /// Per-worktree Git directory for local recorder locks.
    #[must_use]
    pub fn git_dir(&self) -> &Path {
        &self.git_dir
    }

    /// Find the last assignment receipt even after ordinary Git commits.
    /// # Errors
    /// Missing or invalid branch and missing receipt.
    pub fn receipt(&self, branch: &str) -> io::Result<String> {
        if !branch
            .strip_prefix("job-")
            .is_some_and(|id| !id.is_empty() && id.bytes().all(|c| c.is_ascii_hexdigit()))
        {
            return Err(invalid("invalid assignment name"));
        }
        self.object(
            &[
                "log",
                "-1",
                "--first-parent",
                "--format=%H",
                &format!("--grep=^{branch}\t"),
                &git::head(branch)?,
            ],
            "",
        )
    }

    /// Return the current full commit ID for an exact short branch name.
    ///
    /// # Errors
    /// Rejects invalid, missing and unreadable heads.
    pub fn tip(&self, branch: &str) -> io::Result<String> {
        let name = git::head(branch)?;
        let entry = self.git(&[
            "for-each-ref",
            "--count=1",
            "--format=%(refname) %(symref) %(objecttype) %(objectname)",
            &name,
        ])?;
        let id = entry
            .strip_prefix(&format!("{name}  commit "))
            .and_then(|s| s.strip_suffix('\n'))
            .ok_or_else(|| invalid("expected an exact branch pointing directly to a commit"))?;
        git::revision(id)?;
        Ok(id.to_owned())
    }

    /// Return matching short names, sorted by refname.
    ///
    /// # Errors
    /// Rejects unsafe patterns and incomplete listings.
    pub fn branches(&self, prefix: &str) -> io::Result<Vec<String>> {
        git::prefix(prefix)?;
        let refs = self.git(&[
            "for-each-ref",
            "--sort=refname",
            "--format=%(refname:lstrip=2)",
            &format!("refs/heads/{prefix}*"),
            &format!("refs/heads/{prefix}*/**"),
        ])?;
        refs.lines()
            .map(|name| {
                git::head(name)?;
                Ok(name.to_owned())
            })
            .collect()
    }

    /// Start an independent branch at a pinned commit, without a checkout.
    ///
    /// # Errors
    /// Requires a new branch and an existing full commit ID.
    pub fn fork(&self, branch: &str, revision: &str) -> io::Result<()> {
        self.check_commit(revision)?;
        self.git(&[
            "update-ref",
            "--no-deref",
            &git::head(branch)?,
            revision,
            "",
        ])?;
        Ok(())
    }

    /// Record caller-supplied evidence verbatim in a same-tree commit.
    ///
    /// # Errors
    /// Refuses NUL, a stale tip or failed publication.
    pub fn event(&self, branch: &str, expected: &str, metadata: &str) -> io::Result<String> {
        if metadata.contains('\0') {
            return Err(invalid("NUL in metadata"));
        }
        self.expect_tip(branch, expected)?;
        let tree = self.object(&["rev-parse", &format!("{expected}^{{tree}}")], "")?;
        if branch == self.branch && self.git_dir.join("index.lock").try_exists()? {
            return Err(io::Error::other("checkout busy, reopen before retrying"));
        }
        let label = metadata
            .lines()
            .find_map(|s| s.strip_prefix("Action: "))
            .or_else(|| metadata.lines().find_map(|s| s.strip_prefix("Delivery: ")))
            .or_else(|| metadata.lines().next().and_then(|s| s.split('\t').nth(1)))
            .unwrap_or("Record event");
        let title = subject(label);
        let id = self.commit(&tree, expected, &format!("{title}\n{EVENT}{metadata}"))?;
        if self.metadata(&id)? != metadata {
            return Err(invalid("stored metadata differs from submission"));
        }
        self.publish(branch, expected, &id, None, metadata, None)?;
        Ok(id)
    }

    /// Retrieve one metadata event by full revision, including final newlines.
    ///
    /// # Errors
    /// Refuses missing or non-metadata commits.
    pub fn metadata(&self, revision: &str) -> io::Result<String> {
        let event = self.description(revision)?;
        let data = event
            .split_once('\n')
            .and_then(|(_, rest)| rest.strip_prefix(EVENT))
            .ok_or_else(|| invalid("expected a metadata event"))?;
        Ok(data.to_owned())
    }

    /// Read verified event evidence independently of the event type.
    ///
    /// # Errors
    /// Rejects missing or damaged evidence.
    pub fn description(&self, revision: &str) -> io::Result<String> {
        let commit = self.contents(revision, None)?;
        if self.object(&["hash-object", "-t", "commit", "--stdin"], &commit)? != revision {
            return Err(invalid("damaged metadata commit"));
        }
        let data = commit
            .split_once("\n\n")
            .map(|(_, body)| body)
            .ok_or_else(|| invalid("expected a metadata event"))?;
        Ok(data.to_owned())
    }

    /// Read the exact pinned body or selected UTF-8 byte range.
    ///
    /// # Errors
    /// Refuses unsafe paths, missing evidence and invalid ranges.
    pub fn read(&self, source: &Source<'_>) -> io::Result<String> {
        let (id, body) = self.load(source.revision, source.path)?;
        if self.object(&["hash-object", "--stdin"], &body)? != id {
            return Err(invalid("damaged pinned blob"));
        }
        if source.bytes.is_none() {
            return Ok(body);
        }
        let snapshot = Snapshot {
            revision: source.revision,
            path: source.path,
            body: &body,
        };
        snapshot
            .select(source)
            .map(str::to_owned)
            .ok_or_else(|| invalid("invalid UTF-8 selection"))
    }

    fn load(&self, revision: &str, path: &str) -> io::Result<(String, String)> {
        git::path(path)?;
        git::revision(revision)?;
        let id = self
            .blob(revision, path)?
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "missing pinned document"))?;
        let body = self.contents(revision, Some(&id))?;
        Ok((id, body))
    }

    /// Inspect competing whole-file revisions without writing either.
    ///
    /// # Errors
    /// Requires a shared path, a single common base and three readable bodies.
    pub fn compare(&self, current: &Source<'_>, proposal: &Source<'_>) -> io::Result<Comparison> {
        if current.path != proposal.path || current.bytes.is_some() || proposal.bytes.is_some() {
            return Err(invalid("compare whole revisions of one document"));
        }
        let current_body = self.read(current)?;
        let proposed = self.read(proposal)?;
        let base = self.object(
            &["merge-base", "--all", current.revision, proposal.revision],
            "",
        )?;
        Ok(Comparison {
            base: self.read(&Source {
                revision: &base,
                ..current.clone()
            })?,
            current: current_body,
            proposal: proposed,
        })
    }

    /// Allocate a new dated Markdown path across all conversation branches.
    ///
    /// # Errors
    /// Requires YYYY/MM/DD/HHMMSS, a current tip, space and a successful write.
    pub fn message(
        &self,
        branch: &str,
        expected: &str,
        stamp: &str,
        body: &str,
    ) -> io::Result<Pin> {
        self.observed(branch, expected, stamp, body, "")
    }

    /// Keep event facts in the same commit as the original, outside the Markdown.
    ///
    /// # Errors
    /// Same as message. Rejects embedded NULs.
    pub fn observed(
        &self,
        branch: &str,
        expected: &str,
        stamp: &str,
        body: &str,
        facts: &str,
    ) -> io::Result<Pin> {
        if facts.contains('\0') {
            return Err(invalid("invalid message facts"));
        }
        let mut path = self.allocate(stamp)?;
        // Each retry requires another published name. Never rebase a stale submission onto a moving branch.
        loop {
            let current = Source {
                revision: expected,
                path: &path,
                bytes: None,
            };
            match self.write(branch, &current, body, Edit::Message(facts)) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    self.expect_tip(branch, expected)?;
                    let next = self.allocate(stamp)?;
                    if next == path {
                        return Err(error);
                    }
                    path = next;
                }
                result => return result,
            }
        }
    }

    /// Find the latest matching main-line event without reading any message bodies.
    ///
    /// # Errors
    /// Requires a single opaque key and a readable main branch.
    pub fn find_event(&self, key: &str) -> io::Result<Option<(String, String)>> {
        let name = self.observation(key)?;
        let refs = self.git(&[
            "for-each-ref",
            "--format=%(objectname) %(refname)",
            &name,
            "refs/touchstone/index-base",
        ])?;
        let event = refs
            .lines()
            .filter_map(|l| l.split_once(' '))
            .find(|(_, k)| *k == name);
        let legacy;
        let id = if let Some((id, _)) = event {
            id
        } else if refs.is_empty() {
            // Older repositories and Git-only copies may have no auxiliary refs.
            legacy = self.git(&[
                "log",
                "--first-parent",
                "-1",
                "--format=%H",
                &format!("--grep=^Observation: {key}$"),
                &git::head(&self.branch)?,
            ])?;
            if legacy.is_empty() {
                return Ok(None);
            }
            legacy.trim_end()
        } else {
            return Ok(None);
        };
        let body = self.description(id)?;
        if !body
            .lines()
            .any(|l| l.strip_prefix("Observation: ") == Some(key))
        {
            return Err(invalid("mismatched observation"));
        }
        Ok(Some((id.to_owned(), body)))
    }

    /// Resolve a recorded Markdown event or a passage without consulting the worktree.
    ///
    /// # Errors
    /// Reject malformed source locations and ranges. Use `read` to verify the bytes.
    pub fn document<'a>(revision: &'a str, event: &'a str) -> io::Result<Option<Source<'a>>> {
        let field = |key: &str| {
            event
                .lines()
                .skip(1)
                .find_map(|line| line.strip_prefix(key))
        };
        if let Some(path) = field("Body: ") {
            return Ok(Some(Source {
                revision,
                path,
                bytes: None,
            }));
        }
        field("Passage: ").map(Self::passage).transpose()
    }

    /// Parse a pinned revision, dated path and optional half-open byte range.
    ///
    /// # Errors
    /// Reject malformed locations. Call `read` before relying on the selection.
    pub fn passage(location: &str) -> io::Result<Source<'_>> {
        let bad = || invalid("invalid passage");
        let (revision, rest) = location.split_once(':').ok_or_else(bad)?;
        let (path, bytes) = if let Some((path, span)) = rest.split_once(':') {
            let (start, end) = span.split_once("..").ok_or_else(bad)?;
            let start = start.parse().map_err(|_| bad())?;
            let end = end.parse().map_err(|_| bad())?;
            (
                path,
                Some((start < end).then_some(start..end).ok_or_else(bad)?),
            )
        } else {
            (rest, None)
        };
        git::revision(revision)?;
        git::path(path)?;
        Ok(Source {
            revision,
            path,
            bytes,
        })
    }

    /// Serialize local writers sharing a checkout, including client selections.
    ///
    /// # Errors
    /// The checkout's publication lock could not be acquired.
    pub fn publication_lock(&self) -> io::Result<fs::File> {
        let writer = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.git_dir.join("ts-publish"))?;
        writer.lock()?;
        Ok(writer)
    }

    /// Keep an ordered selection as an ordinary binding. Give a passage its own
    /// reference so a later Bind cannot silently expand it to the whole message.
    ///
    /// # Errors
    /// Reject invalid selections and report publication failures.
    pub fn keep(&self, sources: &[Source<'_>]) -> io::Result<String> {
        self.keep_selection(sources, None).map(|(id, _)| id)
    }

    /// Bind selected passages followed by an ordinary, separately editable note.
    ///
    /// # Errors
    /// Reject empty notes and invalid selections before publishing any text.
    /// On publication failure an already saved note remains in history.
    pub fn comment(&self, sources: &[Source<'_>], body: &str) -> io::Result<(String, Pin)> {
        if body.trim().is_empty() || body.contains('\0') || body.len() > 1024 * 1024 {
            return Err(invalid("expected a nonblank Markdown comment up to 1 MiB"));
        }
        let (id, note) = self.keep_selection(sources, Some(body))?;
        Ok((id, note.ok_or_else(|| invalid("missing comment"))?))
    }

    fn keep_selection(
        &self,
        sources: &[Source<'_>],
        comment: Option<&str>,
    ) -> io::Result<(String, Option<Pin>)> {
        if sources.is_empty() {
            return Err(invalid("expected at least one source"));
        }
        for src in sources {
            self.read(src)?;
        }
        let _guard = self.publication_lock()?;
        let mut tip = self.tip(self.branch())?;
        let mut members = Vec::new();
        for src in sources {
            if src.bytes.is_none()
                && Self::document(src.revision, &self.description(src.revision)?)?.as_ref()
                    == Some(src)
            {
                members.push(src.revision.to_owned());
            } else {
                let span = src
                    .bytes
                    .as_ref()
                    .map_or_else(String::new, |r| format!(":{}..{}", r.start, r.end));
                let meta = format!("Passage: {}:{}{span}", src.revision, src.path);
                tip = self.event(self.branch(), &tip, &meta)?;
                members.push(tip.clone());
            }
        }
        let note = if let Some(body) = comment {
            let pin = self.observed(self.branch(), &tip, &stamp(0)?, body, "Role: note\n")?;
            tip.clone_from(&pin.revision);
            members.push(tip.clone());
            Some(pin)
        } else {
            None
        };
        let action = if note.is_some() {
            "Comment"
        } else {
            "Keep selection"
        };
        let id = self.event(
            self.branch(),
            &tip,
            &format!(
                "Action: {action}\nTool: bind\nMembers: {}\n",
                members.join(" ")
            ),
        )?;
        Ok((id, note))
    }

    /// Binding labels for client navigation.
    ///
    /// # Errors
    /// Fails on unreadable history.
    pub fn recent_bindings(&self) -> io::Result<String> {
        let entries = self.git(&[
            "log",
            "--first-parent",
            "--grep=^Members: ",
            "--format=%H%x00%s%x00%(trailers:key=Name,valueonly,separator=)",
            &git::head(self.branch())?,
            "--",
        ])?;
        let mut rows = String::new();
        for entry in entries.lines() {
            let (id, rest) = entry
                .split_once('\0')
                .ok_or_else(|| invalid("missing binding ID"))?;
            let (title, name) = rest
                .split_once('\0')
                .ok_or_else(|| invalid("missing binding title"))?;
            if self.matches_field(id, title, "Members: ", &[])? {
                use std::fmt::Write as _;
                let _ = writeln!(rows, "{id} {name} {title}");
            }
        }
        Ok(rows)
    }

    /// Read receipts newest first, including a branch still being written.
    ///
    /// # Errors
    /// Refuses invalid prefixes or unreadable history.
    pub fn recent(&self, prefix: &str) -> io::Result<String> {
        git::prefix(prefix)?;
        self.git(&[
            "for-each-ref",
            "--sort=-refname",
            "--format=%(refname:lstrip=2)%00%(contents:lines=8)%00",
            &format!("refs/heads/{prefix}*"),
        ])
    }

    /// Read the immutable first event for a dated main-line document.
    ///
    /// # Errors
    /// Missing, malformed or ambiguous paths cannot be used for dispatch.
    pub fn original(&self, path: &str) -> io::Result<Pin> {
        git::path(path)?;
        let id = self.object(
            &[
                "log",
                "--first-parent",
                "--diff-filter=A",
                "--format=%H",
                &git::head(&self.branch)?,
                "--",
                path,
            ],
            "",
        )?;
        let commit = self.description(&id)?;
        if commit
            .lines()
            .any(|line| matches!(line, "Status: incomplete" | "Status: clipped"))
        {
            return Err(invalid(
                "incomplete message, inspect the original before dispatch",
            ));
        }
        Ok(Pin {
            revision: id,
            path: path.to_owned(),
        })
    }

    /// Up to 32 events and the first ID of the next page, from a pinned tip.
    /// Optionally require one of the given revisions on the matched line.
    /// Recheck the field on the verified commit before following a link.
    ///
    /// # Errors
    /// Refuses non-literal prefixes, invalid revisions and unavailable history.
    pub fn event_page(&self, tip: &str, prefix: &str, targets: &[&str]) -> io::Result<String> {
        git::revision(tip)?;
        if prefix.is_empty()
            || !prefix
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b" :-_".contains(&b))
        {
            return Err(invalid("expected a literal event prefix"));
        }
        for target in targets {
            git::revision(target)?;
        }
        let pattern = if targets.is_empty() {
            format!("^{prefix}")
        } else {
            format!("^{prefix}.*({})", targets.join("|"))
        };
        // Grep sees Git subjects too. Collect 32 facts and the next cursor,
        // not 33 grep hits. An extra candidate lets us resume at a pinned
        // revision even if an entire batch was only matching subjects.
        let mut cursor = tip.to_owned();
        let mut page = String::new();
        let mut count = 0;
        loop {
            let candidates = self.git(&[
                "log",
                "--first-parent",
                "-34",
                "--format=%H%x00%s",
                "--extended-regexp",
                &format!("--grep={pattern}"),
                &cursor,
                "--",
            ])?;
            let mut entries = candidates.lines();
            for entry in entries.by_ref().take(33) {
                let (id, title) = entry
                    .split_once('\0')
                    .ok_or_else(|| invalid("missing event title"))?;
                if self.matches_field(id, title, prefix, targets)? {
                    page.push_str(id);
                    page.push('\n');
                    count += 1;
                    if count == 33 {
                        return Ok(page);
                    }
                }
            }
            let Some(next) = entries.next() else {
                return Ok(page);
            };
            let (id, _) = next
                .split_once('\0')
                .ok_or_else(|| invalid("missing cursor"))?;
            id.clone_into(&mut cursor);
        }
    }

    // Only ambiguous subjects need an extra object read. Do not discard a
    // genuine match just because the same words also appear in its title.
    fn matches_field(
        &self,
        id: &str,
        title: &str,
        prefix: &str,
        targets: &[&str],
    ) -> io::Result<bool> {
        if !title.starts_with(prefix.trim_end()) {
            return Ok(true);
        }
        Ok(self.description(id)?.lines().skip(1).any(|line| {
            line.strip_prefix(prefix).is_some_and(|value| {
                targets.is_empty() || targets.iter().any(|target| value.contains(target))
            })
        }))
    }

    /// Up to 32 versions of one tracked document plus the next cursor.
    /// Follow only the chosen branch, including its inherited originals.
    ///
    /// # Errors
    /// Refuses malformed paths, revisions and unavailable history.
    pub fn revisions(&self, tip: &str, path: &str) -> io::Result<String> {
        git::revision(tip)?;
        git::path(path)?;
        self.git(&[
            "log",
            "--first-parent",
            "-33",
            "--format=%H",
            tip,
            "--",
            path,
        ])
    }

    /// List a bounded page of original messages, newest first.
    ///
    /// # Errors
    /// Fails on malformed or unreadable history.
    pub fn messages(&self, offset: u32) -> io::Result<String> {
        self.git(&[
            "log",
            "--first-parent",
            "-32",
            &format!("--skip={offset}"),
            // A metadata-only action can have the subject “Event: message”.
            "--all-match",
            "--grep=^Body: ",
            "--grep=^Event: message$",
            "--format=%H:%(trailers:key=Body,valueonly,separator=)  %s",
            &git::head(&self.branch)?,
        ])
    }

    /// Capture complete external saves observed at a conversation boundary.
    /// Never include untracked files or unrelated staged paths.
    ///
    /// # Errors
    /// Capture what can be captured, then report the first document that could not.
    pub fn saves(&self) -> io::Result<()> {
        let changed = self.git(&[
            "diff",
            "--no-ext-diff",
            "--diff-filter=MDT",
            "--name-only",
            "-z",
            &git::head(&self.branch)?,
            "--",
        ])?;
        let paths = changed
            .split_terminator('\0')
            .filter(|p| git::path(p).is_ok());
        // One document that cannot be captured must not hide the saves beside it.
        let mut outcome = Ok(());
        for path in paths {
            let tip = self.tip(&self.branch)?;
            let current = Source {
                revision: &tip,
                path,
                bytes: None,
            };
            if let Err(error) = self.capture(&self.branch, &current)
                && outcome.is_ok()
            {
                outcome = Err(error);
            }
        }
        outcome
    }

    /// Record a submission, independent of later working-copy bytes.
    ///
    /// # Errors
    /// Refuses stale, partial or missing sources and conflicting pending saves.
    pub fn record(&self, branch: &str, current: &Source<'_>, body: &str) -> io::Result<Pin> {
        self.write(branch, current, body, Edit::Revision)
    }

    /// Incorporate only the reviewed body, citing the exact selected source.
    ///
    /// # Errors
    /// Refuses missing evidence, stale receiving tips and conflicting drafts.
    pub fn accept(
        &self,
        branch: &str,
        current: &Source<'_>,
        proposal: &Source<'_>,
        reviewed_body: &str,
    ) -> io::Result<Pin> {
        self.read(proposal)?;
        self.write(branch, current, reviewed_body, Edit::Accept(proposal))
    }

    /// Capture an observed complete editor save on main. Unchanged bytes keep
    /// the supplied pin. The caller decides when a save is complete.
    ///
    /// # Errors
    /// Refuses missing, changing or stale working documents.
    pub fn capture(&self, branch: &str, current: &Source<'_>) -> io::Result<Pin> {
        if branch != self.branch || current.bytes.is_some() {
            return Err(invalid("capture requires a whole tracked document"));
        }
        self.write(branch, current, "", Edit::Capture)
    }
}

#[cfg(test)]
mod interruption;
