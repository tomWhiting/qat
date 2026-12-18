# The two-worker case

These are synthetic expected bytes, including the final newline. The number
in D and F is invented test data. Keep these files read-only during tests.
A–F are fixture labels. Use real object IDs when testing a repository.

| File | Origin | Meaning |
| --- | --- | --- |
| [A](A.md) | Parent | The original question. |
| [B](B.md) | A | The accepted revision produced with [authoring instructions](author.md). |
| [C](C.md) | B | The parent adds a requirement after dispatch. |
| [D](D.md) | B | The first worker finishes the measurement. |
| [E](E.md) | B | The second worker changes the same checklist line. |
| [F](F.md) | C with selected changes from D | Keep the requirement, tick and measurement. Leave the working note on D. |

Both workers start with the first checklist line of B, bytes `[15, 44)`
excluding the newline. They may read B. Neither receives the authoring
instructions. D and E conflict on the same line. Trying to incorporate E
into F must preserve both versions until the conflict is resolved.

The integration test currently exercises references and result correlation.
The implementation must produce F independently and compare it with this
fixture. Reading F as an input to the operation would invalidate the test.
