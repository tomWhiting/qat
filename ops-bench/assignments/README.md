# Assignment pairs

The commissioner supplies the stories and success criteria. Every item gets its own required answer. The worker returns that answer through the harness. The host keeps the assignment identity and the independent acceptance record.

## Choose the work

Each row stands alone. Use only the stages that help answer the current question. The catalogue examples use fictional exhibits. Their evidence illustrates how to record observations.

Most work needs a stage from the first table and perhaps a general review. Add a situational review when its problem appears.

### Work stages

| Assignment | Use it to | Markdown | JSON schemas |
|---|---|---|---|
| [Research](pairs/research/task.json) | Investigate internal material, external sources or both | [Brief](pairs/research/input.md) · [Report](pairs/research/output.md) | [Input](pairs/research/input.schema.json) · [Output](pairs/research/output.schema.json) |
| [Experiment](pairs/experiment/task.json) | Compare a hypothesis against a control within a stated budget | [Brief](pairs/experiment/input.md) · [Report](pairs/experiment/output.md) | [Input](pairs/experiment/input.schema.json) · [Output](pairs/experiment/output.schema.json) |
| [Design](pairs/design/task.json) | Choose between alternatives and describe failure behaviour | [Brief](pairs/design/input.md) · [Report](pairs/design/output.md) | [Input](pairs/design/input.schema.json) · [Output](pairs/design/output.schema.json) |
| [Plan](pairs/plan/task.json) | Order bounded steps, dependencies, owners and handoffs | [Brief](pairs/plan/input.md) · [Report](pairs/plan/output.md) | [Input](pairs/plan/input.schema.json) · [Output](pairs/plan/output.schema.json) |
| [Implement](pairs/implement/task.json) | Deliver a change and demonstrate what fails without it | [Brief](pairs/implement/input.md) · [Report](pairs/implement/output.md) | [Input](pairs/implement/input.schema.json) · [Output](pairs/implement/output.schema.json) |

### General reviews

Use these on research, a design, a plan, an implementation or an earlier answer. Identify the exact target and supply its governing material.

| Assignment | Use it to | Markdown | JSON schemas |
|---|---|---|---|
| [Standards](pairs/review-standards/task.json) | Check applicable conventions, practices and permitted exceptions | [Brief](pairs/review-standards/input.md) · [Report](pairs/review-standards/output.md) | [Input](pairs/review-standards/input.schema.json) · [Output](pairs/review-standards/output.schema.json) |
| [Intent](pairs/review-intent/task.json) | Compare the work with original goals, stories and later corrections | [Brief](pairs/review-intent/input.md) · [Report](pairs/review-intent/output.md) | [Input](pairs/review-intent/input.schema.json) · [Output](pairs/review-intent/output.schema.json) |
| [Adversarial](pairs/review-adversarial/task.json) | Challenge a claim and seek the smallest counterexample | [Brief](pairs/review-adversarial/input.md) · [Report](pairs/review-adversarial/output.md) | [Input](pairs/review-adversarial/input.schema.json) · [Output](pairs/review-adversarial/output.schema.json) |
| [Perspective](pairs/review-perspective/task.json) | Walk a particular user’s journey and identify obstacles | [Brief](pairs/review-perspective/input.md) · [Report](pairs/review-perspective/output.md) | [Input](pairs/review-perspective/input.schema.json) · [Output](pairs/review-perspective/output.schema.json) |

### Situational reviews

Choose one when the target, the model or earlier runs show the problem it names. Each applies to the same targets as a general review.

