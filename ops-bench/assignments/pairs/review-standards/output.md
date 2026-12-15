# Example standards review of a status line design note

Review standards

Compare the proposed status line against the supplied conventions.

Worker report · Independent acceptance pending

**Findings** · V1, V2

**Target** · The status line design note in the exhibit.

## Context

**Fictional exhibit**

Example exhibit design note. The status line shows file name, mode and line number. Errors appear in red only. Long file names are cut from the left.

**Applicability**

The target is a design note, not code. All three standards apply to designs as well as code. Each standard is judged on its own.

**Example standards**

Never signal by colour alone. Fit 80 columns. Keep the end of long names visible.

## Standards

Where does the target meet or breach this standard? Explain applicability.

### V1 · Reviewed? Yes

> Check whether the note signals any state by colour alone.

Red is the only error signal named. No word, symbol or position change goes with it.

**Finding** · Exhibit design note, second sentence — Pair the red with a text marker such as the word error.

- *Supplied* · Exhibit design note, second sentence — Errors appear in red only.

### V2 · Reviewed? Yes

> Check whether the status line fits within 80 columns.

The note lists three fields but gives no width or column budget. This is missing evidence, not a proven overflow.

**Finding** · Exhibit design note — State the column budget and which field shrinks first at 80 columns.

- *Supplied* · Exhibit design note, first sentence — The status line shows file name, mode and line number.

### V3 · Reviewed? Yes

> Check whether the end of a long file name stays visible.

Cutting from the left keeps the end of the name in view.

- *Supplied* · Exhibit design note, fourth sentence — Long file names are cut from the left.
