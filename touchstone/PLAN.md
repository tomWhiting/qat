# Touchstone · first working loop

**[Assignment briefs](README.md#hand-out-the-work)** · [Specification](SPEC.md) · [Original discussion](guiding-light-context.md)

Start with one question. Can we turn an old Roost reply into an editable
plan, keep working, bring back one finding and still recover exactly what
each participant received?

## Agree on one example first

The integrator owns the shared example, public Rust interfaces and workspace
wiring. Use the [two-worker case](SPEC.md#the-two-worker-case) with local
fixtures. A–F label events in the example, independent of their Git hashes.

- [x] Supply independent [expected files A–F](fixtures/README.md) and a pinned passage in B.
- [x] Define [shared values](lib.rs) for sources, assignments and reports.
- [x] Check byte selections and report identity with `just check-touchstone`.
- [ ] Dispatch both workers from B, change the parent to C, and obtain D
  and E through the real interfaces. Produce F by accepting only the selected
  finding from D. Compare against the fixture.

## Three parallel assignments

| Owner | Owns | First handoff |
| --- | --- | --- |
| History and files | Touchstone storage, Git/Grit integration and storage tests | Resolve B after edits, branch closure and restart using Git alone. |
| Scoped work | Context assembly, skill execution, Codex adapter and provider fixtures | Show the child request and the parent's next request side by side. Only the child receives authoring instructions. |
| Roost and integration | Shared example, daemon, client, terminal and end-to-end checks | Select a passage, compare revisions, accept a change and return to the same conversation and draft. |

### History and files

- [ ] Record messages and observable saves in a private dated checkout.
  Compare the pinned bytes with what was submitted. Exercise simultaneous
  saves, unrelated staged files and an interrupted write.
- [ ] Try event commits, branches and worktrees on demand. Compare one
  selected change against the common base. Surface a conflicting edit.
  Check Grit's writes independently with Git.

### Scoped work

- [ ] Use a fixture to exercise a short authoring job and a historical
  assignment. Verify the selected turn, input order, return references,
  cancellation and behaviour when history is incomplete.
- [ ] Check which existing app-server operations satisfy each case.
  Record a reproducer for any gap before proposing a Codex fork change.
  Keep ordinary Codex available with Touchstone disabled.

### Roost and integration

- [ ] Use the fixture to connect selection, Create Touchstone, comparison
  and acceptance through the [existing Roost boundaries](../roost/ARCHITECTURE.md).
  Keep the terminal responsive while the job runs.
- [ ] Replace fixture storage with the real checkout. Run A–F through
  Roost. Restart during dispatch and verify that reopening history neither
  repeats work nor substitutes a newer message.

## Review together

- [ ] Open F in an ordinary editor. Recover B from Git. Trace the accepted
  finding to D. Check that C's requirement survived and E remains available.
  Repeat with overlapping edits and verify that neither side is overwritten.
- [ ] Compare capture on and off for the same local input. Record write
  latency, lookup time, branch startup, disk use, peak memory and idle work.
  Decide whether Git alone is enough and when to materialise a worktree.
- [ ] Review the first loop before expanding into searchable action history,
  Revisit, richer references, GUI parity and additional providers.

Coordinate the number of contributors and usage before launching agents.
Use local fixtures first. Agree separately on live inference and load tests.
Each owner runs focused checks. The integrator runs shared checks once.
