# Working together on qat

The aim is to make a claim that another engineer can challenge, reproduce
and improve without needing the original conversation. Humans and agents
use the same evidence and the same [engineering checks](AGENTS.md).

## Start with a disagreement

The first regex implementation passed 54,250 comparisons after a fix.
A second comparison varied how repetitions nest and found 935 disagreements.
One attempted fix left eight. This small case explains why those eight
mattered.

```sh
cargo run --quiet -p lodestone-regex --example find -- '(?:(?:b|a??)*|a)*?b' aabb
```

The correct span is `0..4`. The earlier implementation returned `0..3`.
Both answers start in the same place. A test that asked only whether a
match existed would have passed. The order of retries after an empty
iteration changes which bytes a reader selects.

Read the [experiment](docs/research/search.md#experiment-r34), then the
[permanent test](lodestone/crates/lodestone-regex/tests/oracle.rs).
Try the same exercise in another project. Pick one observable result the
current test discards and find two implementations it cannot distinguish.

## Divide the work

For a [typed assignment](ops-bench/assignments/README.md), use
`assignments dispatch` from the intended checkout. Each headless run gets
a response schema fitted to its brief. Read the findings and inspect the
work before accepting it. A regular agent conversation is a separate route.

1. **Agree on the question.** Pick one [reader](SPEC.md) or
   [bench](ops-bench/NORTH_STAR.md#outcomes-under-review) outcome and
   check its [progress row](#keep-gaps-visible). State what the
   caller sees, the budget, and one answer that would rule out the design.
2. **Split by uncertainty.** One contributor owns the implementation.
   Another can build a reference independently, vary the input grammar,
   or exercise a real caller. Agree on file ownership and who integrates.
   Keep a single owner for a shared edit. Small changes can use the same
   steps with one contributor.
   For a review, name the revision, question and stopping point. Invite
   the reviewer to challenge the premise. Flag assumptions that would
   change the contract before building on them.
3. **Exchange the smallest failing case directly.** Include the revision,
   command, expected and observed results, and remaining uncertainty.
   Share synthetic inputs when the original data is private. A source
   reading, a model and a run against a real service establish different
   things. Say which one produced the result.
4. **Close the loop.** The integrator reproduces the failure, retains a
   regression test, and checks the combined change at the caller. Run
   `just check` before committing and `just release-pty` for terminal
   changes. Report what passed, failed, was skipped or remains untested.
   Return the decision and the evidence to the reviewer. A delivered
   message alone establishes neither agreement nor verification.

## Two strands, one integration point

The [two strands](ops-bench/NORTH_STAR.md#two-strands-of-one-project)
meet at a question. For example, the reader can measure a search while
the bench tests whether someone else can recover its limits from the record.

| Responsibility | What to hand back |
|---|---|
| Implementation · qat and Lodestone | Caller behaviour, an independent reference and the smallest failing input |
| Discovery · evidence and history | Which versions the claim uses, a contrary case and what replay can recover |
| Design · Ops Bench interactions | One path through the real interface, what survives interruption and the [capabilities](ops-bench/CAPABILITIES.md) affected |
| Integration | Resolve shared contracts, combine the changes and report checks on the resulting tree |

Assign only the roles the question needs. Give each contributor a base
revision, an owned file or section, a caller and a stopping point. A fork
shares the assumptions at pickup. Exchange later decisions explicitly.
For an independent check, agree on observable results and let the reviewer
derive the reference separately.

Hand a file back before another contributor edits it. Confirm who picked
it up, using the integrator as a relay when direct contact is unavailable.
Keep focused tests with the change. Coordinate quiet measurement windows
and run shared checks once after the relevant files are released.

Session ownership and checkout ownership are separate. Start another
worktree only when concurrent edits warrant isolation.

## Keep checkouts accountable

Use one checkout for disjoint edits with one integrator. Reserve files
before editing. If two changes need the same file, agree on a handoff or
isolate the changes. Check `git status -sb`, `git branch -vv` and
`git worktree list` at pickup and handoff.

When isolation pays for its setup, give each worktree a short-lived
branch and record the outcome, base revision, path and integration owner
in the handoff. Verify the integrated revision before removing a clean
worktree and its merged branch. Carry unresolved work or unexpected
edits forward explicitly. Never discard them to tidy the inventory.

## Keep gaps visible

Run `just gaps` at pickup and handoff. Review the affected outcome and
the quality rows. Before building on a feature, run any check whose
trigger has arrived. If it fails or cannot run, leave it open and say
which dependent claim is blocked. At release review, revisit every open
row, including those untouched by the last change.

Keep one row per outcome in [qat and Lodestone](docs/design.md#current-progress)
or [Ops Bench](ops-bench/README.md#current-progress). The
[capability index](ops-bench/CAPABILITIES.md) tracks individual requests
and availability. A working control can still have an open outcome.
Add an **Open** case as soon as a gap appears. Give the smallest
input, the expected observation and the next occasion to check it.
When several cases share a row, link their topic and keep every
unresolved case there. At handoff name who takes the next check.

Move to **Guard** once the affected caller passes all outstanding cases.
Link its regression test and keep a trigger for rerunning it. Record the
revision, command and bounds in the relevant experiment for measurements
or proofs. Reopen on a counterexample. A changed outcome needs an explicit
spec and ledger decision. `just gaps` checks progress IDs, evidence links,
table structure and [decision index](docs/decisions.md) coverage.
Reviewers judge the subject assignments and the scope of the evidence.

## Keep the project owner in the loop

Use an agreed channel for direct technical discussion. Contributors can
compare hypotheses and run reversible experiments within their remit
without waiting for a relay. At a decision or handoff, send the owner a
short summary of what changed, the evidence, the remaining risk and who
owns the next check. Link the durable record. Keep routine exchanges out
of the ledger.

Raise a conflict over product behaviour, permissions, private data or an
irreversible change before acting on it. Give the smallest example on
which the options differ and a recommendation. Continue independent work
while the affected decision is open.

## Learn from the handoff

Treat the way we collaborate as an experiment too. The [first trial](docs/research/collaboration.md#experiment-r36)
asks whether a fresh contributor can both reproduce a claim and challenge
it. Improving the instructions is useful only if it also preserves room for
independent judgement. A [second trial](docs/research/collaboration.md#experiment-r37)
asks when telling contributors about overlapping edits actually helps them
bring their work together.

### Reciprocal review

At a meaningful interface change, offer a reviewer from another project
one claim and a pinned revision. Choose someone who did not design the
change. Start with source only, up to ten active minutes. Ask for one
counterexample or a reason the guarantee holds, including assumptions.
Agree on audience before sharing. Use public or synthetic inputs for a
wider exchange. A private review stays with its agreed participants.

The receiving owner reproduces the case and checks whether existing tests
already catch it. If it adds coverage, keep the smallest regression and
report what failed in a deliberately broken copy. Return the result to the
reviewer. Record active and waiting time separately when known. Rotate
reviewers on the next suitable change. Skip a round if the question repeats
existing work. Never block integration on a courtesy review.

### Improve the handoff

At the next handoff, ask whether a contributor could reproduce the result
from the linked material alone. If they needed a missing flag, input,
assumption or decision, fix the command, fixture or contract where the
next person will look. Try the corrected instructions from a clean checkout.
If the same question keeps coming up, turn the answer into a test where
possible.

Keep a result in its [research topic](docs/research.md#experiment-index),
a consequential choice in the [decision ledger](docs/decisions.md), and
the next open case in [current progress](docs/design.md#current-progress).
Promote a [transferable lesson](docs/research.md#transferable-engineering-lessons)
when another project can tell where it applies and what would disprove it.
The [reader North Star](NORTH_STAR.md) and [Lodestar](lodestone/NORTH_STAR.md)
preserve the original design intent. The [Ops Bench proposal](ops-bench/NORTH_STAR.md)
explores how to connect these records without requiring another maintained copy.
