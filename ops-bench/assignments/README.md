# Assignment pairs

Give each goal, story, question or check an ID. `assignments dispatch` turns those IDs into required response keys for one headless Lyx call. The harness enforces the schema. The lead can follow each claim to its evidence and decide what to accept.

## Use the Nix library

The [catalogue](catalogue.nix) holds the questions. [The library](default.nix) generates both contracts and a Lyx request from a brief. Use it directly from Nix with no installation, build or external packages.

```nix
let
  pairs = import ./ops-bench/assignments {};
in (pairs.fromFile ./plan.nix).request
```

Keep the brief in Nix beside its source material. For older JSON or Nix briefs, add a nonempty `description` field. With an in-memory Nix attribute set use `(pairs.bind brief).request`. Import only trusted Nix files. For example, a project can keep its original requirements in a shared file and refer to them directly in `plan.nix`.

```nix
{
  kind = "plan";
  title = "Resume a saved item after restart";
  description = "Plan recovery using the original receipt.";
  context = [{ source = "Caller"; content = builtins.readFile ./requirements.md; }];
  stories = [{ id = "S1"; text = "I can recover my saved item after both processes exit."; }];
  milestones = [{ id = "M1"; text = "Specify what must be durable before reporting success."; }];
}
```

Use `assignments request plan.nix` for a native Lyx request or `assignments dispatch plan.nix run-01` to run it from the terminal. A host that already calls Lyx can import the library alone, with no Bash or jq adapter.

Pass the resulting `profile`, `prompt` and `schema` to native headless Lyx dispatch. Keep the schema in the call. Lyx profiles already own the harness, model, working defaults and tools. Lyx supplies the session and result. A lead inspects the actual work.

### Why the definitions are editable

The compiled catalogue made a team rebuild and redistribute a program to change a question. The people doing the work can now change their own questions and compare the next result. The command keeps the actual `request.json` with each run so a later change to a shared definition leaves the original prompt and schema available. The same brief can have different instructions in different projects.

## Change a question or add a kind

Keep the project’s changes beside its briefs in version control. Share that file and the chosen qat revision. Edit the file and the next evaluation uses it. [A complete example](example-config.nix) adds a specialist and changes the existing plan instructions.

```nix
{
  extend = { review, base, ... }: {
    review-api = review "endpoints" "Which caller would break with this change?";
    plan = base.plan // { instructions = "Name the first change the caller can try."; };
  };
}
```

Import with `import ./ops-bench/assignments (import ./team.nix)`, or point `ASSIGNMENTS_CONFIG` at the file. Use `work`, `question` or `review` to select the answer form. A kind can set its own `profile`, `instructions` and `example`. Use the same project configuration to render its reports. A top-level `profile` changes the project default.

## Use the command

From the qat checkout, `just assignments list` works immediately. For use across projects, put `~/.local/bin` on PATH and run `just install-assignments`. This links the command to this checkout and replaces the previous Go command. Keep the checkout in place. Alternatively copy the whole `ops-bench/assignments` directory at a chosen Git revision and put it on PATH. A single executable no longer carries the definitions.

The command uses Bash, `realpath`, `nix-instantiate` and `jq`. Dispatch needs Lyx and a signed-in native structured-output harness. Reuse an existing Lyx profile with `--profile NAME` or use `assignments setup` once for the bundled [Claude Code profile](profile.nix). Setup respects `LYX_HOME`, takes an optional absolute `CLAUDE_CONFIG_DIR` and refuses to replace a profile. Use `--model MODEL` to override the model or `--reviewer NAME` for a separate review profile.

## Run from the intended working directory

```sh
assignments list
assignments example plan > plan.json
assignments example review-intent > review.json
# Replace the example material with your own brief and review questions.
assignments dispatch plan.json run-01 --review review.json
```

Use a new output directory for each run. Omit `--review` for one run. The optional reviewer gets the original brief and complete worker response as an additional exhibit, with its own questions, fitted schema and session. Both calls use the invoking directory. Use trusted briefs and profiles. Prompts and schemas pass as process arguments. Keep sensitive material out of them.

From the qat checkout, `just dispatch TASK OUT` runs the same command. For a worked case see the [linked reader plan](linked-reader/plan.json) and [independent review](linked-reader/review.json). The earlier reviewer found that recognising a changed document by its hash still leaves the reader needing the original bytes.

For a Claude Code worker that needs tools, `assignments dispatch TASK OUT --auto` requests Claude’s automatic permission review for that worker only. A follow-up reviewer keeps its own profile settings. No persistent permissions change. A tool can still be refused. Without the flag the profile’s normal settings apply, so a permission prompt can leave headless work waiting.

