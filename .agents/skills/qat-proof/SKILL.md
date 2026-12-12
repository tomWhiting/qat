---
name: qat-proof
description: Add or audit qat Kani or Verus proofs, investigate a surviving mutation, or check whether a verification claim covers the shipped Rust path.
---

# Establish what the check proves

Name the property, production entry point and smallest counterexample.
Check the [recipes](../../../justfile) and [prior proof scope](../../../docs/research/interactive.md#verification-scope)
before comparing totals.

- For Kani, match `just kani` output to the intended harnesses. Inspect
  assumptions, unwind bounds, target widths and excluded intrinsic paths.
- For Verus, pair `just verus` with `just verified`. Confirm the intended
  function and each relied-on implementation. A listed trait declaration
  alone can leave an implementation unchecked. Compare cfg branches,
  method resolution under prelude imports and inferred types with the
  shipping build. On crate moves check the dependency build, imports and
  report filter together.
- For a surviving mutant, distinguish a changed answer, extra work and
  loss of progress. Replay the change in an isolated copy and show the
  regression test rejects it. Check [exclusions](../../../.cargo/mutants.toml).
  Keep safety, termination and performance claims separate.

Report exactly which checks ran, their bounds and the remaining public
behaviour that requires execution.
