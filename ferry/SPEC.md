# Ferry specification

Given a TypeScript SDK source tree and an API specification at known
revisions, Ferry generates usable Rust types, codecs and callable client
methods, and accounts for everything it did and did not carry across. The
generator runs offline, without agents or inference. Generated Rust depends
on nothing outside the standard library, and transport is supplied by the
caller.

## Outcomes

### O1. The same inputs give the same bytes

- **Result.** With the same pins (`apis/<api>/pins.json`), tools
  (`tools.json`) and settings, two clean runs produce byte-identical Rust,
  ledger, verification results, findings and coverage. A change upstream
  changes only the files whose content it affects.
- **Rejections.** No file carries a time, host name, path outside the tree or
  value that depends on the order or number of other operations. Archives
  whose digest differs from the pin are refused before use.
- **Check.** `just same <api>`. For a change upstream, an overlay that adds
  one method changes the two modules it touches plus the four record files;
  `just isolation` asserts that list exactly.

### O2. Everything is accounted for

- **Result.** Every public operation, input, type, member, variant and
  client option of the SDK, and every operation, parameter, schema, property,
  variant, literal, constraint, request body and response of the
  specification, has one row in `coverage.json` with a disposition:
  generated, matched, merged, excluded, refused, no-effect, untyped, blocked
  or gap. Every disposition other than generated or matched carries a reason.
  Disagreements between SDK and specification are rows of their own.
- **Rejections.** Nothing is narrowed or defaulted without a row: a
  disagreement widens the type (absent or null admitted, or raw JSON); an
  input the generator cannot carry is refused at the call when set; an
  undeclared member or variant in a response is kept and noted.
- **Claim.** `FINDINGS.md` says coverage is complete only when no row is a
  gap, refusal, untyped member or blocked half, and every generated operation
  half is checked by a fixture.

### O3. Generated callers work against independent fixtures

- **Result.** For two unrelated APIs, hand-written Rust callers build typed
  arguments, send the bytes the TypeScript SDK sends for the same scenario,
  and read typed results. Absent and null stay distinct in both directions.
  Error statuses give the SDK's error class and the body. Streams yield typed
  events, skip what the SDK skips and stop where it stops.
- **Reference.** The expected request and outcome of each fixture are
  recorded by running the scenario through the SDK itself in the sandbox.
- **Rejections.** Removing a member or variant from the generated types makes
  verification fail (`just removals`).

### O4. One unsupported construct blocks only its dependents

- **Result.** With an unsupported construct in the inputs, every unaffected
  method still compiles and passes its checks. The findings give the root
  failure, the operations and types blocked with it, the endpoint, the file
  with line and column range of the construct and of the method, the
  specification pointer, implementation references, and commands to reproduce
  and recheck one operation.
- **Check.** `just isolation`, with the overlay
  `apis/resend/overlays/unsupported-construct.json`.
- **Closing a gap.** Supporting the construct changes the blocked operation's
  module and the record files, and nothing unrelated.

## Budgets

Measured 2026-12-19 on the development host (Darwin 25.6.0, Node 26.13.1,
Cargo 1.100.1), with the generated crates already built once.

| Step | Wall time |
|---|---|
| `node gen/cli.ts check resend` (generate, 1,509 replays, 8 fixtures) | 3 s |
| `node gen/cli.ts check anthropic` (generate, 4,820 replays, 9 fixtures) | 20 s |
| `node gen/cli.ts explain <api> <operation>` | 1 s (Resend), 3 s (Anthropic) |
| `ferry-report out/<api>` | 0.02 s (Resend), 0.11 s (Anthropic) |
| `just everything` | 3 min 31 s |

Generated code bounds what it reads: `Config::max_response_bytes` for a
complete response and `ERROR_BODY_LIMIT` for an error body met while opening
a stream. JSON nesting is bounded by `rt::MAX_DEPTH`.

## Progress

| Outcome | State | Smallest outstanding case |
|---|---|---|
| O1 | Shown for both APIs | A real change of pinned revision; run when the network is available |
| O2 | Rows exist for every item; coverage is partial for both APIs | Per-member verification marks; see the gap classes at the top of each `FINDINGS.md` |
| O3 | Shown: 17 fixtures, 7 caller tests, 4 removals caught | Fixtures for more than nine operations |
| O4 | Shown, with a regression test | A construct inside a response type rather than an input |
