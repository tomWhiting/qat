# Working on qat

qat is a read-only terminal reader. Redirected output preserves every byte by
default. Start with the relevant [outcome](SPEC.md) and its [progress
row](docs/design.md#current-progress). Follow only the links needed for
the task. [North Star](NORTH_STAR.md) preserves the original discussion
verbatim. The [ledger](docs/decisions.md) records adopted decisions.

| Task | Open when needed |
|---|---|
| Coordinate work or hand off a finding | [Working together](CONTRIBUTING.md) |
| Design or review Ops Bench interactions | [Workspace](ops-bench/WORKSPACE.md) · [UI skill](.agents/skills/ops-bench-ui/SKILL.md) |
| Change a command or crate | [Usage](README.md#use) · [boundaries](docs/design.md#workspace-layout) |
| Design search or filters | [Lodestone](lodestone/README.md) · [Query libraries](docs/queries.md) |
| Reproduce a pager issue | [Session](docs/session.md) · [terminal skill](.agents/skills/qat-terminal/SKILL.md) |
| Compare designs | [Lessons and experiments](docs/research.md) · [experiment skill](.agents/skills/qat-experiment/SKILL.md) |
| Audit proof coverage or mutations | [Proof skill](.agents/skills/qat-proof/SKILL.md) |

## Change and verify

- State the observable result, failures, budgets, reference and rejection
  cases first. Reproduce bugs with a failing test. Exercise malformed
  inputs and exhausted budgets. Keep changes independently verifiable.
- Prefer small Rust crates with one-way dependencies. Keep CLI and terminal
  policy outside parsers and indexes. No third-party production dependencies.
  Bound memory. Justify heap use and lint exceptions locally with `#[expect]`.
  Isolate unsafe code and document safety invariants.
- Block when idle. Use deadlines for pending work. Measure wakeups and
  justify periodic work. For terminal and concurrency tests drive public
  behaviour, synchronise on events and verify output, exit and cleanup
  independently. Demonstrate that a broken case fails.
- Check optimisations against a simple reference. Compare time and memory
  on identical workloads. Record revision, host, build, input and command.
- Run `just check` before committing. Format in place with `cargo fmt --all`,
  including CI and delegated work. `just all` adds Kani, Verus and mutations.
  Verify actual coverage. Report failures, skips, bounds and unrun checks.
- Delegate on the same model under these rules with explicit scope and
  acceptance cases. Require results and limits. The lead reviews integration
  and verifies affected release paths, including ordinary terminal access
  when sandboxing changes device selection.
- Share verification. Contributors run focused cases and the integrator
  runs shared checks once per candidate. Use suite timings to find repeated
  setup and waits. Keep speed comparisons in research and tests focused
  on distinct failures.

## Maintain the record

Run `just gaps` before picking up work and at handoff. Keep one progress
row per outcome. Record the smallest outstanding case and when to run it.
Move to Guard only with a linked regression at the caller. Reopen on
contrary evidence. See [handoff practice](CONTRIBUTING.md#keep-gaps-visible).

Keep one impersonal account per subject. Omit personal names from notes
and comments. Update usage, progress and contracts with the feature.
Replace stale plans in place. Record changed outcomes in the spec.
Append dated decisions with options, evidence, choice and reopening
criteria. Link superseded entries forward. Retain negative results.

Place drivers in `research/`, traces outside Git and evidence in the
matching [topic](docs/research.md#experiment-index). Link the question,
command, result and limits. Preserve [R13](docs/research/runtime.md#experiment-r13).
