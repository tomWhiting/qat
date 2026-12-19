# The two-worker case

These are synthetic expected bytes, including the final newline. The number
in D and F is invented test data. Keep these files read-only during tests.
A–F label expected snapshots in one example. Use real object IDs when testing
a repository. Citations live in the event, so the Markdown stays as written.

| File | Origin | Meaning |
| --- | --- | --- |
| [A](A.md) | Parent | The original question. |
| [B](B.md) | A | The accepted revision produced with [authoring instructions](author.md). |
| [C](C.md) | B | The parent adds a requirement after dispatch. |
| [D](D.md) | B | The first worker finishes the measurement. |
| [E](E.md) | B | The second worker changes the same checklist line. |
| [F](F.md) | C with selected changes from D | Keep the requirement, tick and measurement. Leave the working note on D. |

1. The authoring child proposes B from A. The parent accepts B. Only this
   child receives `author.md`.
2. Assign both workers the first checklist line of B, bytes `[15, 44)`
   excluding the newline. They can read the rest of B. The parent edits B
   to C. Even a worker starting late must resolve the assigned version B.
3. Open D and E by reference. The parent's document still reads C. Adopt
   the tick and measurement from D to produce F. The working note stays on D.
4. Verify that F has one Git parent, the receiving tip (C in the diagram).
   The acceptance event cites D. Close any worker worktrees and advance
   the first worker's branch. The citation still opens the original D.
5. Preview E's competing edit to the same checklist line. Leave F and E
   intact until the reader chooses how to resolve it.

The [history checks](../history/tests/history.rs) verify the commit graph
and citations. The [terminal test](../../roost/tests/touchstone.py) requests
the second worker after C, still pinned to B. In that variant A and B
are distinct files. The first worker returns only the finding. The reader
checks the box in the editor and appends the finding to produce F. No
production task or template comes from this directory.
