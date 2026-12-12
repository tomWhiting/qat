# Collaboration

Use the same standard for changes to [how we work](../../CONTRIBUTING.md)
as for changes to the reader. State what should improve, what could get
worse and what evidence would change the practice. Keep observations about
the work anonymous. Record the result once, without copying conversations.

## Experiment R36

**Can a contributor reproduce a result and still find a flaw the author
missed?** A worked example may save time while anchoring a reviewer to
the author's assumptions. Test both effects before recommending a format
across projects.

On the next two comparable changes, use one short handoff with the claim,
revision, command and budget. For the other, add the author's smallest
failing input and expected output. Ask a fresh reviewer to reproduce each
result and try to disprove it with a different case. Keep the time budget
equal. Swap the order on the next pair to check for familiarity effects.
Allow direct questions at any point.

| Observe | What to record |
|---|---|
| Reproduction | First independently verified result, active minutes and missing prerequisite, if any |
| Challenge | One distinct failure mode tested, how to reproduce it and whether the claim survived |
| Coordination | Time waiting for a reply separately from active work, any duplicated work and any decision the owner learned too late |

If the example speeds up reproduction but reviewers stop exploring other
failure modes, try revealing it after the reviewer proposes a case. If
coordination costs exceed the saved work, simplify the handoff. Compare
like tasks and retain inconclusive results. Two cases can expose a problem
but cannot establish a general productivity gain.

**Starting observation, 2026-12-13.** The [regex example](../../CONTRIBUTING.md#start-with-a-disagreement)
at `b89b946` returned `0..4` from a clean source copy on macOS arm64 with
rustc 1.100.1. That checks the instructions. The author already knew the
answer. Independent reproduction and the comparison remain open.
