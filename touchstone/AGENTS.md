# Working on Touchstone

Read the [parent rules](../AGENTS.md), [spec](SPEC.md), [example](fixtures/README.md)
and your [assignment](README.md#hand-out-the-work). The discussion preserves
earlier alternatives. Use the spec for current behaviour. If an example
contradicts the intended outcome, show the smallest counterexample.

## Conventions

- Begin with the behaviour a person can verify. Ordinary Markdown must remain
  useful in an editor and the shell. Avoid compulsory templates, an extra
  document model and names that assume the purpose of a conversation.
- A source belongs to one repository. Use full immutable revision IDs at
  the storage boundary, relative paths and half-open UTF-8 byte ranges.
  A–F are test labels only. Reject unsafe paths, ambiguous references and
  invalid selections. The shared values are inputs to check, never authority.
- Keep source, assignment and provider call identities distinct. One ID
  survives a redelivered report. A deliberate retry gets a new ID linked to
  its predecessor. Reading a file, link or event cannot dispatch work.
- Own only the files in your brief. Inspect status and existing edits first.
  Leave other contributors' changes intact. The integrator owns shared types,
  fixtures, progress, manifests outside your area, lockfiles and the dependency
  allowlist. For a needed shared change send a failing case and the smallest
  proposed interface. Continue locally against the fixture meanwhile.
- Rust 2024, standard library and reviewed local crates only for Touchstone.
  Follow the workspace lints and heap rules. Keep retained data and queues
  bounded. No provider I/O, repository scans or process waits on a render
  path. Each external checkout keeps its own build conventions.
- Use the checkout's default build directories. No temporary directories
  outside the checkout or build path overrides. Put disposable test repos
  under the workspace's ignored target directory, isolate concurrent runs
  and clean up only your own files. Never test against live histories.
- Use offline fixtures. Coordinate live inference, extra agents and load
  tests with the user first. Leave installed binaries and hosts alone.
  The person handing out the briefs coordinates launch and usage.
- Exercise the public caller and its failure path. Run focused checks as
  you work. The integrator runs the combined checks once per candidate.
  Follow the parent pre-commit rules. Report the command, actual result,
  any untested boundary and where to find the smallest reproduction.
