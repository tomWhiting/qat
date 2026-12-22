# Longhand

**Design and current scope** · [Guiding discussion](guiding-light-context.md)

Open an old reply in a text editor, turn it into a plan, and give two people
or agents different parts of it. Keep talking. Bring back one finding. Later,
open the plan as it was sent, as either agent received it, or as it stands now.
Follow the finding back to the work behind it.

The first message needs no title, project classification, template or plan.
A **Touchstone** is a reference, not a rating. A plan, one task in it and
an ordered group of both can each be passed around by ID. Binding creates
one reference. There is no second step to promote it.

## The first useful loop

A client can also branch from a single kept message or passage. The new
session owns a copy of the Git ancestry through that message, retains the
selection and records its parent. Branching sends no prompt. Subsequent
feedback belongs to the session where the reader chooses to send it.

1. Choose **Keep as Touchstone** on one or more messages or a passage.
   Keep an exact reference. This alone is a complete operation.
2. Optionally assign work from a reference or a result, including a
   proposal awaiting review. Specify the task at that point. Keep the
   instructions and their revision on the worker branch.
3. Review the result independently. Leave it there or accept a separate
   document alongside the originals. Multiple interpretations can coexist.
4. Choose a destination explicitly to append a finding. Preserve the
   recipient's current bytes and record the exact source. Use an ordinary
   editor for arbitrary changes. A handwritten revision has no inferred
   attribution to another author.
5. Restart and open the original passage, the assigned version or the
   current file. Access to these choices requires no inference capability.

