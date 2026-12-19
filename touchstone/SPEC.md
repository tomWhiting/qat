# Touchstone

**Design and current scope** · [Guiding discussion](guiding-light-context.md)

Open an old reply in a text editor, turn it into a plan, and give two people
or agents different parts of it. Keep talking. Bring back one finding. Later,
open the plan as it was sent, as either agent received it, or as it stands now.
Follow the finding back to the work behind it.

The first message needs no title, project classification, template or plan.
A **Touchstone** is a reference someone chooses to give significance to.
It can become important long after it was written.

## The first useful loop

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

**Touchstone owns sessions. Roost is a client.** Launch in the project.
Touchstone chooses the history checkout and passes its absolute path to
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

**Git records ancestry. References connect independent work.** Touchstone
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

Choose separately where work branches and what the worker receives. The
Git branch records where the work started. The provider request records
what went into context. A worktree is just a place to edit files.

The Touchstone Agent tool always starts background work **in the project**.
It inherits the root tool access. Its history worktree follows the anchor.
A profile changes the instructions for that assignment only. The compiled
author and reviewer profiles inherit all available tools. A user can
explicitly narrow a custom profile. A descendant cannot restore access
with a different profile. A launcher must honour these restrictions.

A client has no `work` or `agent` operation of its own. An earlier Roost
integration sent an isolated text request or opened a fresh Codex thread
in a linked checkout. Roost no longer contains it. Touchstone refuses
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

The [Touchstone executable](tools/README.md) implements these calls for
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

Every call carries a short `description` of intent. Each tool accepts piped
input and can send its output onward through an optional `pipe`. A trailing
question mark denotes an optional argument.

| Tool | Arguments | What it does |
| --- | --- | --- |
| Shell | `command`, `background?` | Run a command in the project. |
| Agent | `prompt`, `anchor?`, `profile?` | Start background work. The anchor supplies context. Only the child loads the selected profile and its instructions. |
| Bind | `refs`, `name?` | Associate an ordered array of references. Return a durable reference even when unnamed. |
| Follow | `ref`, `input?` | Read one reference or an array of references. Supply input to one advertised action to perform it. |

Binding alone is useful. It requires no inference, document creation or
acceptance. Pipe a binding to Agent to commission an interpretation, or
to Shell to work with its contents. The originals keep their identities.

### Follow a reference

Collections have references too. Follow `"actions"`, `"agents"`, `"messages"`
or `"bindings"` to discover their members. Follow a member to see what
it connects to. Neither operation needs a mode or a list argument.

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
already discarded lines, the record cannot supply them. Keep large payloads
out of the ordinary Markdown checkout. Preserve retrievable data within the
configured limits and expose omissions. Shell output of any size is kept as
[files in an output commit](tools/README.md#output-of-any-size) and read by
commit, path and byte range. A receipt shows a bounded part and states the size. Keep history private by default.
Sharing a result must not publish the repository or unrelated credentials.

## Roost and Codex

Follow [Roost's ownership boundaries](../roost/ARCHITECTURE.md). Keep the
history usable without a renderer. Roost is the client. Touchstone is the
harness. It owns the conversation, prompt, tools and dispatch. Codex app
server and Claude Code via the Agent SDK or CLI belong behind Touchstone
as inference providers. The [built-in adapters](tools/README.md#from-roost)
use app-server dynamic functions and a local stdio MCP server respectively.
Keep custom launchers optional. A provider must preserve the supplied
instructions and tool surface or disclose any difference. Native session identity stays with
Touchstone regardless of the provider. Restore the recorded provider and model
on resume unless the caller explicitly chooses a different route. Repeating
a run ID in the same session must never dispatch the same work again.

A display update can span several events under one item ID. A single
recorded tool result may travel by file range while its bytes still
match the receipt. The model receives the original receipt.

A client links no Touchstone code. It reaches a history only by asking
this backend over the [provider protocol](../roost/plugins/README.md#provider).
`ts --stdio` advertises `references` and answers one `reference` request
at a time with text. It lists, opens, previews and keeps references, pages
the original messages, prints the checkout path and appends a cited passage.
None of these starts a model. Keep with nothing selected means the final
answer of the run the client names as newest. It requires that run's
successfully recorded answer and otherwise keeps nothing. [One function](tools/references.rs)
decides this. A conversation a client drives directly on Codex or Claude
is outside Touchstone. It is not recorded here. The terminal and GUI follow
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
| Close worktrees and rebuild indexes | Git still recovers source revisions. Touchstone reconstructs references, branches and action outcomes without a running worker. |
| Keep after a failed turn | With nothing selected, Keep refuses. It never opens an earlier answer, commentary or partial text. |
| Use a backend without Touchstone | Ordinary Codex and Claude still start, resume and work. A Touchstone action there is refused in the backend's name and nothing is written. |

Measure commit latency, history lookup, time to open a branch, checkout
bytes, peak memory and idle activity against the same input without capture.
Keep storage work off the input and rendering paths. Bound queued writes
and resident buffers. Opening a reference must not materialise the whole
history. Pause with a recoverable error if a limit prevents faithful capture.

Decide from those measurements whether Git alone can sustain the event rate,
when a worktree is worth its cost and whether a native Touchstone tool earns
its place alongside Shell and Agent. A Bash rewrite, standalone Responses
client, network service and new workflow language are outside this experiment.
