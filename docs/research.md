# Research

How little must a reader know to answer one request correctly?
Use the [experiment index](#experiment-index) to open just the evidence
for a task. Distinguish models from measurements of the executable.
Measurements from other systems do not establish performance here.

## Transferable engineering lessons

For each proposal record the observable answer, cheapest reference,
counterexample, caller measurement, decision and condition for reopening.
Use the same tests against the replacement and the current implementation.

| Question | Falsifier and evidence | Transfer rule |
|---|---|---|
| Can work be skipped? | A distant LF changes an absolute number without changing the last record. A quoted CSV newline defeats a JSONL restart. [R25](research/jsonl.md#experiment-r25), [R26](research/jsonl.md#experiment-r26) | Name the fact needed for each answer. Publish independent results separately. Require a verified restart for context-dependent work. |
| Can a parser feed multiple hosts? | Valid fields before trailing garbage must disappear. A duplicate key, decimal spelling or escape can be lost in a map. [Record tests](../tests/records.py) | Keep byte identity, committed values and host policy separate. Differential tests must check errors, output order and cancellation as well as successful values. |
| Which layer should change? | A fast count still reread most of its input. [R26](research/jsonl.md#experiment-r26), [R59](research/navigation.md#experiment-r59) | Count requested and transferred bytes at the caller. Vary whether the consumer revisits each result. Try eliminating redundant work before accelerating a loop. |
| Should a CPU-specific path ship? | Dense candidates change the gain. Intrinsics match assembly here. [R21](research/tables.md#experiment-r21), [R27](research/search.md#experiment-r27) | Test sparse, dense, adversarial and short inputs. Require equal outputs on every seam, a portable fallback and a repeatable caller win. |
| Can a result be reused? | Eviction invalidates an otherwise correct source span. An undecided suffix can change a negative assertion. Even a fresh byte cache left stale search bounds. A change after the last read invalidated misses as well as hits. [Session](session.md#implementation-status), [R58](research/interactive.md#final-grant-publication) | Carry input identity, validity interval and completion state. Invalidate derived cursors and saved answers with their bytes. Test expiry, replacement, short reads and interruption at the public boundary. |
| Is a check per item enough? | A one-byte value followed by 65,536 spaces hid a long scan. [R44](research/search.md#experiment-r44) | Follow work through validation, traversal, decoding and publication. Bound progress inside each long operation. Test cancellation with no output. |
| Can a cursor survive fan-out? | A page ends halfway through one event. A gap makes a count differ from a position. [R33](research/search.md#experiment-r33), [R35](research/search.md#experiment-r35) | Compare the full read and output trace at each suspension. Track acknowledgements separately. [Check release](research/pipeline.md#experiment-r46) before requesting another row. |
| Can a predicate stop at the first success? | A second success duplicates the output. A later error preserves the first result. [R40](research/search.md#experiment-r40) | Prove multiplicity and failure timing before replacing a generator with a Boolean test. |
| Is a passing comparison enough? | A second grammar exposed 935 cases after the small oracle passed. [R34](research/search.md#experiment-r34) | Vary the structure of the reference and inputs. Keep the smallest disagreement as a permanent test. |
| Can two requests share a cached result? | Sorting object keys erased an observable order difference. Reprinting numbers changed bytes. [R42](research/search.md#experiment-r42) | Require equivalence for the chosen caller, including origins and terminal outcomes. Version the input and evaluation contracts. |
| Can a compiler resume after a guard fails? | The first result stayed correct with 32 excess work units. [R49](research/compiler.md#experiment-r49) | Compare each suspension with the interpreter. Include charges, effects, live aliases and the next continuation. Disable the fast path once and require the test to detect its absence. |
| Does a JIT repay installation? | A static entry with data operands nearly matched installed code. Promotion slowed a 512-record batch. [R51](research/compiler.md#experiment-r51) | Compare the identical body with parameters. Include setup, first use and teardown. Count eligible work and observe actual exits. |
| Can one failure choose the rest of a batch? | A single escaped key hid 127 profitable probes. [R52](research/membership.md#experiment-r52) | Vary where exceptions land. Preserve unused scan budget at handoff and test the same choice through the caller. |
| Can a build omit work? | A comment rebuilt an identical release. A missing declared module must break a build. [R31 and R32](research/build.md) | Check inputs, rebuilt actions, test identities and artifact bytes separately before comparing time. |

Apply these criteria to the [query library experiments](queries.md).

## Experiment index

[Preservation before publication](../touchstone/history/research/preservation.md)
compares an append, a checkpoint and an editable checkout through Roost.
D87 retired the separate recording.

[Recording cost](../touchstone/history/research/record.md) measures a Roost
turn and the first history page as the private Git repository grows.

[Native reply size](../touchstone/history/research/reply.md) compares
preview delivery and peak memory for two offline providers.

[Output as files](../touchstone/history/research/output.md) measures peak
memory and time for a Shell command printing up to 1 GiB and for reading
a byte range of the recording.

[One path](research/one-path.md) compares TypeScript, Wasm and native Rust for a bend.

[Mac dictation](research/dictate.md) covers chip tracking, Swift storage
and local transcription from generated speech. The [finish and insert trial](research/dictate.md#finishing-a-dictation-19-december-2026)
covers early key presses and interrupted rewrites. The [live panel trial](research/dictate.md#live-optics-and-progressive-cleanup-19-december-2026)
compares real desktop filters and tests revised speech during cleanup.
The [transformation trials](research/dictate.md#transformation-library-19-december-2026)
follow a custom operation through dictation and linked reading.
[Sidebars and recovery](research/dictate.md#sidebars-and-recovery-20-december-2026)
cover changing views during a take, restoring edits and handling a declined part of a reply.
[Voicecore controls](research/dictate.md#native-voicecore-controls-19-december-2026)
exercise subscription changes, shared reader controls and speech playback.
[Downloads and shortcut profiles](research/dictate.md#downloads-and-shortcut-profiles)
covers installation, signal gaps and one-off settings.

| Task | Evidence |
|---|---|
| Collaboration | [R36 independent handoff and challenge](research/collaboration.md#experiment-r36) · [R37 early notice of overlapping work](research/collaboration.md#experiment-r37) · Both open |
| Runtime | <a name="experiment-r13"></a>[R13 baseline](research/runtime.md#experiment-r13) · <a name="reproduce-r13"></a>[reproduction](research/runtime.md#reproduce-r13) · <a name="terminal-output-per-row"></a>[bytes per row](research/runtime.md#terminal-output-per-row) · <a name="experiment-r14"></a>[R14 differential rendering](research/runtime.md#experiment-r14) · [R48 inactive filter cost](research/runtime.md#experiment-r48) · [R68 independent views and fixed controls](research/runtime.md#experiment-r68) · [R69 publication, input and retention](research/runtime.md#experiment-r69) · [R70 release size and memory](research/runtime.md#experiment-r70) · [R71 file switching](research/runtime.md#experiment-r71) |
| Interaction | <a name="navigation-search-and-table-experiments"></a>[R15–R22 conditions](research/interactive.md#navigation-search-and-table-experiments) · <a name="experiment-r20"></a><a name="paired-release-results"></a>[R20 search and jumps](research/interactive.md#experiment-r20) · <a name="experiment-r23"></a>[R23 startup, footprint and allocations](research/interactive.md#experiment-r23) · <a name="verification-scope"></a>[proofs and mutations](research/interactive.md#verification-scope) · [R45 test harness waits](research/interactive.md#experiment-r45) · [R57 JSON key replay](research/interactive.md#experiment-r57) · [R58 key placement and reverse columns](research/interactive.md#experiment-r58) · [R58 populated keys and equal-fill controls](research/interactive.md#populated-json-keys) · [R58 recovery after a key hit](research/interactive.md#recovery-after-a-key-hit) · [R58 warm repeats](research/interactive.md#warm-json-repeats) · [R58 rewrite controls](research/interactive.md#reversing-after-a-rewrite) · [R60 greedy failures](research/interactive.md#experiment-r60) · [R64 JSON mutations](research/interactive.md#experiment-r64) |
| Navigation | <a name="separate-answers-that-have-different-lower-bounds"></a><a name="competing-indexes"></a>[lower bounds](research/navigation.md#separate-answers-that-have-different-lower-bounds) · <a name="experiment-r4"></a>[R4 index choices](research/navigation.md#experiment-r4) · <a name="experiment-r6"></a>[R6 cold jumps](research/navigation.md#experiment-r6) · <a name="experiment-r15"></a>[R15 rank lookup](research/navigation.md#experiment-r15) · [R59 backward windows](research/navigation.md#experiment-r59) · [R63 reversal hints](research/navigation.md#experiment-r63) |
| Terminal | <a name="experiment-r2"></a>[R2 pipe output](research/terminal.md#experiment-r2) · <a name="experiment-r8"></a>[R8 restoration](research/terminal.md#experiment-r8) · <a name="experiment-r9"></a>[R9 promotion](research/terminal.md#experiment-r9) · <a name="experiment-r10"></a>[R10 streaming](research/terminal.md#experiment-r10) · <a name="experiment-r11"></a>[R11 idle work](research/terminal.md#experiment-r11) · [R41 split recognition](research/terminal.md#experiment-r41) · [R53 delimiter work and terminal pressure](research/terminal.md#experiment-r53) · [R66 ownership and rollback](research/terminal.md#experiment-r66) |
| Syntax | <a name="experiment-r5"></a>[R5 nested comments](research/syntax.md#experiment-r5) · <a name="a-limit-on-streaming-markdown"></a>[Markdown replay](research/syntax.md#a-limit-on-streaming-markdown) · <a name="experiment-r7"></a>[R7 comment corpus](research/syntax.md#experiment-r7) · <a name="experiment-r12"></a>[R12 reverse paging](research/syntax.md#experiment-r12) |
| Search | <a name="experiment-r3"></a>[R3 block seams](research/search.md#experiment-r3) · <a name="experiment-r16"></a>[R16 edit reuse](research/search.md#experiment-r16) · <a name="experiment-r19"></a>[R19 literal filters](research/search.md#experiment-r19) · <a name="experiment-r27"></a>[R27 NEON and assembly for fixed assertions](research/search.md#experiment-r27) · [R28 regex and jq cases](research/search.md#experiment-r28) · [R34 ordered regex](research/search.md#experiment-r34) · [R38 streaming grants](research/search.md#experiment-r38) · [R39 nested selection](research/search.md#experiment-r39) · [R55 comment regex boundaries](research/search.md#experiment-r55) · [R56 Markdown comment scope](research/search.md#experiment-r56) · [R61 capture paths](research/search.md#experiment-r61) · [R67 exact comparison](research/search.md#experiment-r67) |
| Compiler | [R49 shape narrowing, fusion and native key guards](research/compiler.md#experiment-r49) · [R50 reuse across suspension](research/compiler.md#experiment-r50) · [R51 static and tiered execution](research/compiler.md#experiment-r51) · [R52 membership through the reader](research/membership.md#experiment-r52) · [R54 regex work across records](research/membership.md#experiment-r54) |
| Execution | [R30 pipeline limits](research/search.md#experiment-r30) · [R33 resume](research/search.md#experiment-r33) · [R35 replay boundaries](research/search.md#experiment-r35) · [R40 jq compiler cases](research/search.md#experiment-r40) · [R42 ordered selection](research/search.md#experiment-r42) · [R43 BLAKE3 result framing](research/search.md#experiment-r43) · [R44 cancellation intervals](research/search.md#experiment-r44) · [R46 ordered cursor and retention](research/pipeline.md#experiment-r46) · [R47 allocation and latency](research/pipeline.md#experiment-r47) · [R62 ordered commit](research/pipeline.md#experiment-r62) |
| Build | [R31 Cargo invalidation](research/build.md#experiment-r31) · [R32 fuck2 leaf](research/build.md#experiment-r32) |
| CSV and TSV | <a name="experiment-r1"></a><a name="experiment-r1--can-record-counts-compose-across-arbitrary-cuts"></a>[R1 record counts](research/tables.md#experiment-r1) · <a name="experiment-r17"></a>[R17 framing](research/tables.md#experiment-r17) · <a name="experiment-r18"></a>[R18 SIMD](research/tables.md#experiment-r18) · <a name="experiment-r21"></a>[R21 parser costs](research/tables.md#experiment-r21) · <a name="experiment-r22"></a>[R22 cell spans](research/tables.md#experiment-r22) · <a name="experiment-r24"></a>[R24 pinned headers](research/tables.md#experiment-r24) · [R65 wide records](research/tables.md#experiment-r65) |
| JSON Lines | <a name="experiment-r25"></a><a name="release-comparison"></a>[R25 tail jumps](research/jsonl.md#experiment-r25) · <a name="experiment-r26"></a>[R26 projection, numbering and validation](research/jsonl.md#experiment-r26) · [R29 scroll bursts](research/jsonl.md#experiment-r29) |

<a name="next-comparisons"></a>[Plan a comparison](research/runtime.md#next-comparisons) · [Decision ledger](decisions.md) · [Current work](design.md#implementation-order)

<a name="research--2026-12-12"></a>Research record opened 2026-12-12.
