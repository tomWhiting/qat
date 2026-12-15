# Example intent review of a reopen position plan

Review intent

Trace the proposal to the request and identify unsupported additions.

Worker report · Independent acceptance pending

**Findings** · V2, V3, V4, V5, V6

**Target** · The three step plan in the exhibit.

## Context

**Fictional exhibit**

Example exhibit. Request says reopen a file at the line where I left it. Plan step 1 adds named bookmarks. Plan step 2 adds a bookmark list screen. Plan step 3 saves the last line on quit.

## Intentions

How does the target satisfy the original intent and the latest corrections?

### V1 · Reviewed? Yes

> Trace plan step 3 to the request.

Saving the last line on quit is what reopening at that line needs.

- *Supplied* · Exhibit plan step 3 — Plan step 3 saves the last line on quit.

### V2 · Reviewed? Yes

> Trace plan step 1 to the request.

The request names one remembered line. Named bookmarks add a feature nobody asked for.

**Finding** · Exhibit plan step 1 — Drop the step or move it to a separate request.

- *Supplied* · Exhibit plan step 1 — Plan step 1 adds named bookmarks.

### V3 · Reviewed? Yes

> Trace plan step 2 to the request.

A list screen only serves bookmarks. The request does not need it.

**Finding** · Exhibit plan step 2 — Drop the step with step 1.

- *Supplied* · Exhibit plan step 2 — Plan step 2 adds a bookmark list screen.

### V4 · Reviewed? Yes

> Check where the requested behaviour sits in the plan order.

The only serving step comes after two extra steps. Work on extras could delay or crowd out the request.

**Finding** · Exhibit plan — Make the save on quit step the first step.

- *Supplied* · Exhibit plan order — Plan step 3 saves the last line on quit.

### V5 · Reviewed? Yes

> Check how the plan handles a file now shorter than the saved line.

No step says what happens when the saved line no longer exists.

**Finding** · Exhibit plan step 3 — Add the rule for a saved line past the end of the file.

- *Supplied* · Exhibit plan steps 1 to 3 — Plan step 3 saves the last line on quit.

### V6 · Reviewed? Yes

> Check how the plan handles a file replaced since the last visit.

The plan keys only on a line number. It does not say whether a replaced file reuses that line.

**Finding** · Exhibit plan step 3 — State whether a replaced file reopens at the saved line or at the top.

- *Supplied* · Exhibit plan steps 1 to 3 — Plan step 3 saves the last line on quit.
