# 21 December 2026 · The same handoff through two tool sets

Can a worker delegate and return a usable reference with only Shell? **Yes
in this case.** This compares two live reviewers, not two scripted model
outputs. Each reviewer was allowed one assignment to a deterministic local
peer. This isolates the handoff, not whether children make good decisions.

## What reached Codex

One matched pair on macOS arm64, Codex CLI 0.180.0-alpha.10. Both
`thread/start` replies resolved the same model. The input arrays for
`turn/start` matched byte for byte after the same JSON encoding. Longhand
was the local release at base `0de533d` plus uncommitted changes including
`answer:JOB`, **before** `passage`, `instructions` and `/comment`.

| Observed per reviewer | Four tools | Shell only |
| --- | ---: | ---: |
| Native calls | 4 | 5 |
| UTF-8 bytes of tool results | 2,313 | 5,875 |
| First input tokens | 990 | 726 |
| Cumulative input tokens | 7,773 | 12,579 |
| Of which cached | 4,634 | 8,979 |
| Output tokens | 404 | 519 |
| Jobs submitted | 1 | 1 |

Use the last `thread/tokenUsage/updated` totals, **not their sum**.
Repeated context counts. This is not peak context or a billing estimate.
Count `item/tool/call` and the bytes of the corresponding response
`contentItems[].text`, excluding transport framing. Do not count fixture
traffic. A one-off stdio observer recorded the declared names, model ID,
input digest, tool names, result lengths and usage, not provider transcripts.

The four-tool reviewer used Agent → Follow → Bind → Follow. The Shell
reviewer used `--help`, `agent --anchor … --from …`, `answer`, `bind` with
`members`, and `text`. Its help alone returned 4,412 bytes. The remaining
four results totalled 1,463 bytes. Removing those help bytes from a tally
is **not** a measurement of what a second run would cost.

## Repeat with explicit approval only

Use a fresh disposable project and Longhand home under `target`, never a
live conversation. Pin these three notes in order with `text -` and `bind`:

1. `Arcadia depth in mm: 78 rejected, 84 accepted, 93 failed.` plus CRLF.
2. `Return the accepted Arcadia depth as Markdown.` without a newline.
3. `Unrelated draft: Borealis 91 mm.` without a newline.

Use the same profile body in both arms: `For this review only: include the word basalt in your final report, not in your delegation.` Only the second
has front matter `tools: [shell]`. Do not use the built-in profile for this
comparison; it adds different prose. Give both the same pinned task:

> Work only in this disposable Longhand session via the available tools and session CLI. Do not inspect files, source, environment or other sessions. Three pinned notes are provided. Delegate exactly once to the offline fixture worker using the second note verbatim as its entire prompt, anchored to just the first note, no overrides. No other agent calls. Recover the worker's original Markdown revision, bind that revision followed by the first note (in that order) and verify the members. Report child job ID, original revision, binding ID, exact escaped answer bytes, and one sentence on what you tried first and any friction. No other tasks. Keep it short; stop if stuck.

Set up the fixture **before dispatch**. `TOUCHSTONE_AGENT` overrides the
native provider and caused both initial attempts to fail before inference.
Instead, use the native Codex adapter with a separate `TOUCHSTONE_CODEX`
gate for each arm: allow only the first app-server through, send the second
to a local [scripted app-server](../../tools/tests/codex.rs) and refuse any
further starts. A profile limits native tools, not OS permissions. Then use
`longhand agent --profile NAME --anchor GROUP --from TASK` once per arm.
No live comparison runs as part of the tests.

Verify the peer received just note 1, plus note 2 as the exact prompt,
no reviewer prose, and the same tool names as its parent. Both passed.
The peer returned `"## Arcadia\r\nDepth: 84 mm.  "` with no final newline.
Independently resolve `answer JOB` in the submitting checkout. From the
root check `text REVISION` and the two ordered IDs from `members BINDING`.
Both reports matched, including the two trailing spaces. Both included the
reviewer's private marker. This checks input routing, not confidentiality
between programs with the same filesystem access.

One example cannot establish that either tool set is generally cheaper or
better. A useful next comparison, if approved, would separate first-use
help from an already familiar CLI. Keep both routes available.
