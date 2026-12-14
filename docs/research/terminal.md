# Streaming and terminal ownership

[Research index](../research.md)

## Experiment R2

**When does a pipe produce terminal output, and what state remains?**
[Private PTY harness](../../research/terminal.py), Darwin 25.6.0 arm64, Python
3.14.10, less 668, [baseline](../baseline.md) debug binary. To reproduce at
that source fingerprint run

```sh
target=$(mktemp -d)
cargo build --offline --locked --jobs 1 --target-dir "$target"
python3 research/terminal.py "$target/debug/kat"
```

One fresh 5×40 PTY per observation. The child reads a distinct pipe and
writes to its controlling terminal. The session leader remains alive for
readback. Withhold EOF after observing an empty input queue via FIONREAD.
Capture output for up to 500 ms or until the alternate screen, noncanonical
input and document text appear together. Then close the writer. Send q only
after interactive entry. This window measures observed progress. Zero bytes
is a finite observation and cannot establish indefinite blocking.

| Input held open | kat -l rust | kat --plain | less -FR |
|---|---|---|---|
| `fn a() {}` | Silent | Silent | Silent |
| Same plus LF | Silent | One line | Silent |
| Six complete lines | Silent | Six lines | Alternate screen with document text |

With EOF supplied immediately, less used the normal buffer for four complete
lines and switched buffers for five, six and five without the final LF.
Both kat modes stayed in the normal buffer. The design now trials H−1 as
the short-output threshold. This leaves room for a shell prompt. A wait for
EOF on every pipe would withhold useful output even after the reader has
already consumed it.

