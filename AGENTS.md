# Engineering practice

Start at the [project overview and current phase](README.md). Preserve byte-exact
output by default when stdout is redirected. Keep [NORTH_STAR.md](NORTH_STAR.md)
as the original discussion. Its proposals remain open until a decision is recorded.

## Design and implementation

- Start from the [outcome](SPEC.md) under study. State the observable behaviour,
  failure modes, resource bounds and rejection criteria before comparing designs.
  Include the simplest viable reference. Record any change to the outcome.
- Prefer small Rust crates named for one responsibility. Keep dependencies
  explicit and one-way. Keep terminal and CLI policy out of parsers and indexes.
- Keep production free of third-party dependencies. Bound working memory.
  Justify heap use and other lint exceptions locally with a reasoned `#[expect]`.
  Isolate unsafe code and document its safety invariants.
- Block on events when idle. Use deadlines for outstanding work. Measure
  idle wakeups and justify any periodic work.

## Delegation

Use the same model and engineering rules for delegated work. Give each agent
an explicit scope and acceptance cases. Require results, limits and unrun
checks in the handoff. The lead reviews the integration and verifies the
release executable on the affected path, including ordinary terminal access
when sandboxing changes device selection.

## Evidence

- Work in independently verifiable changes. Reproduce bugs with a failing test
  first. Test observable behaviour at boundaries, including malformed input and
  exhausted budgets.
- For terminal and concurrency tests, drive the public path. Synchronise on
  observed events. Deadlines detect hangs. Check output, exit and cleanup
  independently. Demonstrate that the oracle detects a deliberately broken case.
- Check optimised paths against a simple reference. Measure time and memory on
  the same workload before and after. Record the revision, machine, build,
  inputs and command so the comparison can be repeated.
- Run `just check` before committing. Apply formatting with `cargo fmt --all`
  as the recipe does. Use write mode for all formatting, including CI
  and delegated work. `just all` adds Kani, Verus and mutation testing.
  Confirm the intended tests and proofs actually ran. Report failures,
  skips and proof bounds explicitly.

## Records

- Use impersonal technical prose. Omit personal names from notes and comments.
- Keep one current description per subject. Update it with the change. Remove
  obsolete instructions and fold useful planning notes into the maintained record.
- When a feature lands, reconcile [usage](README.md), [progress and next
  work](docs/design.md#implementation-order) and the affected contract. Link
  evidence in place. Preserve the [runtime reference](docs/research.md#experiment-r13)
  when recording a new comparison.
- Keep reproducible experiments under `research/` when they need a script.
  Link each from the [research record](docs/research.md) with its question,
  command, result and limits. Keep generated traces outside the repository.
- For consequential decisions, append a dated entry with the question, options,
  evidence, decision and conditions for reconsideration. Link superseded entries
  to their replacements. Preserve negative results that ruled out an approach.
