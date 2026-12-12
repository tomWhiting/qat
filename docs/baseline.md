# Original kat baseline · 2026-12-12

This record describes the starting fixture. See [R13](research/runtime.md#experiment-r13)
for the native pager's CPU and memory baseline.

The starting implementation is a single Rust 2024 binary, `kat` 0.1.0.
Nine source files, 4,141 lines, no production dependencies. The checkout has
no Git commit at this point. Locations below refer to the [original source
fixture](../research/fixtures/kat-0.1.0.tar.gz). Extract it into a fresh
directory before running the fingerprint command. The archive contains
only the listed inputs. Retire it if this fingerprint becomes available
from a permanent revision.

```sh
LC_ALL=C shasum -a 256 Cargo.toml Cargo.lock rust-toolchain.toml clippy.toml justfile .cargo/config.toml .cargo/mutants.toml src/*.rs | shasum -a 256
# 29578b2f07dddf4afa4c495286aa49141486aa08c24f0146fdb901bf1efb86a9
```

## What runs

| Path | Behaviour | Source |
|---|---|---|
| Arguments | Two walks over OS arguments. Short clusters, attached or separate values, `--`, explicit language and colour. No files or `-` selects stdin. | `args.rs` 102–189, `main.rs` 68–119, 198–225 |
| Output choice | Auto depends on stdout being a terminal, nonempty `NO_COLOR` being absent and `TERM` differing from `dumb`. Forced colour bypasses those tests. Plain wins for documents. Language listing independently selects auto. | `main.rs` 143–195 |
| Copy | No colour goes straight to `io::copy`. Coloured output probes one successful read up to 16 KiB, prints multi-file headers on a terminal and checks for NUL. | `main.rs` 253–289, `out.rs` 127–131 |
| Recognition | Explicit choice, exact filename, extension, shebang, plain fallback. 21 entries including plain and Markdown. JSON, JSONC and JSONL share a lexer. There is no record parser. | `lang.rs` 671–687, 952–1016 |
| Rendering | Lines feed a stateful highlighter or Markdown renderer. Both write styles directly to buffered output. Markdown can hide markers. Terminal support measures width only. | `lines.rs` 28–76, `highlight.rs` 13–45, `markdown.rs` 11–106, `term.rs` 7–54 |
| Errors | Usage exits 2. Input failures are reported and processing continues with failure status 1. Broken pipe stops output quietly without clearing an earlier failure. | `main.rs` 137–141, 203–233 |

The coloured rendering path declares three 16 KiB arrays for input, carry and
output. Their combined payload is 48 KiB. That is neither a stack measurement
nor a bound on process memory. There is no session, retained document,
interactive keyboard path, pager, search engine or central configuration loader.

## Executed observations

Built the unchanged binary with `cargo build --offline --locked --jobs 1`
using a temporary target, rustc 1.100.1, aarch64-apple-darwin, debug profile.
These are process probes, separate from the existing tests. No timing claims.

- Redirected stdout preserved 33,034 bytes in order. Inputs were 129 copies
  of bytes 0 through 255, `-` carrying `STDIN`, then `# Hi\n`. Both default
  and `--plain --color=always` exited 0. Inserting a missing file preserved
  the same bytes and exited 1. An unknown flag exited 2 with empty stdout.
  Forced colour alone added SGR to redirected Rust.
- For the next cases use regular files, `--color=always -l rust` or `-l md`,
  and `COLORTERM=truecolor`. Inspect SGR spans as well as stripped text.

| Input | Observed | Cause and regression requirement |
|---|---|---|
| Rust `//` + 16,382 copies of `x` + `fn f() {}\n` | `fn` received keyword styling inside a comment. | `lines.rs:65–72` emits a full carry as a line. `highlight.rs:191–198` ends the comment at the fragment boundary. Only physical line ends may do that. |
| Markdown 16,384 copies of `x` + `# Title\n` | The renderer hid `# ` as if a new heading had started. | `markdown.rs:38–101` assumes a fresh line. Compare against 16,383 copies followed by a real LF and the same heading. Only the latter should hide the marker. |
| Rust `let x=/*secret*/1;` | `=/*` became one operator. Adding a space after `=` restored comment styling. | `highlight.rs:51–68,261–264` consumes comment openers within operator runs. Test token class, since text round-trips in both cases. |
| Rust `/*` repeated N times, `*/` repeated N−1 times, then ` fn x() {} */\n` | At N=255 the function stayed inside the comment. At N=256 it became code. | `highlight.rs:469–498` saturates depth at 255. Preserve depth or signal a limit before misclassification. |

### Read partition changes terminal output

Ran the executable with a pipe for stdin and a raw pseudo-terminal for stdout,
`TERM=xterm-256color`, `COLORTERM=truecolor` and empty `NO_COLOR`. For split
inputs the parent kept a read descriptor and waited for `FIONREAD` to reach
zero after writing the first piece before sending the rest. No sleep was used.

| Bytes | One write | Split |
|---|---|---|
| `A\0B` | Binary notice | After `A`, all three original bytes reached the terminal |
| `#!/usr/bin/python3\nprint(1)\n` | Highlighted | After `#!`, plain bytes |

All four exited 0. With `NO_COLOR=1`, even unsplit `A\0B` passed through.
With `TERM=dumb`, forced language alone did not enable styling. This tests
stdout detection only. It does not exercise interactive terminal ownership.
The root is `main.rs:259–282`, where colour controls
whether probing happens and one read determines how much evidence is used.

## Additional findings from inspection

- `out.rs:41–76` can hold a complete highlighted line while
  a producer stalls. Input controls also travel through the same writer as
  generated control sequences. Include filenames and diagnostics in display tests.
- `markdown.rs:298–329` scans each remaining suffix
  for a closing bracket on input made entirely of opening brackets.
  For 16,384 opens that is 134,225,920 candidate byte positions.
  `term.rs:11–20` also accepts an arbitrary positive `COLUMNS` for rule repetition.
  Bound work independently of memory.
- Rename scope includes package and lock metadata, help, diagnostics, notices,
  tests and both Verus crate selection and result filtering in `justfile`.
  The example package in `highlight.rs` is fixture
  data. Avoid global text substitution. A crate split must preserve per-crate
  lint coverage and enumerate proof targets beyond the original binary.

## Evidence limits

The original fixture passed formatting, both configured Clippy passes and
nextest (90 passed, 0 skipped). Its tests use
in-memory writers and simulated terminal flags. The line property generates
fewer than 300 bytes (`lines.rs:143–162`).
At baseline the process probes were separate from the test suite.
See the [current executable tests](../tests/cli.rs) for subsequent coverage.

The local interrupted mutation artefacts list 115 caught, 45 missed (40 in
main), 14 timed out and 24 unviable. One missed mutation replaces main with
success. The artefacts have no verified source identity. No mutation score is
inferred. Seven Kani harnesses and two Verus specifications occur in
`highlight.rs` and `style.rs`.
Neither proof tool nor a new mutation campaign ran for this investigation.
