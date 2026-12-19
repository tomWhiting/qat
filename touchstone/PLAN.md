# Touchstone · first working loop

**[Assignment briefs](README.md#hand-out-the-work)** · [Specification](SPEC.md) · [Original discussion](guiding-light-context.md)

Start with one question. Can we turn an old Roost reply into an editable
plan, keep working, bring back one finding and still recover exactly what
each participant received?

## Shared example

The integrator owns the shared example, public Rust interfaces and workspace
wiring. Use the [two-worker case](SPEC.md#the-two-worker-case) with local
fixtures. A–F label events in the example, independent of their Git hashes.

- [x] Supply independent [expected files A–F](fixtures/README.md) and a pinned passage in B.
- [x] Define [shared values](lib.rs) for sources, assignments and reports.
- [x] Check byte selections and report identity with `just check-touchstone`.
- [x] Pin B for both workers, change the parent to C, and obtain D
  and E through the real interfaces. Produce F by accepting only the selected
  finding from D. Compare against the fixture.

## Three parallel assignments

Each owner can start against the shared example. The [briefs](README.md#hand-out-the-work)
define ownership and the first handoff. Use this list for progress.

### History and files

- [x] Record messages and observable saves in a private dated checkout.
  Compare the pinned bytes with what was submitted. Exercise simultaneous
  saves, unrelated staged files and an interrupted write.
- [x] Try event commits, branches and worktrees on demand. Compare one
  selected change against the common base. Surface a conflicting edit.
  Check any Grit writes independently with Git.

### Scoped work

- [x] Use a fixture to exercise a short authoring job and a historical
  assignment. Verify the selected turn, input order, return references,
  cancellation and behaviour when history is incomplete.
- [x] Check which existing app-server operations satisfy each case.
  Record a reproducer for any gap before proposing a Codex fork change.
  Keep ordinary Codex available with Touchstone disabled. See the
  [protocol findings](execution/README.md).

### Roost and integration

- [x] Use the fixture to connect selection, Keep as Touchstone, review
  and acceptance through the [existing Roost boundaries](../roost/ARCHITECTURE.md).
  Keep the terminal responsive while the job runs.
- [x] Run A–F through Roost using a disposable conversation repository and
  a local provider fixture. Restart during dispatch and verify that reopening
  history neither repeats work nor substitutes a newer message. See the
  [terminal exercise](../roost/tests/touchstone.py).
- [x] Inspect three requests and an ephemeral control from the built app server with a local
  [Responses endpoint](../roost/tests/touchstone_codex.py).
- [x] Verify automatic recording before selection, including native tool
  events, partial output, a reply beyond the display limit, editor saves
  on macOS, a failed send and reopening with no duplicate files.
- [x] Saturate a bounded queue and verify refusal without losing the first
  accepted item. Separately, kill an isolated host and omit previously
  visible messages from the resume page. Recover published
  messages, report the interruption and never repeat the send.

## Consolidation

- [x] Keep a message, passage or ordered selection without authoring,
  acceptance or inference. Assign from a pin or an unaccepted result.
- [x] Keep the source and its interpretations independent. Accept a
  separate document. Append a one-line finding to an editor revision
  without losing the rest. Verify the Git parent and source citation.
- [x] Persist the chosen instructions and returned provider evidence.
  Reconcile interrupted acceptance without reapplying it. Verify account
  isolation, interruption, concurrent edits and changed configuration.
- [x] Compare [storage operations](history/research/README.md) offline and
  exercise [process exits during publication](history/interruption.rs).
- [x] Review the [stock ephemeral control](execution/README.md#offline-checks)
  and scope the extension to isolated text. Give assignments independent linked
  worktrees. Replace patch commands and copied review hashes with explicit
  destinations and ordinary editor saves.
- [x] Compare [automatic recording on and off](history/research/record.md)
  and open a history with 1,025 branches through the release client.
- [ ] Before wider rollout, check tails under bursty input, peak memory
  including Git children and idle wakeups. Agree on load first.

## Shell access

- [x] Read dated Markdown before selecting a message. Check the prompt on
  disk at provider receipt and the reply before opening history.
- [x] Send while the Git index is locked. Commit the original bytes even
  if an editor changes the prompt before publication.
- [x] Inspect two independent linked worktrees at the selected revision
  while the parent continues. Read the worker's result with ordinary Git.
- [x] Preserve a resumed tool snapshot and the later result. Report an
  unclean shutdown and withhold a prompt if the checkout is replaced.

- [x] Keep a proposal readable across plain Git commits, including a
  commit made during dispatch. Read a Git passage without first keeping it.
- [x] Run a Codex shell command in the assigned checkout using the
  [loopback fixture](../roost/tests/touchstone_codex.py). Verify the
  branch, independent origin, context selection, reply and resumed slot.
- [x] Hold the linked checkout’s own index lock across a follow-up.
  Confirm the prompt appears, the commit follows and the parent can
  open the exact Git reference without changing its branch.

The [earlier recording comparison](history/research/preservation.md)
describes a retired design. Its timings do not measure this implementation.

Coordinate the number of contributors and usage before launching agents.
Use local fixtures first. Agree separately on live inference and load tests.
Each owner runs focused checks. The integrator runs shared checks once.

## Independent tools

- [x] [Exercise the CLI](tools/tests/pipes.rs) against a private checkout.
  Keep an ordered group through an edit. Filter a row, follow it to its
  source and give rewritten output a separate identity.
- [x] Inspect a failed call, explicitly correct it once, and recover a
  background result. Check a local launcher with its project directory
  and independent history checkout. Reject empty Unix pipes and invalid calls.
- [x] Agree on [Shell, Agent, Bind and Follow](SPEC.md#four-tools).
- [x] Give named and unnamed bindings durable references without inference.
  [Verify child-only profiles](tools/tests/profiles.rs) with a local launcher,
  including an edit immediately after dispatch.
- [x] [Follow a collection, one item or several](tools/tests/navigation.rs).
  Check an ordinary message without status. In the release CLI, join three
  parallel Follow receipts with the [shared-link query](SPEC.md#follow-a-reference).
  The shared binding survives. A second binding with a repeated member
  and one missing source stays out.
- [x] Inspect an advertised action without running it. Invoke it once with
  explicit input and reject input applied to multiple references.
- [x] Verify actual overlap, request order at the join, and partial errors
  in [parallel pipelines](tools/tests/pipes.rs).
- [ ] Before using a live launcher, agree on the provider and budget.
  Check that it applies the supplied prompt and respects the tools policy.
