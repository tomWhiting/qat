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
