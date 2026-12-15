# Example fix so q in help closes help

Implement

Restore the expected behaviour of the close keys in help.

## Context

**Fictional exhibit**

Example exhibit key table. Row 1 maps q in file view to quit. Row 2 maps q in help to quit. Row 3 maps Escape in help to nothing.

**Illustrative change record**

Rows 2 and 3 now close help. Row 1 is untouched. No terminal tests have run.

## Requirements

How did you fulfil this requirement?

### R1

> Change only the help rows.

## Stories

How can the person in this story now accomplish what they set out to do?

### S1

> I can dismiss help and resume reading where I was.

## Criteria

How did you meet this criterion? Point to the result that demonstrates it.

### C1

> Pressing q in help returns to the file.

### C2

> Escape closes help without swallowing an arrow sequence.

## Checks

What did you run, what did you expect, and what actually happened?

### T1

> Verify q still quits in file view.
