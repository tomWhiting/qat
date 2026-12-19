# Assignment 1 · History and files

Work in `/Users/deanwhiting/Developer/seats/astra/qat/touchstone/history/`.
Read [conventions](../AGENTS.md), [the storage experiment](../SPEC.md#the-storage-experiment),
[shared values](../lib.rs) and [A–F](../fixtures/README.md). Other contributors
own execution and Roost. This assignment owns the history library, its
fixtures, focused tests and local documentation.

## Outcome

Someone edits yesterday's reply in an ordinary editor. The plan changes.
We can still read the exact passage given to each worker, compare their
changes and take one finding back without overwriting the parent's work.
With Roost stopped, read ordinary Markdown and inspect earlier
[observations](README.md#observations) through Git.

## Work

- Start with the smallest public operation that can write a message and
  recover its pinned bytes. Give the integrator a callable example early.
  The existing `Snapshot::select` checks a supplied body. Your reader
  establishes where that body came from.
- Try a private conversation repository with dated Markdown, event commits
  and branches from exact revisions. Keep code checkout state separate.
  Use Grit or Git through the shell as appropriate. Grit 0.6.0 may stage
  unrelated work by default. Verify the resulting tree with ordinary Git.
- Capture completed saves and pin submissions against racing edits. Make
  save, share and incorporation distinguishable. Support comparison and a
  selected change from a worker. Keep shared history recoverable when a
  worktree goes away. Decide how little needs to be materialised.
- Give callers clear failures for missing evidence, unsafe paths, stale
  tips and interrupted writes. Document what can be recovered after restart.
  Record only what was actually observed.

## Acceptance

The [caller cases](tests/history.rs) exercise the following outcomes.
[Process exits](interruption.rs) cover interrupted installation and
[measurements](research/README.md) record the cost and the next checks.

- [x] Create A and B through the public interface. Read B's specified range
  after C and after reopening the repository. Compare exact bytes with Git.
- [x] Read D and E across branches without switching checkouts or merging.
  Accept the selected finding on C and compare the bytes with F. Keep D's
  private note out. A conflicting E stays available without overwriting F.
- [x] Inspect F's commit with Git. Its only parent is the receiving tip
  immediately before acceptance. Follow its pinned reference to D after
  the worker branch advances, with no worker checkout open.
- [x] Replace a file as an editor would during submission. The submission
  and pinned revision agree or the caller receives a recoverable failure.
  Exercise a repeated timestamp, midnight rollover and unrelated staged work.
- [x] A missing object, invalid range or path escaping the repository
  cannot return a substitute. Close the worker checkout and recover its
  source by revision. Demonstrate recovery after an interrupted capture.

Run `cargo test --offline --locked -p touchstone-history` from Touchstone
with your focused cases. Hand back a short usage example, what you verified
with Git and which costs still require measurement. Leave the choice of
a second event store open until there is a counterexample.
