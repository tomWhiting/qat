---
name: qat-experiment
description: Design, run or record a qat performance comparison or algorithm experiment. Use for benchmark claims, competing designs and negative results.
---

# Compare one observable result

Start in the [research index](../../../docs/research.md). Pick the closest
experiment and its rejection case. Define the first useful result and the
fully settled result separately. For example, time `G` to settled rows
and `n` to an independently verified rank.

- Keep distinct release binaries outside the tree before rebuilding. Record
  revisions, dirty changes, digests, build flags, machine, workload and cache
  conditions. Alternate order. Report variability and competing load.
- On macOS use `research/runtime.py` for [R13](../../../docs/research/runtime.md#experiment-r13),
  `interactive.py` for search and jumps, `tables.py` for cell moves or
  `records.py` for JSONL. Read that driver's invocation and platform assumptions.
  Compare like actions with matching terminal geometry and byte budgets.
- Assert output and cancellation before timing. Include owner and renderer
  CPU. Separate sampled footprint, peak memory, allocations and terminal bytes.
  A faster kernel still needs a caller comparison.
- Put reproducible drivers in `research/`. Keep traces and private inputs
  outside Git. Add the finding to its topic and link it from the index.
  Keep R13 fixed. Record the losing case and what would reopen the decision.
  Promote a lesson only when its transfer conditions are clear.
