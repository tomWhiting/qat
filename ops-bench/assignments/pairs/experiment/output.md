# Example experiment on first search keystroke latency

Experiment

Compare the time to the first search result under both conditions.

Worker report · Independent acceptance pending

**Open** · C1, Q1

**Hypothesis** · The index keeps the first keystroke under 50 ms on a 10,000 line log.

## Context

**Fictional exhibit**

Example exhibit with fictional timings for a 10,000 line log. Index on gives 12 ms, 14 ms and 61 ms. Index off gives 48 ms, 47 ms and 52 ms.

**Comparison rule**

Use the same log and compare the median and worst latency.

## Criteria

How did you meet this criterion? Point to the result that demonstrates it.

### C1 · Met? No

> Every indexed run finishes in under 50 ms.

The third run exceeded the budget.

- *Supplied* · Exhibit, index on — Run three took 61 ms.

## Questions

What is your answer, and what supports it?

### Q1 · Answered? No

> What caused the slowest result?

The exhibit cannot distinguish the possible causes.

- *Supplied* · Exhibit — Only durations were supplied.

## Trials

What did the comparison with the control show, under what conditions and limits?

### T1 · Met? Yes

> Compare the median first-keystroke latency.

The index reduced the median from 48 ms to 14 ms.

- *Inferred* · Exhibit, six samples — Sorted middle samples were 48 and 14 ms.

### T2 · Met? Yes

> Compare the slowest runs.

The slowest indexed run was 9 ms slower.

- *Inferred* · Exhibit, maxima — Index on reached 61 ms and index off reached 52 ms.
