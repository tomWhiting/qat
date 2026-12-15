# Example research on clipboard copy across terminals

Research

Identify which terminals can copy a selection and under what conditions.

Worker report · Independent acceptance pending

**Open** · Q2

**Direction** · mixed

## Context

**Fictional internal help, line 4**

Press y to copy the current line.

**Fictional terminal A manual**

OSC 52 writes are accepted up to 74 kB.

**Fictional terminal B manual**

OSC 52 writes are ignored unless allow-clipboard is on.

## Goals

How did you achieve this goal?

### G1 · Met? Yes

> Identify when the copy command might fail.

The terminals impose different conditions on clipboard writes.

- *Supplied* · Manuals A and B — One describes a size limit and one specifies a setting.

## Requirements

How did you fulfil this requirement?

### R1 · Met? Yes

> Use the supplied terminal notes only.

I compared the two manual excerpts.

- *Supplied* · Manuals A and B — The excerpts are included in the brief.

## Questions

What did you find? Cite the sources and separate observation from inference.

### Q1 · Answered? Yes

> Does terminal A promise to accept a 90 kB line?

No. The documented range ends at 74 kB.

- *Supplied* · Manual A — The excerpt caps writes at 74 kB.

### Q2 · Answered? No

> Does terminal B enable writes by default?

The excerpt does not identify the default.

- *Supplied* · Manual B — It describes what happens when the setting is off.

**Note** · Check the versioned settings reference.
