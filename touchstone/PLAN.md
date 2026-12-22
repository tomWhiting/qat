# Longhand · first working loop

**[Assignment briefs](README.md#hand-out-the-work)** · [Specification](SPEC.md) · [Original discussion](guiding-light-context.md)

Start with one question. Can we turn an old Roost reply into an editable
plan, keep working, bring back one finding and still recover exactly what
each participant received?

[Field notes](NOTES.md) record what using it was like on either side.
Keep those observations distinct from the implementation checks below.

## Where things stand

1. **Choose the material.** Bind messages, passages or notes once. The
   same ID works in the CLI, Roost and an assignment. No importance flag.
2. **Hand out work.** Give different tasks the same anchor. Each gets its
   own history branch, not a separate project directory. Later edits do
   not change the selected input. Local scripts are ordinary executables.
3. **Come back.** [List jobs, recover one reply and reuse it](tools/README.md#come-back-to-a-job).
   The [offline trial](tools/tests/swarm.py) checks what a third worker
   actually receives, closes its disposable checkout and reopens the reply
   via the Roost protocol. CLI `answer JOB` and Follow `answer:JOB` return
   the same Markdown ID. No merge or resubmission is needed.
4. **Comment without sending.** [Highlight and comment](../roost/COMMANDS.md#touchstone),
   return through the exact selection with `/comments` or [by remembered
   words](../roost/COMMANDS.md#finding-a-comment), and [edit the note
   inside Roost](../roost/COMMANDS.md#editing-a-comment) or in a file editor.
   The [release check](../roost/tests/touchstone_keep.py) gives the original
   and revised wording to separate offline workers and checks both inputs.
   Still to try: after time away, can a reader find a real comment without
   already knowing its selection or ID?
5. **Write independently.** [Start a note](../roost/COMMANDS.md#writing-a-standalone-note)
   blank or from a selection. A copy isn't a comment or a revision of the
   message. Only explicit save publishes anything. Read the original and
   working versions separately, or compare a draft with its saved baseline.
   A [failed listing](../roost/COMMANDS.md#a-note-saved-but-not-listed)
   can be recovered without writing another note.

[Ready-to-share assignments](HANDOFF.md): return-to-work observation
and lost-acknowledgement evidence.

## Shell-only delegation

The [offline test](tools/tests/longhand.py) exercises CLI text, nested delegation
through Shell and an unrestricted sibling. Two scripted reviewers reopen the
same pinned answer via Follow and via the built-in `shell-only` profile.
The [live pair](history/research/delegation.md) returned identical evidence
under both tool sets. The Shell reviewer used more cumulative input tokens
on this first visit. Keep the defaults. Agree separately before another live
trial. No replacement shell or layered filesystem is a dependency.

The [two-worker trial](tools/tests/swarm.py) exercises one binding as a
shared anchor, a working-file edit between assignments and a shell extension
reading the unchanged members. The [client check](tools/tests/references.rs)
opens a CLI binding in another process after the conversation moves on.
Both use offline launchers. No extensions are installed by default.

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

## Session ownership and inheritance

- [x] [Embed defaults and read settings](tools/tests/profiles.rs). Verify the
  fixed runtime plus optional preferences, profile lookup, overrides,
  malformed files and recovery from a pre-pin root message.
- [x] [Pin one system prompt](history/tests/history.rs) across concurrent
  starts. [Compare the bytes](../roost/tests/touchstone_native.py) at the
  root, on a profiled fork from a binding and after a settings edit and
  restart. Check the child message and the parent's separate history.
- [x] Run Shell from **both** built-in profiles. Preserve a restriction
  explicitly chosen by the caller. Verify the project working directory,
  the linked checkout and the two new Markdown messages on the child.
- [x] Keep new sessions under the [Touchstone home](tools/README.md#home-and-profiles).
  Check project ownership on resume. [Reopen an older project-local
  recording](../roost/tests/touchstone.py) in place.
- [x] [Use Roost as a native client](../roost/tests/touchstone_native.py).
  Launch via the device daemon, delegate a review, check its shell and
  branch, read the reply in a terminal and keep it without duplication.
- [x] Answer the client's reference actions [here](tools/references.rs)
  over the provider protocol. Roost links no Touchstone crate. Its recorder
  for directly driven Codex sessions is gone, with `work`, `agent`, `accept`
  and `decline`. Checked items above citing `roost/tests/touchstone.py`
  or `touchstone_codex.py` describe that removed integration. The first
  file now checks the [refusal](../roost/tests/touchstone.py). See
  [D96](../docs/decisions.md#2026-12-20--d96--roost-asks-the-backend-for-touchstone-actions).
- [x] With nothing selected, [keep only the newest turn's recorded answer](../roost/tests/touchstone_keep.py).
  Refuse after commentary or partial text followed by an error.
  Resume through a fresh host and follow the earlier messages. Round-trip
  a passage through Keep, Follow, Bind and Roost open across a restart.
- [ ] On another [native fixture](../roost/tests/touchstone_native.py) timeout,
  use the recorded stage lengths and inspect the blocked processes before
  cleanup. Two first turns exceeded ten seconds. A later resumed turn had
  an empty `seen` file, a waiting Follow and no new message in the Git log.
  Unchanged retries also passed. Separating custom process startup from the
  prompt writer removes an overlap; it is not proof of the cause. The
  [gated check](tools/tests/publication.py) releases Git after Follow starts.
- [x] [Redeliver a turn](tools/tests/redelivery.rs) without launching work twice.
  Check mismatched input, lost replies and blocked Git publication.
- [x] [Record rejected and uncertain delivery](tools/tests/codex.rs). Reopen
  the failed attempts and exclude them from reconstructed provider input.
- [x] [Launch beside a pre-Touchstone daemon](../roost/tests/touchstone_upgrade.py).
  Check both socket names, reconnect from another invocation, reject a
  different history home and respect device capacity errors.
- [x] [Page through saved versions](tools/tests/navigation.rs) of a message
  across process restarts. A further save between pages leaves the cursor
  and original pin intact.
- [x] On macOS run `just check-responses-touchstone` after changes to the
  [Responses path](tools/tests/responses.rs), [child routes](tools/tests/agent_routes.py)
  or [Roost bridge](../roost/providers/tests/responses.rs). Pipes exercise
  a fixture ChatGPT grant on HTTP and WebSocket, plan model selection
  without environment setup, rejection of missing, expired or wrongly scoped
  grants, Keep after streaming, a changed passage,
  isolated instructions, provider switching and failed delivery. The
  [socket cases](tools/tests/socket.rs) include abandonment and stale frames.
- [ ] Before live use check browser approval, token renewal and both transports
  with an approved budget. Confirm streamed tools and reported usage, idle
  socket expiry and cold resume. The offline peer provides no network evidence.
- [x] [Discover models through Roost](../roost/tests/touchstone_providers.py).
  Exercise unfamiliar model IDs, hidden and disabled entries, duplicate
  aliases and the exact model sent to each provider across a switch.
- [x] [Reopen saved conversations through the terminal](../roost/tests/touchstone_native.py).
  Select a session after shutdown, read its messages before inference
  and continue on the same ID. Check the original bytes after a local edit.
- [x] [Release a worker after a rejected frame](tools/stdio.rs).
  Exercise output larger than the pipe while the host reports a failure.
- [x] [Route native inference](../roost/tests/touchstone_providers.py)
  from Codex to Claude in place after 34 messages exceeding 64 KiB.
  Verify the original message after a
  working-tree edit and the ordered context references in Git. Send again
  after a cold restart and verify the Claude route and resolved model.
- [x] [Delegate from a binding and an empty selection](../roost/tests/touchstone_providers.py).
  Verify on-demand recovery via Follow, including when nothing was supplied.
  Dispatch again without a profile. The new worker receives the selection
  and task without the earlier skill or unrelated ancestry. Each worker's final
  Markdown edits reach its own Git tip and leave the root unchanged.
- [x] [Exercise both installed CLIs](../roost/tests/touchstone_loopback.py)
  against local endpoints. Verify exactly four declarations, the supplied
  prompt, isolation from project instructions and the previous Shell result
  on the second turn. Check Claude with and without bare mode.
- [ ] Claude still supplies an SDK identity line in both modes and environment
  guidance in ordinary mode. Recheck after CLI changes.
- [x] Earlier live smoke test with approval.
  On 2026-12-19 one live GPT-6 Luna and one live Claude Haiku turn each
  produced one Shell receipt and returned the marker through Roost.
- [ ] Before relying on restricted profiles, verify a real provider's
  zero-tool behaviour with an agreed budget. Codex rejects this request.
  Full native replay and model cache hits remain unverified.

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
- [x] [Keep Shell output of any size as files](tools/tests/output.rs).
  Print 1 GiB within one hundredth of it in peak memory. Read any byte
  range by reference and pipe all of it onward exactly, with and without
  the plain copy. See the [measurements](history/research/output.md).
- [x] [Capture before a Bash filter](tools/tests/output.rs). Replay binary
  data, preserve producer failure and distinguish an early close from a
  requested drain. Check short receipts, full pipe input and feedback links.
- [x] Choose stream references instead of previews per Shell call. Check
  [binary and failed results, pipes and cache removal](tools/tests/output.rs),
  [Codex](tools/tests/codex.rs), [Claude MCP](tools/tests/claude_fixture.py)
  and [Responses input sizes and cold reads](history/research/output.md#receipt-size-at-the-provider-boundary).
- [ ] Keep an Agent launcher's reply and a message read off the heap too.
  Run when a reply or a recorded message can exceed a provider's context.
