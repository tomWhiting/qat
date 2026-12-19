# Ferry

Ferry turns a TypeScript SDK and its API specification, both at pinned
revisions, into a Rust crate with no dependencies, and into an account of
what came across, what did not and why. It runs offline and makes no use of
agents or inference: the same pins, tools and settings give the same bytes.

The [specification](SPEC.md) states the four outcomes and where each stands.
The [decisions](docs/decisions.md) record why it is built this way, including
one decision that is still open: [which language the generator is written
in](docs/decisions.md#d1-generator-language).

## Use

Run from this directory. Node 26, Cargo and `just` are the only tools.

```sh
just fetch resend        # once, online: download the pinned archives into .cache
just api resend          # generate out/resend, check it against the SDK, write findings
just everything          # both APIs and every check
```

`just api <name>` writes, under `out/<name>/`:

| File | Holds |
|---|---|
| `src/` | The crate: `types`, `ops`, `client`, `meta`, `dispatch` and a copy of the runtime as `rt` |
| `PROVENANCE` | The pinned inputs, once, so a new revision changes only files whose content changes |
| `ledger.json` | Every decision the generator made, with its evidence |
| `verified.json` | One line per checked case: replayed probes and fixtures |
| `FINDINGS.md` | What did not come across, grouped by cause, with ranges, pointers and commands |
| `coverage.json` | One row per operation, input, type, member, variant and specification item |

## Call the generated code

Each SDK method is a module with typed `Args`, a `request` function that
builds the request without sending it, a `response` function that interprets
a status, headers and body, and `call`, which joins them through a
`Transport` the caller supplies. Nothing in the crate opens a socket.

```rust
use ferry_resend::client::{Client, Config};
use ferry_resend::ops::emails;
use ferry_resend::types::emails::interfaces::create_email_options_interface as send;

let mut payload = send::CreateEmailOptions::new(send::CreateEmailOptionsTo::Text(to));
payload.subject = Some("hello".to_owned());
let mut client = Client { config: Config::new(key), transport };
let reply = emails::send::call(&mut client, &emails::send::Args { payload, request_options: None })?;
```

`Option<T>` is a member that may be absent and `Nullable<T>` one that may be
null; `Option<Nullable<T>>` keeps the two apart in both directions. Members
and variants the types do not declare are kept (`extra`, `Unknown`) and
reported as notes on the reply. An input the generator could not carry across
is refused with `BuildError::Unsupported` when set, never dropped. Streams
return an iterator of typed events. Retries, pagination helpers and typed
error bodies are not generated; the findings say so per API.

[`callers/tests`](callers/tests) holds working callers of both crates.

## How it knows

Three sources of evidence are joined per operation and per member.

1. **Declarations.** The pinned TypeScript compiler reads the SDK from the
   archive in memory. The inventory records every exported declaration, every
   method reachable from the client, where each lives and what each reference
   resolves to.
2. **Behaviour.** The SDK itself runs in a sandbox with no network, clock or
   environment. Each method is called with marked inputs, one changed at a
   time, and the request it tries to send is compared. That shows where each
   input goes, how it is renamed and encoded, which inputs do nothing, and,
   from canned responses, how results, errors, retries and streams are
   interpreted. Stack frames of each request give the implementation
   references.
3. **Specification.** OpenAPI operations, parameters, schemas and
   constraints are matched to what was declared and observed. Disagreements
   are listed, and widen the generated type rather than pick a side.

## Work on one gap

Every gap in `FINDINGS.md` carries its root cause, the operations and types
it blocks, the endpoint, the SDK file with line and column range, the
specification pointer, implementation references and two commands:

```sh
node gen/cli.ts explain resend 'contacts.imports.create#0'   # everything known about one operation; exit 0 once generated
just api resend                                               # regenerate, verify and report
```

`explain` runs the same stages as `just api` for one operation, in about a
second, and prints what was declared, what was observed (including why a
probe failed and the frames it reached), the specification match and what was
generated.

## Checks

| Recipe | Shows |
|---|---|
| `just same <api>` | Two clean runs and `out/<api>` agree byte for byte, findings included |
| `just api <api>` | Every observed request and response replays through the generated crate; every fixture passes |
| `just callers` | Hand-written Rust callers send the SDK's bytes and read typed results, errors and streams |
| `just removals` | Removing a member or variant makes verification fail |
| `just isolation` | An unsupported construct blocks one operation; the rest still compile and pass; the findings locate it |
| `just test` | Runtime, report tool and reconciliation tests and lints |

Two tiers of checking are kept apart in every count. A **fixture** is a
hand-written scenario (`apis/<api>/fixtures.json`) run through the real SDK
to record what it sends and returns, then through the generated crate. A
**replay** runs the generator's own probes through the generated crate: it
catches a generator that contradicts what it observed, not a wrong
observation. Coverage is reported as complete only when nothing is a gap and
every generated operation has a fixture, which is true of neither API today.

## Layout

| Path | Holds |
|---|---|
| `apis/<api>/` | `pins.json` (revisions and digests), `settings.json`, `fixtures.json`, `overlays/` |
| `tools.json` | The pinned TypeScript compiler |
| `gen/` | The generator: inventory, sandbox and probes, reconciliation, lowering, emission, ledger |
| `runtime/` | `ferry-rt`: JSON, codecs, URL and SSE handling, transport traits, timestamps; copied into each crate |
| `report/` | `ferry-report`: ledger to findings and coverage, in Rust |
| `callers/` | Hand-written callers of the generated crates |
| `tests/` | Reconciliation tests and the isolation test |
| `out/<api>/` | Generated crates and their findings |

An overlay (`apis/<api>/overlays/<name>.json`) edits the pinned inputs in
memory, for trying a construct or an upstream change without a new archive:
`node gen/cli.ts check resend --overlay unsupported-construct --out "$(mktemp -d)"`.

## Limits

- Two APIs have been tried: Anthropic (488 SDK operations, 500 in the
  specification) and Resend (152 and 146). The findings for each list every
  gap; the largest classes are multipart bodies, per-request overrides,
  methods that send several requests or none, and class-typed inputs.
- Fixtures cover five Resend and four Anthropic operations. Everything else
  generated is checked by replay only. Verification is tracked per operation
  half, not per member.
- Decoding requires every member the SDK declares as required. The SDK does
  not check, so a response the SDK would pass through can fail to decode. The
  Anthropic specification's own example omits members its schema requires.
- The generator's TypeScript is run directly by Node and has not been type
  checked: type declarations for Node are not among the pinned tools.
- The specification stages (`gen/spec.ts`, `gen/reconcile.ts`) were written
  under delegation and pass their 17 tests; they have not had a second
  reading. Known false positives are listed in the decisions.
- A real change of pinned revision has not been run, since that needs the
  network. Overlays stand in for it.
