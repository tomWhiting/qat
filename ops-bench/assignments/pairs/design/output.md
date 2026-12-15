# Example design for opening help inside the reader

Design

Design a help view that preserves the reader’s place.

Worker report · Independent acceptance pending

## Context

**Fictional exhibit**

Example exhibit. Pressing ? today replaces the file view with help. Pressing q in help quits the reader and loses the scroll position.

**Required behaviour**

Opening help must preserve the visible file position. Keep the file read-only.

## Stories

How can the person in this story now accomplish what they set out to do?

### S1 · Met? Yes

> A reader can check a shortcut and return to the same line.

The proposed overlay leaves the underlying viewport intact.

- *Inferred* · Proposed overlay — Closing it reveals the original viewport.

**Note** · Design reasoning only. Interaction is untested.

## Criteria

How did you meet this criterion? Point to the result that demonstrates it.

### C1 · Met? Yes

> The design includes a way to close help without quitting.

Route q and Escape to closing help while it is visible.

- *Inferred* · Design answer D1 — The close keys affect the topmost layer only.

## Design questions

What design do you propose here, and what trade-off led you to it?

### D1 · Answered? Yes

> How should help open and close?

Open an overlay with ?. Close it with q or Escape. It covers some content but keeps the viewport in place.

- *Supplied* · Required behaviour — The user must return to the previous line.

### D2 · Answered? Yes

> What if a resize makes the overlay too wide?

Use a full-screen help view until the overlay fits again. Keep the same underlying viewport.

- *Inferred* · Required behaviour — The source position must survive a change in presentation.
