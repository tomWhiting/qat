# Terminal control assignment trial

The report compares the submitted tasks, fitted schemas, prompts and returned
objects. The replay follows a single assignment through those transformations.
Both are offline views of the original trial. Neither dispatches a worker.

Run from the repository root with Node.js and jq. Set `RUN_DIRECTORY` to the
private trial folder containing the original briefs and per-stage work and
review directories. Set `LYX_CRATE` to the Lyx source directory for the run.

```sh
views=ops-bench/assignments/trial/terminal-control
out=$(mktemp -d)
node "$views/build-report.mjs" "$RUN_DIRECTORY" "$out"
node "$views/make-walk.mjs" "$out" "$LYX_CRATE"
printf '%s\n' "$out/Assignment replay.html" "$out/Terminal assignments.html"
```

Use trusted local inputs only. The builders read the matching Lyx session
records and the installed assignment profile. Keep the generated pages private.
Source excerpts and profile files reflect the copies available at render time.
The reconstructed command is for inspection. The recorded prompt and tool
output come from the session.

## Review exported assignments

To review a different group of completed runs, supply the directory containing
their numbered handoff folders. No Lyx session, checkout of Lyx or provider
connection is needed. Each folder represents one run. The names in
`inspect.mjs` match the export, from `01 input.json` to `14 attempts.json`.
The renderer reads the item groups from the brief and joins each item ID to
its required property, recorded tool input and evidence within that run.

```sh
node ops-bench/assignments/trial/terminal-control/inspect.mjs "$HANDOFF" "$out/review.html"
```

A saved study JSON with the same list and optional session-specific annotations
can replace the directory argument. Editorial notes, model details and
independent observations appear only when supplied. The original terminal
trial builders above produce that trial's historical capture format.

Choose a question, requirement or story. Use **In prompt** to find its exact
position, **Full answer** to read the response and **Evidence** to inspect
the basis. **Handoff** shows whole-result matches in other tasks. These
matches do not establish that a recipient acted on the information.
Back restores the field and reading position. The elapsed time comes from
the launcher. A completed review can have findings and a successful tool
call can contain an unanswered item.