These are independent choices. The [Roost commands](../roost/COMMANDS.md#touchstone)
describe what works today. The [plan](PLAN.md) tracks verification.
Mentions and richer action queries remain design possibilities.

## A file can change. A past observation cannot.

A text message has a stable identity and an ordinary Markdown body. The
recorder writes dated files automatically. Anyone with shell access can
read them without opening Roost. A later edit keeps that identity. A new
interpretation can have its own identity and cite one or more original passages.

```text
prime/
└── 2026/
    └── 12/
        ├── 19/
        │   ├── 235956.md
        │   └── 235956-2.md
        └── 20/
            └── 000012.md
```

The clock organises files. It cannot establish identity, causality or
ownership. Allocate collision-safe names across branches, including when
clocks repeat. A conversation can cross midnight without moving older files.

Use Markdown directly. Headings, paragraphs, links, lists, checkboxes,
tables and fences already give the reader structure. Preserve unfamiliar
syntax and the author's formatting. No front matter, generated IDs in the
prose, compulsory sections or second editable JSON document are required.
A skill can require a particular outline or a structured return value for
one assignment.

### What a reference means

| Question | Read from |
| --- | --- |
| What was sent? | The body at the original message event. |
| What did the worker receive? | The ordered inputs pinned when its assignment was dispatched. |
| What did it read later? | The recorded result of that read, to the extent captured. |
| What is current? | The selected branch's working copy, with pending edits visible. |
| What did we agree to? | The specific revision explicitly accepted for that purpose. |

A bare reference may follow the working copy. Resolve it once at use and
retain the exact revision. A pinned reference always opens the same bytes.
For a passage, retain the source revision and exact range. A heading is a
convenient way to find it. If a later edit makes the passage ambiguous,
show the original and let the reader choose. Never silently retarget it.

Use Markdown links and offer `@` completion for messages, actions, agents,
paths and URLs. A mention alone neither sends a message nor fetches content.
Opening, including, asking a question and dispatching are distinct choices.
Search and backlinks are derived views and can be rebuilt.

## The conversation checkout

**Longhand owns sessions. Roost is a client.** Launch in the project.
Longhand chooses the history checkout and passes its absolute path to
the launcher as `$TOUCHSTONE_HISTORY`. Its [home](tools/README.md#home-and-profiles)
defaults to `~/.touchstone/`. An absolute `TOUCHSTONE_HOME` selects another
home. Clients use the initiating user's configuration, even under a
shared daemon. New histories use this layout.

```text
~/.touchstone/
  settings.json                 optional system_prompt preferences
  profiles/<name>.md            personal additions and overrides
  sessions/<id>/
    prime/                      root conversation Git checkout
    job-<id>/                   linked assignment checkout
```

Each checkout has the same dated Markdown layout. An existing project-local
history can reopen in place. A change in client, profile or system prompt
must never rewrite the historical instructions or create a second copy
of a recorded message. Confirm ownership before attaching a session.

Keep one private Git repository for the conversation tree, separate from
the source repository. Give each assignment a branch at its originating
commit and a linked worktree. Read across branches with ordinary Git.
A branch is a perspective, never a security boundary.

Write the prompt as Markdown before delivery. Let Git commit the frozen
bytes in the background, even if an editor has already changed the file.
Finish custom launcher setup before starting this prompt's Git writer.
Wait for neither the launcher's output nor a tool it calls before starting
the writer: its first Follow may need the prompt being published.
Record delivery separately. A missing acknowledgement leaves an unknown
outcome. Never retry by reading.

Record observed replies automatically. Show the answer from its dated file
before waiting for either commit. Confirm completion only after publication.
An ordinary continued turn can reach the provider while Git is blocked.
On restart, verify the original messages in batches independent of turn count.
A request for a precise revision can wait for earlier commits. Keeping a
passage pins the original and the range. See the [capture boundary](history/README.md#observations)
for coverage, interruptions and recovery.

Use a short description as the commit subject. Keep the facts needed to
interpret the event in the commit or in immutable records it identifies.
For example, the commit that first records a plan might contain

```text
Draft the restoration plan

Event: message
Message: M4
Role: assistant
Body: 2026/12/19/235956.md
```

The containing commit identifies that snapshot. It never needs to contain
its own hash. Subsequent references resolve to the full object ID and path.
Keep earlier revisions reachable even after a worktree closes. A hash in
prose alone does not keep a Git object alive. Preserve referenced external
payloads with the history. Use Git notes for later annotations that can
change independently. Losing a note must never change replay.

**Git records ancestry. References connect independent work.** Longhand
never merges conversation branches. This rule concerns conversation
history only. The project being worked on keeps its own Git workflow.

Back up the whole private checkout including Git metadata, untracked
files and any linked worktrees with uncommitted edits.

### Read across branches

Read another branch's committed file directly by revision and path, even
after its worktree closes. The read requires no checkout switch or write
to either document. A later save leaves an earlier pinned reference intact.

Sharing a finding can end with a reference. If the recipient chooses to
adopt text, record the selected edit in a new commit on the receiving
branch with its previous tip as the sole parent. Cite the source revision,
path and optional passage in the event. Leave the source branch untouched.
Receiving a result never imports the worker's transcript or instructions.

A comment requires an explicit selection. Check every member before writing
anything. Bind the passages in order followed by a new ordinary Markdown
note. No fallback to a nearby turn, no inferred instruction, no change to
the selected messages and no inference call. A later save of the note is a
separate revision, not a change to the binding. As with any multi-commit
operation, a storage failure after publishing a note may leave it unbound.

A request for `comments` rechecks the selected messages and compares the
ordered (revision, path, byte range) sources of comments on this branch.
Independent passage IDs for identical sources match. Missing selections,
invalid ranges and stale displays are not whole-history queries. Neither
lookup nor `open` modifies the selection or the note.

`find-comments TEXT` is a separate opt-in read. Match one literal,
case-sensitive line (1–1,024 UTF-8 bytes, nonblank, no controls). Check up
to 32 comment events on the selected branch, newest first, with a full ID
for `older-comments ID TEXT` if there is more. Reject a foreign cursor.
Show one occurrence per binding: original note, otherwise current file,
otherwise the first matching pinned member in selection order. Never search
unselected bytes. Use the binding ID, not an inferred revision ID. A current
file is a stable local UTF-8 file up to 1 MiB; report unavailable files.
`read-note ID` reads the working file at request time. Require a comment
with at least one source or a one-member binding of a whole original
local note. Reject a bare revision, an unrelated group or a passage.
Neither operation records an external save. An explicit `open ID@current`
or `append` captures only the named current documents, never adjacent drafts.

`new-note TEXT` validates the same Markdown as `revise` and rejects a
selection. The client can seed its local buffer with copied text; this
request creates an independent document, not a passage link. On success
return `Saved REVISION` after publishing both a note and a one-member
binding. Report the revision if binding publication fails after recording
the note. The reported revision is for inspection, not a confirmed base
for writing. An explicit `longhand bind REVISION` can list the original
without creating another document or capturing changes. Never issue a new
save just because a reply was lost.

`edit ID` resolves a whole local note, a single-note binding or the note
of a comment. Capture saved changes to that file alone and return its last
revision and exact text. `revise BASE TEXT` accepts nonblank Markdown up to
128 KiB (tab, CR and LF are the only allowed controls). Require both the
latest revision of that path and unchanged working bytes. A new turn is
not a change to that path. Saving identical bytes returns the same ID.
`note-copy BASE TEXT` explicitly creates a separate note citing the base
and pins it in a new one-member binding. A copy is not an update to the
comment. None of these requests sends a turn or assigns work.

### Save and accept edits

Automatically capture observed complete saves, including editor file
replacement. File notifications alone cannot guarantee every intermediate
version. Freeze the submitted bytes before delivery. Pin assignment inputs
before dispatch and returned work before review. An edit racing a send must never make the recorded body differ
from the submitted body. If capture fails, preserve the draft and report
the failure. Do not claim a recorded send.

Commit only the intended paths. Preserve unrelated edits and staging. Check
the expected branch tip before advancing it. If it moved, compare against
the common base and surface overlapping changes. Saving a revision leaves
other branches alone.

### The two-worker case

```text
A   original discussion
└─ B   accepted plan
   ├─ C   parent adds a requirement
   │  └─ F   parent accepts one finding from D
   ├─ D   first worker revises the plan
   └─ E   second worker proposes a different revision
```

The diagram shows document revisions. Both assignments pin B. F retains
C's requirement and cites D. In this example C is F's only Git parent.
If the conversation continues before acceptance, F follows the receiving
branch's latest commit. Neither D nor E becomes an ancestor of F.

The [worked example](fixtures/README.md) also tests a conflict. E revises
the line already changed in F. Show both versions before applying any edit.
A reviewer can start from B and examine F without inheriting either
worker's deliberations. Opening B must still show B.

## Context and scoped work

`longhand text -` saves a Markdown note without sending it. Its revision is
an ordinary immutable reference. Reading that text does not evaluate any
part of it. Only an explicit assignment such as `longhand agent --from REF`
uses the text as a prompt. `--anchor` independently chooses source material.
`passage REF START..END` pins a nonempty half-open UTF-8 byte range within
that text. Cutting a passage again counts from its own beginning. Neither
operation consults a newer working file or widens the original selection.

`--instructions REF` or Agent `instructions` explicitly chooses one pinned
Markdown revision or passage. Deliver profile body, directions and task in
that order, separated by the usual Markdown divider. Absent layers add no
divider. A direction is literal prose, never profile metadata. Keep its ID
on the assignment and on explicit retries. Reconstructed context uses the
task without the directions. Explicit reads of history remain possible.

The CLI and native Agent tool use the same assignment and completion path.
`tools: [shell]` offers only Shell to that worker and its descendants unless
narrowed further. It limits native tool presentation, not OS permissions:
Bash can run the CLI. A profile's prose belongs only to its own assignment.

The plain CLI `bind` returns the same binding ID the client can open and an
agent can use as its anchor. Explicit references keep their order and any
repetitions. `--last N` selects N original user/assistant messages on the
current branch, oldest first, or fails without binding. `members` returns
direct IDs without expanding nested groups. Names are optional labels.

On the submitting branch, `ps --brief` reads the latest page of assignment
statuses and descriptions without publishing another event. A missing
completion is unknown. `answer JOB` returns the original assistant Markdown
revision of a successfully completed assignment, not a copy or the current
contents of a working file. Failed, incomplete or missing answers cannot
silently become input to another assignment. The immutable revision can be
read across branches. Reading either view dispatches nothing.

Follow `answer:JOB` on the submitting branch for the same checked Markdown
as a message item. The call retains the selector. The receipt targets the
resolved revision, including when mixed with other references or repeated.
An invalid or ambiguous lookup fails before publishing any partial result.
A bare job ID still returns the job. No action input is accepted for this read.

On Unix, `ext` lists executables in the user's Longhand extensions directory
without running them. `ext NAME` explicitly runs one with the caller's
permissions. No manifest, project search, new provider tool or new shell
is required. See [usage and limits](tools/README.md#groups-and-scripts).

Choose separately where work branches and what the worker receives. The
Git branch records where the work started. The provider request records
what went into context. A worktree is just a place to edit files.

The Longhand Agent tool always starts background work **in the project**.
It inherits the root tool access. Its history worktree follows the anchor.
A profile changes the instructions for that assignment only. The compiled
author and reviewer profiles inherit all available tools. A user can
explicitly narrow a custom profile. A descendant cannot restore access
with a different profile. A launcher must honour these restrictions.

A client has no `work` or `agent` operation of its own. An earlier Roost
integration sent an isolated text request or opened a fresh Codex thread
in a linked checkout. Roost no longer contains it. Longhand refuses
both by name. Start work from a kept reference through the Agent tool.
Selecting a passage controls what is sent initially. It cannot restrict
what an agent can discover through its tools.

For future context choices, offer original history, a summary, a Touchstone or selected references.
Allow the original plan and today's implementation to be used together.
Record that choice. A later summary cannot replace the historical input.

```text
parent at B ────── continues working ─────────── receives result and references
       └─ fork → load skill → resolve sources → write and pin result ─┘
```

Record which skill revision the child used. Keep its temporary instructions,
attempts and working material on its branch. Return only the requested
result and references. A reference is enough to locate a document. Include
its contents in the parent's next request only when asked.
A failed or cancelled child leaves the parent's accepted document untouched.
The child can be revisited. The parent's ongoing permissions and project
constraints still apply.

At the provider boundary, resolve each text body from its pinned revision.
Reuse native event shapes and identities where possible. Retain the order
and content of available roles, instructions, tool declarations, calls,
results and non-text items needed for reconstruction. Record what was
actually supplied separately from what was merely accessible. Distinguish
an exact recorded request from a reconstruction when a provider hides or
compacts context. Missing, clipped or restricted data stays visibly missing.

To tell a running agent about a change, append the revision, its difference
or a reference as new input. Reconstructing a past request never executes
its actions. Keeping the earlier request prefix identical preserves the
opportunity for cache reuse. Report actual cached input when available.
A branch, revision or matching cache key cannot promise a hit.

## Actions and tools

The shell remains the primary way to read, search and edit. Use the same
files from a terminal, an editor or Roost. Keep the model-facing choices small.

### Four tools

The [Longhand executable](tools/README.md) implements these calls for
shell use and serves client turns over standard I/O. The [plan](PLAN.md#independent-tools) tracks verification.
The [default prompt](tools/system.md) and [built-in profiles](tools/profiles)
are compiled into the executable. Keep the runtime explanation fixed. Append
optional preferences after a divider and pin the result at first launch.
Every fork and resumed turn uses the same system bytes, even at a binding
that predates the launch. Pass the checkout path in the process environment
so it can vary without changing the prompt. Settings changes affect new
conversations. Reject invalid preferences when first resolving them.

Put the selected skill body once in the child's first user message alongside
its task. Keep front matter out of the message. Preserve the exact assignment
and profile on that child branch. Reject invalid profiles before dispatch.
When assembling recent context, carry forward the task without its skill.
An explicit selection replaces recent context even when empty. An unanchored
descendant inherits that selection and the tasks since it. Either way,
the worker can still follow references into the history it can access.

Call descriptions are free text, not event fields. A Git subject that looks
like `Members:`, `Agent:` or `Event: message` cannot add a collection row,
displace a real cursor, or change the messages used on resume.

Every call carries a short `description` of intent. Each tool accepts piped
input and can send its output onward through an optional `pipe`. A trailing
question mark denotes an optional argument.

| Tool | Arguments | What it does |
| --- | --- | --- |
| Shell | `command`, `background?`, `brief?`, `refs_only?` | Run a command in the project. |
| Agent | `prompt`, `anchor?`, `instructions?`, `profile?` | Start background work. The anchor supplies context. Only the child loads the selected profile and its instructions. |
| Bind | `refs`, `name?`, `brief?` | Associate an ordered array of references. Return a durable reference even when unnamed. |
| Follow | `ref`, `input?` | Read one reference or an array of references. Supply input to one advertised action to perform it. |

Binding alone is useful. It requires no inference, document creation or
acceptance. Pipe a binding to Agent to commission an interpretation, or
to Shell to work with its contents. The originals keep their identities.

`brief: true` requests a compact acknowledgement for Bind or an ordinary
inline Shell success. Preserve references, both Shell streams and exit status,
and ordered Bind member links. Only the immediate receipt changes. Pipes
still use all recorded rows. Do not shorten failures or clipped results.

With `refs_only: true`, Shell returns no stream bodies, previews or local
paths. Keep status, exit, action and result identities and both stream sizes
and references, including on command failure. Preserve the original bytes
for exact reads and selected ranges even after removal of plain copies.
Keep pending and incomplete diagnostics. Reject conflicting true flags
before starting the command. No option is inherited by another call.

### Follow a reference

Collections have references too. Follow `"actions"`, `"agents"`, `"messages"`,
`"bindings"`, `"taps"` or `"feedback"` to discover their members. Follow a member to see what
it connects to. Neither operation needs a mode or a list argument. Feedback
consists of session bindings named `feedback: NOTE`, not an external report.

Each returned item has a `ref`, a `links` array and an `actions` array.
Either array can be empty. Links say what can be followed and why.
Actions say what can be done and describe the input each accepts.
Other fields belong to the item. Include `status` when something has a
meaningful state, such as a running assignment. An ordinary message
needs no status.

```json
{
  "ref": "msg_41",
  "links": [
    { "ref": "bind_17", "relation": "member_of" }
  ],
  "actions": []
}
```

Following several references keeps each item's links and actions with
its own reference. For example, follow `["msg_41", "msg_46", "msg_52"]`
and pipe the items as JSON Lines to Shell. This finds the destinations
all three messages share, counting each destination once per message.

```sh
jq -sc 'length as $n | [.[] | [.links[].ref] | unique[]]
  | group_by(.) | map(select(length == $n) | first)'
```

The resulting array can feed another Follow. A caller can instead keep
only a particular relation, branch out or stop. The caller chooses the
route and how far to travel.

Reading never dispatches work. For example, a receipt might advertise
an action with `ref` equal to `"fu_32"` and an input schema requiring a
`prompt` string. Following `"fu_32"` alone inspects it. Supplying
`input: {"prompt":"Review the revised plan"}` invokes it. Even an action
with no arguments requires explicit `{}`. Never broadcast input across
an array of references.

### Parallel calls

An array of references asks one question about several items. An array of
calls runs independent pipelines. The CLI wrapper `ts run` keeps their
receipts in request order. Feed those receipts to the next tool to join
the results. Each stage has its own identity. An error in one pipeline
leaves other receipts accessible. A background receipt identifies the
request. Follow it later to obtain the outcome.

### Evidence

Preserve identity through a filter. If the words change, keep the result
as a separate observation with a route to its source. Provider registration
remains separate.

The recorder adds available facts automatically, including time, caller, assignment,
provider, working directory, code branch and revision, dirty state, inputs,
outcome and links to evidence. Preserve provider call IDs. Pair parallel
results by identity even when they finish out of order. Imported records
without a description remain usable.

Search the action log and open retained output by range. A correction can
change just one argument, prompt fragment or model. Show the change before
execution. A new attempt gets its own identity, points to its predecessor
and uses current permissions. Viewing a record or retrying delivery of a
record must never repeat an action. Report uncertain execution after a
disconnect rather than automatically rerunning it.

Capture only output available at the observation point. If a pipeline has
already discarded lines, the record cannot supply them. An explicit
[`ts tap`](tools/README.md#keep-an-intermediate-stream) before a filter adds
an observation point. Distinguish EOF from an incomplete prefix and from the
producer's own exit status. Never tap pipelines implicitly. Keep large payloads
out of the ordinary Markdown checkout. Preserve retrievable data within the
configured limits and expose omissions. Shell output of any size is kept as
[files in an output commit](tools/README.md#output-of-any-size) and read by
commit, path and byte range. By default a receipt shows a bounded part and states the size. Keep history private by default.
Sharing a result must not publish the repository or unrelated credentials.

## Roost and Codex

Follow [Roost's ownership boundaries](../roost/ARCHITECTURE.md). Keep the
history usable without a renderer. Roost is the client. Longhand is the
harness. It owns the conversation, prompt, tools and dispatch. Codex app
server, Claude Code and [Responses](tools/README.md#direct-responses-on-macos)
belong behind Longhand. The adapters use dynamic functions, local stdio
MCP and Responses function calls respectively. Agent may choose a different
provider and model for a child. Inherit tool restrictions and preserve
the exact selection and its order across the switch. Follow a message’s
`revisions` to find observed saves without moving the original reference.

On macOS, sign in with ChatGPT for direct Responses and choose a model
from the plan without environment setup. Keep the grant out of history.
Direct Responses streams over HTTP or a session WebSocket. Show previews,
tool calls and results as they arrive. Only completed output can dispatch a
tool or become an answer. Preserve available response identifiers and usage
including cached tokens. Never retry or change transport on a disconnect.
Keep custom launchers optional. A provider must preserve the supplied
instructions and tool surface or disclose any difference. Native session identity stays with
Longhand regardless of the provider. Restore the recorded provider and model
on resume unless the caller explicitly chooses a different route. Repeating
a run ID in the same session must never dispatch the same work again.

With the `timeline` capability, a client may ask for a new session before
an original user prompt (`before`), through a recorded answer (`fork`) or at
the idle tip (`fork` without a turn). Resolve turn IDs in that session only.
Copy the reachable Git prefix, not the parent's working files or provider
connection. Reject unknown turns before publishing a session. Opening the
branch must neither modify the original nor dispatch inference.

Find saved sessions in their project by message title or ID. Opening a
session displays its original messages before the next send, including
recorded failures. A later change to a Markdown file cannot replace what
was said. A rejected worker frame must release the reader before waiting
for the writer to exit.

A display update can span several events under one item ID. A single
recorded tool result may travel by file range while its bytes still
match the receipt. The model receives the original receipt.

A client links no Longhand code. It reaches a history only by asking
this backend over the [provider protocol](../roost/plugins/README.md#provider).
`longhand --stdio` advertises `references` and answers one `reference` request
at a time with text. It lists, opens, previews and keeps references, pages
the original messages, prints the checkout path and appends a cited passage.
None of these starts a model. Keep with nothing selected means the final
answer of the run the client names as newest. It requires that run's
successfully recorded answer and otherwise keeps nothing. [One function](tools/references.rs)
decides this. A conversation a client drives directly on Codex or Claude
is outside Longhand. It is not recorded here. The terminal and GUI follow
the same references. No provider or Git library dependencies flow into qat,
Lodestone or the rendering primitives. Keep production Rust free of external
crates.

Ordinary Codex remains available unchanged. Try the existing app-server
facilities first. A dynamic function tool can route through `item/tool/call`.
A historical turn fork can carry an assignment. Experimental `thread/sample`
is a candidate for text-only work at the latest eligible turn. Verify each
capability before advertising it. Explain unsupported boundaries instead
of silently substituting the latest context. Keep the document conventions
out of Codex itself.

Use ordinary Git plumbing for exact object reads, isolated indexes and
conditional publication of multiple refs. [Grit](guiding-light-context.md#grit-on-the-existing-checkout)
remains an optional inspection client. Any replacement writer must preserve
path isolation and the same interruption guarantees.

## How to judge the experiment

Start offline in the checkout. Use a small recorded conversation, a local
provider fixture and ordinary Git as independent references. Coordinate
scope and cost before live model calls, parallel agent runs or load tests.

| Exercise | Pass condition |
| --- | --- |
| Send, edit externally, reopen | The sent bytes and latest edit are both recoverable. A simultaneous save, duplicate timestamp or midnight rollover loses neither message. |
| Run the two-worker case | F follows the receiving tip alone. Its reference still opens D after both worker worktrees close. Taking one finding preserves unrelated edits. Neither worker's instructions enter the parent's next request. |
| Inspect a failed action and correct it | Inspection runs nothing. One explicit retry creates one linked attempt. Reverse-order results stay paired. |
| Restart during capture or dispatch | No false completion, duplicate send, lost draft or silent fallback to a newer body. |
| Close worktrees and rebuild indexes | Git still recovers source revisions. Longhand reconstructs references, branches and action outcomes without a running worker. |
| Keep after a failed turn | With nothing selected, Keep refuses. It never opens an earlier answer, commentary or partial text. |
| Use a backend without Longhand | Ordinary Codex and Claude still start, resume and work. A Longhand action there is refused in the backend's name and nothing is written. |

Measure commit latency, history lookup, time to open a branch, checkout
bytes, peak memory and idle activity against the same input without capture.
Keep storage work off the input and rendering paths. Bound queued writes
and resident buffers. Opening a reference must not materialise the whole
history. Pause with a recoverable error if a limit prevents faithful capture.

Decide from those measurements whether Git alone can sustain the event rate,
when a worktree is worth its cost and whether a native Touchstone tool earns
its place alongside Shell and Agent. A Bash rewrite, standalone Responses
client, network service and new workflow language are outside this experiment.