| Assignment | Use it to | Markdown | JSON schemas |
|---|---|---|---|
| [Labels](pairs/review-labels/task.json) | Remove redundant labels while keeping essential cues and accessible names | [Brief](pairs/review-labels/input.md) · [Report](pairs/review-labels/output.md) | [Input](pairs/review-labels/input.schema.json) · [Output](pairs/review-labels/output.schema.json) |
| [Repetition](pairs/review-repetition/task.json) | Find duplicate instructions or actions and preserve useful repetition | [Brief](pairs/review-repetition/input.md) · [Report](pairs/review-repetition/output.md) | [Input](pairs/review-repetition/input.schema.json) · [Output](pairs/review-repetition/output.schema.json) |
| [Explanation](pairs/review-explanation/task.json) | Remove commentary that interrupts the task while retaining necessary guidance | [Brief](pairs/review-explanation/input.md) · [Report](pairs/review-explanation/output.md) | [Input](pairs/review-explanation/input.schema.json) · [Output](pairs/review-explanation/output.schema.json) |
| [Opinions](pairs/review-opinions/task.json) | Expose assumptions and hard-coded choices that lack authority | [Brief](pairs/review-opinions/input.md) · [Report](pairs/review-opinions/output.md) | [Input](pairs/review-opinions/input.schema.json) · [Output](pairs/review-opinions/output.schema.json) |

### Add specialist expertise

The 13 pairs above are the runnable assignments. No specialist profile is installed. To opt in, pick the existing kind in the last column, keep its kind fixed and add the expertise to its brief as context entries, standards or checks. Every row below is a proposed example.

| Expertise | Add it when | Proposed example | Existing kind |
|---|---|---|---|
| Domain | The work depends on a field's methods | *Example.* Audit whether formal proofs cover the shipped path | [Adversarial](pairs/review-adversarial/task.json) or [Standards](pairs/review-standards/task.json) |
| Domain | Tests or fixtures already exist | *Example.* Inventory existing tests and reuse fixtures before adding new ones | [Plan](pairs/plan/task.json) or [Implement](pairs/implement/task.json) |
| Project | A published API contract governs the change | *Example.* Check each changed call against the contract | [Standards](pairs/review-standards/task.json) |
| Project | Module boundaries constrain the change | *Example.* Confirm dependencies still point one way | [Design](pairs/design/task.json) or [Standards](pairs/review-standards/task.json) |
| Situation | A model or run shows a recurring failure | *Example.* Add Labels, Repetition, Explanation or Opinions for the observed problem only | The matching situational review |
| Personal | The owner authorises transcript excerpts | *Example.* Supply the excerpts as context entries and cite them as supplied evidence | [Intent](pairs/review-intent/task.json) or [Research](pairs/research/task.json) |

### Sign-off and trial

**[See the sign-off for these 13 pairs](acceptance/output.md)** · [Original assignment](acceptance/input.md) · [Result JSON](acceptance/result.json)

**[Live Opus review](trial/output.md)** · [Brief](trial/input.md) · [Raw response](trial/result.json). Opus reviewed all three labels and marked both criteria and the listener story unmet. The supplied exhibit and the owner's correction were separate context entries. This was a text review of the exhibit.

## Write a brief

Copy a task from the first column. Keep its fixed kind. Give the work a title. Add sources to the context array, one source and its content per entry. Use an empty array when no context is needed.

Include the lists that matter. Goals, requirements, stories, criteria and questions each take an array of objects with an ID and text. The stage can add a more specific list, such as standards or checks. Put one independently checkable obligation in each item. Give it a unique ID across the brief.

## What comes back

For each story or criterion, the worker answers **yes or no** and explains how they met it. A no leaves the item open and calls for a specific explanation. The evidence for that item identifies a reference, an observation and whether it was observed, supplied or inferred.

A question gets an answer and an indication of whether it was answered. Review prompts get an assessment and an indication of whether the review was performed. A finding stays with the item it concerns and records the location and issue. An empty notes array means there is nothing to add. The Markdown view hides empty lists.

The schema enforces the presence of every answer. The local validator additionally rejects duplicate IDs, empty briefs, blank text, yes answers without evidence and implementation checks passed solely on supplied or inferred evidence. A valid response can still describe unfinished work. A reviewer checks the claims against the cited material.

## Use the compiler

Run these from this directory with Python 3.10 or newer.

```sh
python3 pair.py input implement
python3 pair.py bind pairs/implement/task.json
python3 pair.py render pairs/implement/task.json
python3 pair.py check pairs/implement/task.json pairs/implement/result.json
python3 pair.py render pairs/implement/task.json pairs/implement/result.json
python3 pair.py attach pairs/implement/task.json pairs/implement/result.json
```

