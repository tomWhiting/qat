# Conversation history

Use a private, local directory reserved for one conversation. Calls block
on Git and filesystem access. Run them away from input and rendering.

```rust
use touchstone::Source;
use touchstone_history::History;

let history = History::create(root)?;
let start = history.tip("main")?;
let sent = history.message("main", &start, "2026/12/19/235956", "First reply\n")?;
history.fork("job-1", &sent.revision)?;
let assigned = history.event("job-1", &sent.revision, "Assignment: 1\nStatus: unknown")?;
let worker = Source { revision: &assigned, ..sent.source() };
let proposal = history.record("job-1", &worker, "Revised reply\n")?;
let view = history.compare(&sent.source(), &proposal.source())?;
// After review, with the same receiving tip:
let revised = history.accept("main", &sent.source(), &proposal.source(), &view.proposal)?;
assert_eq!(history.read(&sent.source())?, "First reply\n");
assert_eq!(history.read(&revised.source())?, "Revised reply\n");
```

Use the current branch tip as the revision of the target document, even
after a metadata event. Keep the original input pins separately. A fork
establishes ancestry. Only the caller can record what was supplied, which
actions ran and which facts remain unknown. For summaries in reverse name order use
`recent("job-")`. It reads branch names and receipt excerpts in one call.
Use `tip` and `description` to verify a chosen event. The `branches` helper lists all matching names.
Each status event should
contain the complete receipt needed at that point. A tip without a receipt
requires inspection. Reading never dispatches work.

The caller chooses the edits after inspecting the common base and both
documents. Acceptance stores the supplied body with a single receiving
parent, a `Source` trailer and optional half-open `Bytes` range. Preserve
worker refs even after closing a worktree. A citation alone cannot retain
an object. Keep the complete repository including the path reservations
under `refs/touchstone/messages/`. New checkouts also publish observation
refs under `refs/touchstone/seen/` with the branch advance. Repeated
lookups verify the pointed commit and key. Repositories without the
index marker use the original event search for missing entries.
A newly forked session reconstructs dated path reservations from verified
message creations in the inherited prefix. It doesn't import later turns or
worker reservations. It may inherit gaps in same-second suffixes. This is
not a migration for old forks missing reservations. See [fork cases](tests/fork_paths.rs).

Preserve the whole private repository when backing up. Copying selected
refs can lose the index or its completeness marker. Inspect with ordinary Git.

```sh
git log --branches --graph --format='%h %s'
git show -s --format='%P%n%B' main
git show '<full-commit>:2026/12/19/235956.md'
git cat-file commit refs/heads/job-1
```

## Output files

A command's streams are written to files as they arrive. The caller
writes `stdout` and `stderr` into `spool(action)`. Short text that the
caller records with its event needs only `keep_copy`, which keeps the spool
as a read-only plain copy named by the action. `keep_output` has Git hash
them from disk into a parentless output commit and keeps the spool as a
read-only plain copy under `touchstone/outputs/<commit>/` in the shared Git
directory. `output_event` records the result with that commit as its second
parent, so it stays reachable from the branch while every `--first-parent`
reader passes it by. The conversation tree and the checkouts never contain it.

```rust
let spool = history.spool(&action)?;
// write spool/stdout and spool/stderr as the bytes arrive
let output = history.keep_output(&spool, &action)?;
let result = history.output_event("main", &tip, "Observation: tool-1\n", &output)?;
let len = history.output_len(&output, "stdout")?;
history.copy_output(&output, "stdout", len - 100..len, &mut std::io::stdout())?;
```

`copy_output` moves a half-open byte range through one 64 KiB buffer.
With the plain copy it seeks. Without it, Git streams the object and the
bytes before the range are discarded as they pass, so the time grows with
the offset while memory stays fixed. A committed output never changes, so
the copy needs no change detection and is not rehashed on read. A link,
a directory or a linked directory in its place is refused without being
followed, and the read falls back to Git. Git writes
any blob above 1 MiB straight into a pack. See the [measurements](research/output.md).

```sh
git show -s --format=%P <result-commit>      # second parent is the output
git cat-file -s '<output-commit>:stdout'
git cat-file blob '<output-commit>:stdout' | tail -c 100
```

## Observations

A conversation lives in the private checkout. Use ordinary shell commands
even while Roost is stopped. Read the dated Markdown, use `git log --branches`
for events and `git worktree list` for independent assignments. Each job
starts at a pinned revision and has its own sibling directory. Keep the
branch after closing a worktree. Reading across branches requires no merge.

