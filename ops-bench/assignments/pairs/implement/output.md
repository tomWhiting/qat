# Example fix so q in help closes help

Implement

Restore the expected behaviour of the close keys in help.

Worker report · Independent acceptance pending

**Open** · S1, C1, C2, T1

## Context

**Fictional exhibit**

Example exhibit key table. Row 1 maps q in file view to quit. Row 2 maps q in help to quit. Row 3 maps Escape in help to nothing.

**Illustrative change record**

Rows 2 and 3 now close help. Row 1 is untouched. No terminal tests have run.

## Requirements

How did you fulfil this requirement?

### R1 · Met? Yes

> Change only the help rows.

Only rows 2 and 3 changed in the illustrative patch.

- *Supplied* · Change record — Row 1 stayed unchanged.

## Stories

How can the person in this story now accomplish what they set out to do?

### S1 · Met? No

> I can dismiss help and resume reading where I was.

The mapping changed, but I cannot attest to the viewport position.

- *Supplied* · Change record — The terminal behaviour has not been exercised.

## Criteria

How did you meet this criterion? Point to the result that demonstrates it.

### C1 · Met? No

> Pressing q in help returns to the file.

The change assigns the expected action. A keyboard run is still needed.

- *Supplied* · Change record, row 2 — The row maps q to closing help.

### C2 · Met? No

> Escape closes help without swallowing an arrow sequence.

The mapping alone cannot establish correct escape-sequence handling.

- *Supplied* · Change record, row 3 — Only the action is documented.

## Checks

What did you run, what did you expect, and what actually happened?

### T1 · Met? No

> Verify q still quits in file view.

I did not run the terminal check.

- *Supplied* · Change record — No tests ran.
