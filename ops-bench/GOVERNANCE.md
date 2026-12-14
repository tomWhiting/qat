# Ops Bench · Project knowledge and governance

*14 December 2026 · Proposal for review*

[North Star](NORTH_STAR.md#let-documents-participate-directly) ·
[Model](MODEL.md#a-small-core) · [Feedback into practice](REVIEW.md#feedback-into-practice) ·
[First experiment](#first-experiment)

**Separate the accumulation of knowledge from the accumulation of
obligations.** A project should be able to remember more while asking
less of someone beginning a task.

Imagine one experiment needs a quiet machine. The team agrees to hold
browser runs until the timing finishes. A week later a contributor reads
a skill and postpones an unrelated browser test. Where did a temporary
agreement become a standing instruction? What else would change if we
corrected it?

## The spine of the project

**What should remain relatively stable as practice changes?**
Philosophy, values, principles and doctrine
are candidates. Their meanings, order and relationships are open.

Explore a holonic structure. A project has its own purpose and is also
part of a wider endeavour. A domain within that project can express the
same values in terms of its own goals and constraints. A convention
should lead back to the intent it serves. Following that intent forward
should reveal several legitimate ways of putting it into practice.

For example, protecting the credibility of evidence might motivate a
principle of comparable measurements. A team sharing a machine might
express it by reserving a quiet interval. A team with isolated machines
might meet the same principle without postponing anyone's work.

Where can a local interpretation differ? How should a project that
belongs to several domains reconcile competing principles? What evidence
would justify revisiting the spine itself?

The other safeguard is a habit of review. People and agent leads can
both notice a mismatch during ordinary work, explain it, invite feedback
and revise the guidance. Make space for deliberate reflection together
even when no automated check raises a concern.

## Three layers

| Layer | Question | Content |
|---|---|---|
| Historical knowledge | What happened and what was said? | Original documents, decisions, experiments, discussions, feedback and corrections, with their revisions and access conditions |
| Understanding | What does it mean here? | Relationships, scope, authority, evidence, conflicts, exceptions and unresolved interpretations |
| Working context | What does this task need now? | A guide, task list, skill, briefing, checklist, prompt or interactive view for a particular audience and revision |

In the proposed Haematite experiment, an old document could leave the
working directory while its exact contents remain recoverable. A reader
could retrieve it from the Chronicle, compare it with its successor or
recreate the guidance that applied on a particular day. Retention and
visibility still depend on the source's permissions.

## Maintain a convention once

Use the model's **item** for a convention that people need to refer to
independently. A **version** preserves its wording, intent, source,
scope, exceptions, status, supporting and contrary evidence, adopting
decision and conditions for reconsideration. A **basis** records the
versions, audience, selection rules and known gaps behind a particular
view. Leave ordinary prose intact until a passage needs its own identity.

| Example | What it represents |
|---|---|
| Preserve every redirected byte by default. | Requirement |
| Prefer small, independently testable libraries. | Principle |
| Run the shared checks before committing. | Procedure |
| Hold browser checks on this host during the timing run. | Conditional constraint |
| The probe lost time on nested records. | Observation |

An observation can prompt a hypothesis, an experiment and a decision.
Adoption is a distinct event. A summary, a repetition or a model's
inference provides no authority to turn an observation into a rule.

The same approved convention could supply a passage in `AGENTS.md`, an
agent skill, a review checklist and an experiment guide. A task list
could select the open work for the same scope. Each projection should
explain why a passage appears, where to challenge it and which version
it uses. Keep historical citations pinned when current guidance changes.

## Files, storage and authority

**The repository remains authoritative during the trial.** The current
[division of authority](NORTH_STAR.md#let-documents-participate-directly)
also leaves run evidence and private discussions with their origins.
Haematite is a candidate for storing and querying structured records.
Whether it should own any particular class of authored content is open.

Keep Markdown useful for reading and writing. Reconcile an edit against
the version the writer saw, show concurrent changes and return an accepted
edit to its owner. Rebuild affected projections together. Mark an older
view stale if that fails. A generated skill must never become independent
evidence for the rule that generated it.

Before moving authority for a subject, demonstrate export, restoration,
offline use and recovery after a lost index. Distinguish a disposable
index from the only retained copy of a document. A checkout must still
support reading, building and reproducing published work without a
running service. The experiment removes no files.

## Stewardship

Offer deliberate reviews in Ops Bench, targeted alerts on change and
domain stewards that periodically examine relationships a local check
cannot resolve. A finding should identify the affected work, cite the
specific versions and explain the uncertainty.

| Look for | A useful question |
|---|---|
| Contradiction | Can both instructions be followed in the same situation? |
| Duplication | Are several documents imposing the same obligation independently? |
| Obsolescence | Does the implementation or failure that prompted this still exist? |
| Scope drift | Did a precaution for one host, phase or task spread to unrelated work? |
| Unsupported authority | Who or what established this obligation? |
| Missing propagation | Which current skill still teaches a withdrawn instruction? |
| Excessive complexity | Does the cost of this procedure remain justified by its protection? |
| Lost knowledge | Which solution keeps being rediscovered without a durable account? |

Use deterministic checks for broken references, conflicting identities,
expired conditions and stale projections. Use agents to propose readings
of ambiguous prose or identify overlooked relationships. Preserve
disagreements and reasons for declining a suggestion. A reviewer can
consolidate, narrow, amend, retire, retain or adopt guidance.

The rule proliferation experiment in *The Political Economy of
Multi-Agent Governance* found that a dedicated reviewer sometimes added
more rules. Reducing the count also gave mixed evidence of better
performance. Give stewards room to recommend removing work or leaving
things alone. Treat a threshold crossing as an invitation to investigate.

## From a signal to a proposal

Match the depth of review to the consequences of a change. A possible
sequence follows. A useful finding can stop at any stage.

1. **Surface a resemblance.** A semantic embedding search can show an
   author similar passages as they write. Similar wording alone cannot
   establish that two rules conflict or that one replaces another.
2. **Investigate in the background.** A domain steward checks the source,
   intent, scope, history and exceptions. It can dismiss a false match,
   flag a possible problem or suggest an amendment with evidence.
3. **Seek independent readings.** Invite relevant people and agents with
   different amounts of context. A newcomer can test what the guidance
   actually communicates. A maintainer can explain why it exists. Someone
   affected by it can describe its consequences. Collect their readings
   independently before comparing them.
4. **Deliberate and decide.** For a consequential proposal, bring the
   affected participants together to seek consensus. Preserve dissent,
   the reasons for the decision and what would reopen it. How to weigh
   evidence, experience, responsibility and affected interests remains
   an open design question.

Changes to a document, decision or dependency can trigger a focused
review. A periodic review can catch guidance whose surroundings have
changed while the text stayed still. Compare the benefit of each with
the attention it demands.

Give specialists a constructive role too. They can connect observations,
exceptions and successful practices across domains, then propose a new
practice or an experiment that neither group would have identified
alone. These proposals can feed regular reflection and feedback sessions
today. A future learning model could help find further connections.

## Measure the burden on a task

Ask how much context a contributor must absorb before useful work begins.
Count applicable obligations, administrative time, duplicate checks,
approval and coordination delays, exceptions, overrides and repeated
confusion. Look for evidence of failures prevented and protections lost.
Record uncertainty when the counterfactual cannot be observed. A rare
but consequential protection can still justify its cost.

In the Atlas, select a region such as verification. Switch perspectives
between authority, applicability, evidence, cost, history and health.
Keep the selected convention in focus. Preview a retirement to see which
guides, skills, workflows and safeguards would change. Follow the
original incident in the Chronicle. Use a walkthrough to annotate the
affected passages, question a consequence and record a ruling.

## Practice improvement

Follow practice through observation, evidence, reflection, a proposed
change, review and adoption, then observe the resulting practice again.
Use recorded events to establish what applied and what happened. A
learning system can suggest comparisons between situations and practices.
Keep individual performance rankings out of the model.

For example, did independent reproduction before seeing an explanation
help reviewers find different failures? Did an architectural change
remove the reason for a verification step? These are hypotheses. Replay
can reveal what a different rule would have selected from available
evidence. Establishing how people or agents would have acted under it
requires a separate test.

## First experiment

1. Pin a small corpus in this project. Include `AGENTS.md`, the North
   Stars, the design skill and references, the decision ledger, progress
   and capability registers, and permitted coordination examples. Use
   synthetic examples where originals are private.
2. Preserve the original wording and provenance. Extract independently
   addressable obligations and relationships. Compare a Haematite view
   with a simple rebuild from the pinned files.
3. Generate a task briefing, a skill and a checklist beside the existing
   documents. Check for omitted safeguards, changed meaning, excess
   instructions and information the audience should never see.
4. Replay the quiet-machine example before, during and after the run.
   The hold should apply only to relevant work while the run is active.
   Keep its original evidence available afterwards. Deliberately leave
   the broader instruction in one skill and check that review finds it.
5. Ask independent stewards to find contradictions, stale guidance,
   unnecessary restrictions and useful knowledge missing from the views.
   Compare their evidence before sharing conclusions.
6. Compare time to useful work, effort spent on upkeep and mistakes
   against the existing workflow. Record regressions and inconclusive
   results. Decide separately for each subject whether changing its
   source of authority is justified.
