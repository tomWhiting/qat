# Follow a decision through Liminal

Can a reader whose checkout predates D42 recover its exact wording and
distinguish a missing decision from a missing revision? This tests the
[service boundary](../MODEL.md#carry-the-basis-across-a-service-boundary)
using public Git excerpts and synthetic history only.

Run `just station` at the repository root with the sibling checkout at
`../../projects/ablative-mono`, or `just station /path/to/ablative-mono`. The
[build driver](trial.py) needs local Go and Rust toolchains, the sibling
SDK and cached Cargo inputs. The [caller](check.py) needs Python 3.11+,
Git with `clone --revision`, local Git objects, the Liminal CLI and
permission to bind loopback sockets. A blocked bind fails the run.

With binaries already built, run the caller directly against a trusted
[catalogue](../examples/catalog.rs) export. It accepts an optional
`--liminal PATH` for the exchange executable.

```sh
python3 -IB ops-bench/liminal/check.py "$station" "$catalog" --pipeline --lodestone "$pipeline"
python3 -IB ops-bench/liminal/check.py "$station" "$catalog" --pipeline --lodestone "$pipeline" \
  --history-reader "$bench_b3"
```

## What must happen

1. The caller gets a shallow local clone of `d25c744` without D42 or
   commit `5c870c6`. A fresh exchange announces distinct ephemeral wire
   and health ports on IPv4 loopback. The first call fails with
   `no_server`. Once the worker reports registration, the client must
   discover the evidence subject and both activity schemas.
2. Ask for the membership decision pinned to `5c870c6` using the full
   commit ID. Compare the reply with independently sliced Git bytes,
   including lines 631–642 of `docs/decisions.md` and byte 35832.
   The same request pinned to `d25c744` must return `revision unavailable`.
   Short and uppercase IDs are invalid. The known `comment-plan` case
   has no decision and must return success with zero matches.
3. Check both registration spans and a reported failure as separate
   roles. Reject a write, an access override and duplicate field names
   disguised by JSON escaping. A 1,024-byte call succeeds. One more
   byte fails at the one-shot client with no stdout.
4. With the [history reader](../haematite/main.rs), seed the private
   fixture, append an attempt and append a review. Read saved, head and
   saved again. Require visible attempt and review counts of (2, 1),
   (3, 2) and (2, 1) with exact public links. Flip one bit in the
   scratch receipt. Both bases must now return `history unavailable`,
   just as they do when the reader is disabled. D42 remains readable.

## Read several replies without closing stdin

`station pipe --server IP:PORT` takes one JSON object per LF-terminated
line. Each input gets one compact JSON reply followed by LF. Limits
exclude LF and are 1,024 bytes in and 48 KiB out. The caller waits for
each reply before sending the next line. It checks two successful reads,
blank and malformed lines, 1,025- and 65,537-byte refusals, then a
successful read. EOF between lines exits cleanly. An unterminated final
request exits 1 without another reply. SIGINT must stop an idle reader
while its writer stays open.

At the Go [pipe boundary](pipe_test.go), cancel the parent context during
the second read or just before the second call returns a valid answer.
Only the first complete line may reach the writer. Cancellation during
a read also prevents a new call or a local refusal. Checking the final
error alone missed all three failures. This covers cancellation observed
before publication. It cannot retract an outstanding write or wake
blocked I/O. The CLI interrupt check above exercises a separate path.

The same caller uses Go's virtual clock to return valid JSON after the
second call's eight-second deadline, with the parent still active.
The pipe must return the deadline error, retain exactly the first line
and leave the third request uncalled. Previously all three replies
reached the writer and the pipe reported success.

`--lodestone` passes the original decision and empty plan replies to
[the pipeline host](../../examples/pipeline/main.rs) as individual
`--expr` inputs. Search `.matches[] | .text` for two newlines followed by
`[R52` and for the overlapping `R52`. Both ranges are half-open byte
offsets. The first is measured in the Git excerpt, the second in the
original JSON line. The empty plan must consume one record and emit
nothing. For one compact encoding the decision returned

```text
0.0 decoded=55..61 source=245..253
0.1 decoded=58..61 source=250..253
```

The same driver opens a second reader with `--jsonl`. It delivers the
decision, waits for a hit, then supplies the empty plan and decision
again. The reader must return hits for records 0 and 2 and exit with
`Limit(3) reads=3 passed=[3, 2, 2, 2]` while the writer remains open.
This checks flushing, demand and offsets without relying on EOF.
The driver relays the exact lines between the processes so it can check
each handoff independently.

A third check connects the station's stdout to Lodestone's stdin with
an OS pipe. The first hit must arrive before any later request. Next
come a refused pin, a successful read with no matches and the original
decision. Selecting successful public reads preserves hits 0 and 3
with the same source spans and `Limit(3) reads=4 passed=[4, 2, 2, 2]`.
The consumer must exit before the request writer closes. The station
then exits cleanly at EOF. Removing the result filter reproduced a
missing second hit because a refusal has no array to iterate.

The caller recomputes the offsets on every run. Three scratch controls
failed as intended when the catalogue moved only D42's byte by one,
the history reader answered head with saved, or the pipeline reported
a different JSON start for the same match.

## Two readers

Run `check.py` with `--parallel` or use `just station`. The
[second exchange](parallel.py) holds a private synthetic history helper
on a Unix socket. A second client must retrieve the exact D42 excerpt.
Then challenge the helper to confirm it is still waiting. Only then
release it. Check both replies, close the connection and repeat with
the first client killed and reaped. After each case, request a
different revision and check the refusal.

The serial worker returned the public answer only after the helper
timed out. The challenge then failed with a broken pipe. An earlier
FIFO driver missed an EOF event on macOS even after the final
acknowledgement. The duplex socket checks both explicitly.

The worker runs two bounded loops. The SDK serializes receipt and
correlates replies. If one turn fails, both loops retire and the
worker closes. When both are occupied a third request can still wait.
Disconnecting a caller does not cancel its helper. The helper has a
three-second deadline and a one-second pipe cleanup allowance.

## Limits

Each run starts its own open exchange, worker and clients in separate
temporary homes. No pass, ambient Liminal configuration or existing
station is needed. Startup waits on output for up to 15 seconds. Calls,
individual pipe replies and shutdown have 10-second deadlines. The
caller requires zero worker and exchange exits after termination,
the exchange's clean shutdown report and removal of the temporary tree.

This covers isolated local exchanges and a fixed public view.
It leaves authenticated routing, live room integration, saturation and crash recovery open. A registered test or a reported
failure alone cannot establish that a test ran.

## Replay the record without a connection

Choose new output paths. From the repository root run

```sh
just station ../../projects/ablative-mono target/public-reads.json
just replay target/public-reads.json target/public-reads.html
```

Open the HTML directly. No server, keys or Git objects are needed for
replay. The [record command](README.md#record-chosen-reads) supplies six
public reads with separate occurrence IDs,
including an empty plan, D42, a missing revision, a repeated request,
a reported failure and the timing table. These are consecutive test
calls on the isolated exchange. They contain no review-room traffic,
private receipts or operator credentials.

Move with the arrows. On the second read press `/`, type `R52` and
press Escape. Press `s` to see the matching source spelling at line 633,
byte 35890. The next read refused the requested revision. The following
read has the same evidence as step two, with an independent selection.
Go back twice to recover the original search. Use **Request and reply**
to inspect a step without repeating its call. The [file viewer check](../tests/trace-view.mjs)
accepts the dedicated Chromium executable and optionally the recorded
JSON as arguments. Source positions refer to the pinned Git blob. A
saved file can be edited and cannot prove its own authenticity.

## Switch focus

The [synthetic focus trial](../haematite/check_focus.py) uses two
separate stores. The station exposes only `focus` with a name
(`philosophy` or `tools`) and basis (`saved` or `head`). A shared lock
on the operator's permission file spans helper startup through worker
reply. A busy writer, unavailable store or lost access has the same
refusal. A link requires both endpoints and the relationship itself.
The caller cannot change the policy.

The [joined check](check.py) opens a separate exchange for the unlinked
history. Revoke either endpoint of the linked history and compare the
remaining bytes exactly. [Deliver the withheld reply last](../tests/replay-focus.mjs)
after signalling a change to the client. The test supplies this signal.
The lock cannot retract bytes already sent, and the exchange does not
provide live per-user revocation here. Keep this synthetic experiment
apart from the review room's shared feed.

### Missing change notice

A separate disposable trial on 15 December at `5b0d71a` with local
station changes kept one [delivery client](../ui/focus-delivery.ts)
alive. Hold a successful saved reply after the station call exits.
Revoke its peer. Through a separate caller, verify that the remaining
view equals an independent never-linked history and that the peer is
refused. Leave the original client unaware of both reads.

In both directions the original callback accepted the held reply.
Publishing exposed the old link until refresh. A change notice processed
before delivery blocked the reply. A notice after publication cleared
the view but could not prevent the earlier exposure. The delay was
outside the exchange. The test supplied every notice.

Check request order separately under unchanged permissions. Begin A,
then B for the same saved view. Stage B and try to publish A before B.
The two answers can be byte-identical. Require a refused A callback,
an empty view and then a successful B publication. Changing permissions
in this test can hide a missing request identity check.

A follow-up used a separate loopback relay from the permit operator to
a running test client. In both directions a delayed or silently dropped
notice still let the old link appear, even with an acknowledgement from
the relay. Processing the notice or detecting a closed connection cleared
the test view and blocked the old callbacks. Reconnecting left the view
blank until a fresh authorised reply was published. Removing the check
on connection loss exposed stale data in all three closure cases.

This protection begins when the client invalidates its view. The room
has no such live notification path. A remaining failure window lies
between changing permission and sending the notice. Lose the operator
there while keeping the client connected and compare its next visible
view with a fresh authorised read.
