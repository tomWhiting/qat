# Ferry decisions

Dated decisions with the options considered, the evidence, the choice and
what would reopen it. Negative results are kept.

## D1. Generator language

2026-12-19. **Open: the choice below is provisional and awaits the owner.**

- **Question.** The output is Rust and the surrounding work is Rust. Which
  parts of the generator must be something else?
- **Options.** (a) Everything in TypeScript. (b) A TypeScript extractor that
  writes facts, with reconciliation, lowering, emission, findings and
  verification in Rust. (c) Everything in Rust, with a TypeScript parser and
  type resolver written or vendored in Rust.
- **Evidence.** Two stages need a JavaScript engine whatever is chosen:
  resolving references and types as the TypeScript compiler does, and running
  the SDK itself to observe how each method builds a request and reads a
  response. Option (c) gives up the second and re-implements the first, and
  the second is what found most of what the declarations do not say:
  renames, encodings, inputs with no effect, header construction, error
  classes, stream rules. The stages after the facts exist have no such need:
  lowering, emission, verification driving and the ledger are about 1,800 of
  the generator's 8,100 TypeScript lines, and reconciliation another 1,700.
- **Choice so far.** (a) for everything written before the question was
  raised; (b) from then on: the findings and coverage stage is a Rust program
  (`report/`) that reads only `ledger.json`. The verification runner, the
  runtime and the callers were Rust from the start.
- **Reopen.** On the owner's decision. Moving lowering and emission to Rust
  under (b) is a port of settled behaviour: the replay and fixture transcripts
  and the byte-identity check give it an exact reference.

## D2. Observe the SDK by running it

2026-12-19.

- **Options.** Static analysis of method bodies; or running each method in a
  sandbox and comparing the requests it attempts.
- **Evidence.** Both SDKs route every method through shared request code
  with option merging, header construction and body transforms several calls
  deep. Running them needs no model of that code. The sandbox replaces
  `fetch`, timers, the clock, randomness, the environment and the process, so
  runs repeat exactly.
- **Choice.** Run it. Static analysis supplies declarations, ranges and
  call targets; observation supplies behaviour. An operation that cannot be
  observed is a gap with the reason the probe failed.
- **Limits.** Only what a probe exercises is known. Inputs are varied one at
  a time, so behaviour that needs two inputs together is not seen. Bindings
  deeper than one member below an argument are treated as one value.
- **Reopen.** If an SDK needs a runtime the sandbox cannot stand in for.

## D3. Requests are built without sending

2026-12-19. Each operation has `request(config, args) -> Request` and
`response(status, headers, body)`; `call` joins them through a `Transport`
trait with one method. Chosen over a bundled HTTP client so that nobody
re-implements HTTP, TLS or WebSockets and so that request bytes can be
checked without a network. Retries are left to the caller; the statuses the
SDK retries are listed in `meta::RETRIED_STATUSES`. Reopen if a caller needs
the SDK's retry timing reproduced.

## D4. Types keep what they are given

2026-12-19. Structs carry `extra` for undeclared members; string enums carry
`Unknown(String)`; tagged enums `Unknown(Json)`. Absent is `Option`, null is
`Nullable`, and a member that may be either is `Option<Nullable<T>>`. Chosen
over rejecting unknown data (an API adds members freely) and over dropping it
(silent loss). Each undeclared member or variant met while decoding is a note
on the reply, which is what lets verification catch a removed member.

## D5. Refuse rather than drop

2026-12-19. An input whose effect is not generated returns
`BuildError::Unsupported` when the caller sets it. An input observed to have
no effect is accepted and ignored, as the SDK does. A required input that
cannot be carried makes the operation a gap. The alternative, sending the
request without the input, would differ from the SDK without notice.

## D6. A disagreement widens

2026-12-19. Where SDK and specification disagree on a member, the generated
type admits both: optional if either says optional, nullable if either says
nullable, raw JSON if the types differ. One exception: a member the SDK fixes
to a single value (for example `stream: true` on one overload) stays required
even where the specification makes it optional, because that value is what
selects the overload.

- **Negative result.** Without the exception a typed streaming caller sent a
  body without `"stream":true`; the caller test caught it.
- **Cost.** The Resend specification marks almost nothing required, so most
  members of its request types are `Option`. Each is listed under
  `optionality`.
- **Known false positives.** `batch.send` reports three members missing that
  the SDK sends inside array items; twenty Anthropic beta operations pair
  with the non-beta path because the pinned SDK does not send `?beta=true`;
  `messages.batches.results` pairs with retrieve.

## D7. Required members are required when decoding

2026-12-19. A response lacking a member the SDK declares as required fails to
decode. The SDK does not check, so it would pass such a response through.
Chosen because a typed value with an invented default is worse than an error
that names the pointer. Evidence against: the Anthropic specification's own
example for a message omits `container` and six members of `usage` that its
schema requires. Reopen if real responses are found to omit required members;
the remedy would be to widen those members to `Option` with a finding each.

## D8. Headers that describe the caller are left out

2026-12-19. Headers matching patterns in `settings.json` (`user-agent`,
`x-stainless-*`) and headers that differed between two simulated platforms or
between attempts are not generated and are listed in `meta::EXCLUDED_HEADERS`
and in the findings. They describe the TypeScript runtime, which the Rust
caller is not.

## D9. Provenance in one file

2026-12-19. The pinned inputs are named in `PROVENANCE` and `ledger.json`
only. An earlier form stamped them at the top of every generated file, so an
overlay touching one method changed all 296 files of the Resend crate.

- **Related negative result.** A refusal message quoted a probe value, and
  probe values number themselves by position among all operations, so adding
  one operation changed a message in an unrelated module. Reasons are now
  written without probe values.

## D10. `Date` is an instant written as `toISOString` writes it

2026-12-19. Introduced to close the gap used for outcome O4. A `Date` input
becomes `rt::Timestamp`: milliseconds since the epoch within the range a
`Date` can hold, encoded as the exact text `toISOString` gives, and decoded
only from that text so that reading and writing never change bytes. The
probe passes a real `Date` and confirms the SDK sends that text; an SDK that
sends another form is reported as a transfer the generator does not support.
A place that also admits a string keeps the string. The specification's
`string` with `format: date-time` agrees with it.

- **Churn of the fix.** In the unmodified APIs only `src/rt/mod.rs` and the
  new `src/rt/time.rs` changed. In the crate with the construct, the blocked
  operation's module, its types module, `dispatch.rs`, `meta.rs` and the
  record files changed.

## D11. Two tiers of verification, reported apart

2026-12-19. Replay of the generator's own probes is cheap and covers every
generated operation, but cannot find a wrong observation. Fixtures are
independent and few. Every count in the findings separates them, and
complete coverage requires fixtures. Replay earned its place: it found six
generator defects (success rule poisoned by one throwing method, `-_.` never
tested by the encoding probe, map-like objects lowered as structs, probe
members replayed into rewritten values, envelope types used as bodies, SDK
additions such as `_request_id` treated as body members). Fixtures found
three more in the fixtures themselves and one in the generator (D6).