The template is [projection.py](projection.py). The JSON examples are editable. Rebuild the static schemas and Markdown with `python3 publish.py`.

## Dispatch

From the qat root, run a brief through Lyx and optionally hand the checked reply to a fresh reviewer. Choose a new output directory each time.

```sh
briefs=ops-bench/assignments/linked-reader
just dispatch "$briefs/plan.json" /tmp/reader-plan-01 --review "$briefs/review.json"
```

The [plan](linked-reader/plan.json) and [review](linked-reader/review.json) above ran through two live Claude sessions. The reviewer caught a gap in the proposed plan. A stored hash can detect a changed source, but reopening the old passage also needs access to its original bytes. The reviewer receives its own instructions plus the original task and complete validated reply. The runner binds a fresh schema at each stage. It stops on invalid output. Open items still reach the reviewer.

The local default is the installed `qat-assignment` profile. Use `--profile NAME`, `--reviewer NAME` or `--model MODEL` for another setup. The profile controls permissions and credentials. The local default allows unattended shell access. Use trusted briefs and profiles. Lyx receives prompts on the command line. Keep secrets out of them.

For work in another checkout, run `python3 -B /path/to/qat/ops-bench/assignments/dispatch.py TASK OUT` from that checkout. Both workers use that working directory. Use absolute paths in the brief when the reviewer needs a file from elsewhere.

Each stage under `work/` or `review/` records the brief, fitted schemas, Markdown views, validated JSON and a `run.json` receipt with session, revision and elapsed time. Exit zero means the replies validated. Read the open items and findings before accepting work. The runner does not apply review suggestions or dispatch repairs automatically.

Before each Lyx call the runner replaces that stage's `run.json` in one rename with the stage, the `--as` label, profile, working directory, requested model, UTC `attempted_at` and status `attempting`, then prints `STAGE LABEL PATH`. Run `lyx status LABEL` from another terminal to look up that run while the runner waits or after it fails. Do not dispatch again to find out. `attempting` means only that the runner asked Lyx for the run. It does not show that a worker picked it up. When the call returns, the same receipt keeps its label and becomes `validated` or `failed`. `failed` describes this runner's call. The Lyx run may still be going. The receipt never holds the prompt, schema, reply or error text.

### Embed the compiler

Bind again whenever the brief changes. Supply the generated schema object through the harness. The worker needs no write permission to reply. This example shows the host side with a Lyx dispatch callable supplied by the caller.

```python
import pair

task = pair.load("trial/task.json")
request = dict(profile="qat-assignment", label="review_footer",
               prompt=pair.dump(task), schema=pair.output_schema(task))
reply = dispatch(**request)
record = pair.attach(task, reply["result"])
```

Keep the request and its actual reply paired in the host. Store the run identifier alongside the record. The host derives an assignment revision from the canonical brief and attaches the kind. Identical briefs have the same revision across runs. The schema alone cannot detect a swapped reply with the same keys.

### When the caller loses a reply

In a five-brief trial, the synchronous tool reported a 300-second timeout while work continued. A queued call could time out before the worker even appeared. The time spent waiting for a tool reply is a poor measure of implementation time.

For long assignments prefer the CLI above, or request asynchronous delivery where the host supports it. Reserve each writer's paths under a unique label before submission. Record submission, observed pickup, completion, return validation and independent acceptance separately. An unknown status leaves the reservation in place until the original dispatch can be accounted for.

Before retrying, check the original run and any files it owns. Where authorised history is available, a completed run may contain a successful structured answer alongside an earlier rejected attempt. Match the original brief and session, require a unique successful answer and run the same host checks on it. Record the recovery separately from the original timeout. If the answer is ambiguous, leave it open. A work log or finished file alone cannot supply an agent's attestation.

## Checks

Run `python3 -m unittest discover` for the standard-library checks. The optional `python3 verify.py` uses the independent `jsonschema` package to check the examples and reject each omission in turn. The generated schemas are inline with no external references. The [footer trial](trial/output.schema.json) exercised one output schema through Lyx with Claude Opus. Every kind has local schema checks.