Only use native structured output for typed work. Before starting either stage the CLI reads the harness of each selected local Nix profile. It supports simple profiles declaring `claude-code` or `codex` and stops on an unknown or prompt-only harness. Each call uses `lyx dispatch --headless --schema`. A conversation or a worker-authored reply file cannot substitute for that call.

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

The 13 pairs above are the shared starting points. To opt in, pick the existing kind in the last column, keep its kind fixed and add the expertise to its brief as context entries, standards or checks. Every row below is a proposed example.

| Expertise | Add it when | Proposed example | Existing kind |
|---|---|---|---|
| Domain | The work depends on a field's methods | *Example.* Audit whether formal proofs cover the shipped path | [Adversarial](pairs/review-adversarial/task.json) or [Standards](pairs/review-standards/task.json) |
| Domain | Tests or fixtures already exist | *Example.* Inventory existing tests and reuse fixtures before adding new ones | [Plan](pairs/plan/task.json) or [Implement](pairs/implement/task.json) |
| Project | A published API contract governs the change | *Example.* Check each changed call against the contract | [Standards](pairs/review-standards/task.json) |
| Project | Module boundaries constrain the change | *Example.* Confirm dependencies still point one way | [Design](pairs/design/task.json) or [Standards](pairs/review-standards/task.json) |
| Situation | A model or run shows a recurring failure | *Example.* Add Labels, Repetition, Explanation or Opinions for the observed problem only | The matching situational review |
| Personal | The owner authorises transcript excerpts | *Example.* Supply the excerpts as context entries and cite them as supplied evidence | [Intent](pairs/review-intent/task.json) or [Research](pairs/research/task.json) |

## Write a brief

Supply a title, a dedicated `description` of the work, a fixed kind and an array of context entries, each with `source` and `content`. An empty context is `[]`. Use the relevant lists from the example, with one independently answerable obligation per `{id, text}`. IDs begin with a letter and may contain letters, digits, underscores and hyphens. Keep them unique across the brief. An empty assignment, duplicate keys and unsupported fields stop the run before submission.

```sh
assignments input implement
assignments bind plan.json
assignments render plan.json
assignments render run-01/work/task.json run-01/work/result.json
```

Binding generates an inline output schema for the actual brief. No hand-written response keys or external references are needed. To use a host's native headless Lyx dispatch tool, `assignments request TASK` prints its `profile`, `prompt` and `schema` arguments. Pass the schema as the dispatch argument with a native structured-output profile. The host keeps the brief, label and session together.

## Read the result

Each item has an answer, evidence and room for notes. A story or criterion asks whether it was met and how. A question asks whether it was answered and what the answer is. A review asks whether the examination took place and records any findings on the same item. A completed review can identify a failed design.

Each evidence list requires at least one entry giving the reference, observation and basis. Use `observed`, `supplied` or `inferred`. For missing evidence use `none supplied` as both basis and reference and explain the gap. An unperformed check stays open.

Under `work/` and optional `review/`, read `input.md` and `output.md`. The task, both fitted schemas and raw `result.json` stay alongside them. The host attaches the kind and a SHA-256 revision of the brief. The [renderer](render.nix) presents the answer without revalidating it or deciding whether the work is good. The lead checks the cited work against the caller's outcome.

## Find a run

The CLI prints the label and receipt path before each call. `run.json` records the profile, requested model, directory, start time and status. `attempting` means the runner is making the call. Check `lyx status LABEL` for pickup. `returned` means Lyx supplied a result and session. The receipt lists open items and counts findings separately. `failed` means the call or saving the reply failed. The worker may still be active. The CLI never resubmits automatically.

A prior synchronous tool call timed out after 300 seconds while its worker continued. For long jobs use the CLI or a host supporting asynchronous delivery. Check the original label and session before reassigning a writer's paths. The runner cannot infer completion from a finished file. Raw Lyx output and diagnostics stay in the private run directory.

## Maintenance

Run `just check-assignments` at the repository root. The tests cover generated schemas and Markdown examples, headless arguments, review handoff and failure receipts. [The install test](smoke.sh) exercises a copied package on PATH with a fresh home and a project-specific review kind. Process tests use a substitute for Lyx. For a live check run the linked reader pair with Lyx and inspect the two sessions and cited work.

The [original sign-off](acceptance/output.md) and [footer trial](trial/output.md) describe the earlier implementation. Their files are preserved as historical evidence.