**Control.** Each less run left an immediate local-flag difference of
`0x20000000`. Turning off ICANON and restoring it in the session leader
with no reader reproduced precisely the same difference. Darwin calls this
[PENDIN](https://raw.githubusercontent.com/apple-oss-distributions/xnu/main/bsd/sys/termios.h).
The next canonical input line was read exactly and the complete attributes
then matched in all 22 trials, including the control. Both kat modes also
matched immediately. Retain both comparisons. Do not mask the bit globally
or inject test input into a real session.

Output bytes and termios are observable here. This probe cannot establish
screen appearance, application rendering latency, live quit before EOF,
job control, crash recovery or Linux behaviour. The parent retains a pipe
reader to observe consumption, so this setup cannot prove producer release.

## Experiment R8

**Which process can restore the terminal?** Run
[ownership.py](../../research/ownership.py) with `python3 -B research/ownership.py`.
Five fresh private PTY sessions on Darwin 25.6.0 arm64, Python 3.14.10.
The observer checked process status, screen commands and terminal attributes.

- After a cooperative restore request the observer stopped the owner,
  verified the stop, changed echo and resized from 5×40 to 9×60. The resumed
  owner re-entered at height nine and restored the new settings on exit 0.
- Killing a detached renderer left a surviving owner that reaped it,
  emitted the leave command, restored attributes and exited 1.
- Killing the sole owner or killing the supervisor after reaping its worker
  left canonical mode off in both cases.
- Closing the output descriptor prevented the leave command. Restoration
  through the input descriptor still succeeded and the model exited 2.

The successful cases compared all settings after a canonical sentinel as
in R2. The stop request was simulated before a real stop. Actual signal
handlers, worker survival after owner loss, blocked writes, screen appearance,
Linux and the cost of process separation remain integration checks.

## Experiment R9

**Can a live prefix stay in scrollback without being published twice?**
Run [promotion.py](../../research/promotion.py) with `python3 -B research/promotion.py`.
The model compares streaming, immediate paging and promotion over 1,686
arrival traces each. Seven ASCII fixtures include blank lines, a literal q,
wraps and unfinished tails. A producer requires a visible prefix before
continuing. Vary read cuts on both sides of that pause and change height
from five to two, five or seven at fixed width three. Cap the probe at
eight bytes to force exhaustion.

All three delivered the prefix. Streaming never offered navigation.
Immediate paging always took the screen. Promotion agreed with a separate
whole-prefix row counter in all traces. In 1,481 transitions, deliberately
restarting normal output at byte zero after a refused promotion duplicated
the prefix. Resume at the first unpublished byte only after verified
rollback. This models source order, not a PTY, Unicode width, hidden markup,
actual scheduling or post-entry history. Exercise those on the public path.

## Experiment R10

**What changed in the streaming path?** Compare the [baseline](../baseline.md)
and the first numbered reader on Darwin arm64, Rust 1.100.1, one build job,
release profile and native CPU flags. Before Git history, identify the tested
candidate by its production input digest. Run from the workspace root.

```sh
LC_ALL=C shasum -a 256 Cargo.toml Cargo.lock rust-toolchain.toml clippy.toml justfile .cargo/config.toml .cargo/mutants.toml src/*.rs src/markdown/*.rs crates/*/Cargo.toml crates/*/src/*.rs | shasum -a 256
# 43979dafc9d4a4de23392ba310a2d9032f0842f7b972f501de4036f8a337b031
old=$(mktemp -d)
tar -xzf research/fixtures/kat-0.1.0.tar.gz -C "$old"
(cd "$old" && cargo build --offline --release --locked -j1)
cargo build --offline --release --locked -j1
for i in 1 2 3; do
    python3 -B research/render.py "$old/target/release/kat" target/release/qat
done
```

[Generator and comparison](../../research/render.py) check output digests,
then alternate order over six pairs per run with stdout directed to the null
device. Report the range of the three process-time medians.
The copy and ordinary styled bytes matched. The giant Rust comment has an
independent expected colour run. The old executable failed that comparison.

| Workload | Median process ms, old → new | Median peak RSS bytes, old → new |
|---|---:|---:|
| Copy 5 MiB | 2.57–2.88 → 2.69–2.83 | 1,589,248 → 1,589,248 |
| Colour 262,144 short Rust lines | 68.24–69.96 → 70.22–73.12 | 1,622,016 → 1,605,632 |
| Colour one 8 MiB comment | 14.59–15.48 → 7.22–7.72 | 1,622,016 → 1,605,632 |

Shared machine and warm inputs. Short-line styling was 0.4–5.8% slower
within pairs of medians. Profile this path on an idle host before attributing
the difference. The last pair performs different lexical work. RSS includes shared pages. Neither allocation counts,
interactive latency nor the incremental cost of numbering was measured.

## Experiment R11

Does the terminal owner keep doing work while a static page is open?
On Darwin 25.6 arm64, build with `cargo build --release --locked`. Run
`python3 -IB research/idle.py target/release/qat` or pass both binaries
to the [probe](../../research/idle.py) in order. In a private 5 × 80 PTY,
wait for the first frame of `src/main.rs`, sample the owner's task counters
across two seconds without input, then quit and check restoration.

| Release binary (SHA-256 prefix) | Unix calls | Context switches | Final resident bytes |
|---|---:|---:|---:|
| Concrete device, 50 ms timeout (`7d590391ce502681`) | 312 | 49 | 1,818,624 |
| Signal wakeup and configuration (`14b1e20a95c0d042`) | 0 | 0 | 1,818,624 |

One paired observation under sandboxed descriptor fallback. Counters cover
only the supervisor. Scheduling affects switch counts. The sample excludes
renderer work, kernel socket memory, startup cost and input latency.

## Experiment R41

Does [first-read recognition](../../src/reader.rs) still depend on delivery
cuts after the [original terminal probe](../baseline.md#read-partition-changes-terminal-output)?
Run from the repository root on macOS arm64, Python 3.14.10, revision
`4968fdf` plus the [driver](../../research/recognition.py), release SHA-256
prefix `9103a2ed7d20bc4f`.

```sh
cargo build --release --locked
python3 -IB research/recognition.py target/release/qat
```

Compare a single write with every two-piece cut of each short input.
Use an extensionless FIFO with `--no-config --paging=never` in the
[private PTY](../../tests/pager.py). A second reader observes FIONREAD
without consuming bytes. Write the suffix only after the child consumes
the prefix. Check exact output, diagnostics, exit, restoration and child
cleanup. No timeout establishes a read.

**Failed on 2026-12-13.** The driver exited 1 after 17 of 67 cuts changed
terminal output. All six single-write controls passed. Both scripts end
with a newline, `print(1)` and a newline.

| Input | Single write | Different cuts, counted in bytes |
|---|---|---|
| `#!/usr/bin/python3` | Highlighted | 1–12 and 14–16 lose styling. At 13 the prefix ends in the recognised alias `py`. |
| `#!/usr/bin/pyxtra` | Plain | 13 gains Python styling. A recognised prefix can still be wrong. |
| `A\0B` in colour | Binary notice | 1 shows escaped `A^@B`. |
| `A\0B` in monochrome | Escaped `A^@B` | None. |
| A, ESC, `[2JB` in colour and monochrome | Escaped `A^[[2JB` | None. |

Keep P2 open. Require a bounded recognition policy that respects complete
interpreter tokens. Check P4 with a producer waiting for its first visible
bytes before choosing how long to defer an ambiguous prefix. A late NUL
cannot retract already published text. These trials exclude automatic
paging, redirected stdout, filenames and native Linux. Promote the paired
cases to the normal regression suite with the fix.

**Follow-up on 2026-12-13.** The added [stalled-writer test](../../tests/pager.py)
also failed on the original release. The producer wrote `#!/usr/bin/py`
and waited. No visible prefix arrived before the timeout. With the
[streaming probe](../../src/reader/probe.rs) on top of `9a0c664`, release
SHA-256 prefix `5aec6a09cccbe37b`, all 67 cuts matched their controls.
Run the driver above with `--require-device` after the executable path.
The first line prints literally. Only the body of the Python case gains
colour. In colour, the NUL case prints A and then a notice on a fresh
line for every cut. Monochrome still escapes the control.

`just release-pty` passed all six suites on macOS arm64, including
publication before the writer continued, the false alias, the NUL case
and an escaped filename. `cargo test --locked --release -p qat --test cli`
passed all 21 cases. The [unit cases](../../src/reader.rs) cover numbered
output and NUL on either side of the 16 KiB threshold. See [D34](../decisions.md#2026-12-13--d34--streaming-recognition).

## Experiment R53

**Can rejected inline syntax rescan a whole line per opener?** At
`d961d9c`, 512 repetitions of a space, star and x made 392,960 closer
probes. A prefix x, 512 backticks and 1,024 y bytes made 393,472.
Both fail the [work bound](../../src/markdown.rs). Run
`cargo test --locked --bin qat markdown::`. A complete miss excludes
that emphasis delimiter for the remaining suffix at this depth.
An empty pair alone excludes nothing. For code, [index](../../src/markdown/ticks.rs)
the last end of each tick width once on demand. Preserve the longest
usable suffix, then scan to its first exact closer. Only successful
spans scan forward and they consume that range. Each wide lookup costs
at most 128 comparisons after at least 129 ticks. Index payload is
768 stack bytes per inline level for the 16 KiB reader window. Depth
is bounded at eight nested calls. Counters cover candidate scans, not
CPU time or the whole renderer. The suffix oracle tries every width.

**Terminal pressure.** [The fixture](../../tests/pager.py) fills the PTY
with output from a live pipe. Test loss of writability directly since a
full producer pipe can stop issuing wakeups at the same time. Submit quit
and typeahead before draining. Check leave sequence, status, foreground
attributes, unread shell input, process group and broken producer pipe.
`just release-pty` also withholds reads permanently on an independent
device and requires a reported failure and restoration. A full output
queue cannot guarantee delivery of the screen restoration sequence.

At `b1e655a` both [Linux architectures](https://github.com/tomWhiting/qat/actions/runs/49070265242)
reported EAGAIN on the temporary stall, despite successful macOS runs.
A quit acknowledgement can close the renderer while the output queue
is full. The [owner](../../crates/qat-terminal/src/owner.rs) retried
frame writes but used a single `write_all` for screen transitions.
Resume at the first unwritten byte on writability, sharing the frame
deadline until progress. An already exhausted deadline cannot start a
second wait on exit. The permanent case now requires a timeout diagnostic.

The [ARM64 run at 7dd2f5b](https://github.com/tomWhiting/qat/actions/runs/49072159863)
also caught a fixture race. The slave could lose writability before any
frame was readable on the master. Require both observations in the same
`select` result. For permanent pressure continue offering document input
until closure, then check the diagnostic and restored attributes.

## Experiment R66

Can an idle terminal owner consume a key intended for the shell after
foreground ownership changes? Can the caller tell whether rollback
itself failed?

The [driver](../../research/session_failures.py) builds a private snapshot.
Each case owns its controlling PTY. On macOS, compare the debug baseline
at `f32e086` and the same snapshot with the updated terminal owner.

```sh
python3 -IB research/session_failures.py f32e086
python3 -IB research/session_failures.py f32e086 --working-terminal
python3 -IB tests/pager.py target/release/qat --require-device
```

After the first frame, suspend the owner, give the shell foreground
access, queue input, then request termination and continue the owner.
The original reader stopped with SIGTTIN. The pre-wait foreground
check had already passed. Seven of eleven initial cases failed, also
including lost setup and rollback diagnostics and interrupted mode
restoration. The working owner passed fourteen cases, including
partial screen entry and loss of ownership during a retry. The stock
release built with this owner also passed the public pager suite.

Three deliberately broken copies failed separately. An unconditional
retry attempted a third set, ignoring rollback returned success and
printed a fifth row, and losing the renderer returned success despite
a balanced screen leave. The last check shows why screen bytes alone
cannot establish clean shutdown.

A foreground check and a system call remain separate operations. These
runs cover controlled handoffs and injected results on one OS. They
cannot establish recovery after the sole owner dies or rule out all
races with a real terminal emulator.