A normal commit can follow the assignment receipt. Touchstone reads the latest
matching receipt along the branch's first-parent history and retains the
original proposal revision. `git log --branches --oneline` shows short
message excerpts and available action descriptions. Treat commit subjects
as private conversation data too.

### Capture limits

These limits describe the library calls. The client-side recorder that
drove them for directly connected Codex sessions has been removed. See
[D96](../../docs/decisions.md#2026-12-20--d96--roost-asks-the-backend-for-touchstone-actions).
The native runtime writes each prompt before delivery and the reply when
the turn ends.

- For a local Codex submission, `post` syncs a new file and links it into
  the checkout before delivery. The Git writer calls `commit_post` with
  the original bytes and request parameters. It preserves an editor's
  newer copy. Delivery is a separate event. A file alone cannot prove
  whether the provider acted.
- Record text observed live or on a resume page, native item starts,
  snapshots and results. Interrupted streams can supply only the display
  fragments available at observed turn end or shutdown. Older unseen pages,
  hidden context and output discarded upstream remain outside capture.
- Native items are recorded before display formatting. Queue refusal
  and storage failures are reported.
  Protect the plaintext files and Git metadata, including tool output.

### Interrupted delivery

The removed client recorder locked a marker in `.git/touchstone-recording`
and cleared it on a clean drain. No current writer creates one. A history
it left behind can still hold an uncleared marker. Treat that as a
possible gap. An abrupt exit can leave a prompt untracked and lose queued
observations, the original of a subsequently edited file or a delivery
acknowledgement. Check `git status --short` before reconciling. A resume
page can supply missing observations. Never resend to rebuild history.
There is no guarantee against power loss.

## Saves and recovery

Call `capture` after observing a complete save,
including file replacement. It samples one file, leaves the editor's file
in place and returns the same pin if unchanged. It cannot observe every
intermediate write. Use `record` for exact submission bytes. An unexpected
draft or staged change on the target blocks replacement. Unrelated staging
stays separate from the tree built for publication.

Before Git advances a branch, the recorder resolves the proposed commit
and compares both the blob ID and the body with the submitted bytes. Git
can reuse a damaged loose object. Reads recompute the blob ID and ignore
replacement refs. Metadata commits are checked against their object ID.
Keep independent backups of the entire private repository and working
files. These checks cannot reconstruct a missing object, verify the entire
ancestry or protect against loss of the device.

### If recording stops

1. Reopen with `History::open`. Check the branch tip and any assignment
   receipt before retrying. A stale tip requires renewed comparison.
   Reopening never executes a job or advances a ref.
2. For an interrupted main write, the prepared index and replacement live
   under `.git/touchstone-*/`. The recorder links its installation details
   to `.git/index.lock`. The publishing Git child shares the locked file.
   An active writer or ordinary Git lock is left alone.
3. If the tip is still the old revision, reopening releases the abandoned
   installation and leaves the draft available for capture. If the new
   revision was published, reopening finishes its index and file installation.
   A different editor save stays visible as an uncommitted change.
4. If the tip matches neither revision, or two drafts compete for the same
   name, stop and inspect `git status`, `git show main:<path>`, the index
   (`git show :<path>`), the working file and any displaced `previous` file.
   Preserve both drafts before reconciling. Never discard a lock just because
   a client disconnected. A failed write can already have a published revision.

[Seven child-process cases](interruption.rs) leave without running destructors
before or after publication, during file replacement and after installation.
They check the main tip, original pin, index, draft and unrelated staging,
then open again and continue. Git is asked to sync all supported components.
Power failure, a crash inside Git's own ref transaction and arbitrary writes
through an already displaced file descriptor remain outside this proof.

## Bounds and checks

- Use a private local checkout with hard links and file locking. Tests use
  Git 2.50.1. The reader needs Git's `cat-file --batch-command`.
- Fresh SHA-1 repositories, full lowercase IDs, dated Markdown paths and
  ASCII branch names. Repeated timestamps use distinct filenames.
- Bodies and metadata use UTF-8. Metadata excludes NUL and retains
  whitespace. Reads allocate for the returned text. Git's own memory
  and the index grow with tracked files.
- Trust the private repository, its configuration and directory structure.
  Static symlink paths are rejected. Hostile directory swaps and arbitrary
  in-place writers are outside this editor-save experiment.
- Grit 0.6.0 advertises staging every change by default. The recorder uses
  Git plumbing and an isolated index. Run
  `cargo test --offline --locked -p touchstone-history` from Touchstone for
  [checkout and evidence cases](tests/history.rs) and Git command budgets.
  See [storage costs](research/README.md) and the [Roost comparison](research/record.md).
