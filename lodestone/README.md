# Lodestone

Lodestone is the search and query part of this workspace. Start with
the smallest library that answers the question. [Lodestar](NORTH_STAR.md)
preserves the two design discussions. The [delivery plan](../docs/queries.md)
tracks what still needs evidence.

| Question | Entry point | Available now |
|---|---|---|
| Where are these exact bytes? | [lodestone-search](crates/lodestone-search/src/lib.rs) | Live literal search in qat |
| Is this a JSON value and where are its members? | [lodestone-json](crates/lodestone-json/src/lib.rs) | Nested selection, [decoded key search](crates/lodestone-json/src/keys.rs) and top-level projection in qat |
| Which byte span does this pattern select? | [lodestone-regex](crates/lodestone-regex/src/lib.rs) | Byte slices, contiguous streams and live regex in qat |
| Which values does this filter emit? | [lodestone-jq](crates/lodestone-jq/src/lib.rs) | [Borrowed selection interpreter](#try-a-filter) |
| How do stages run together? | [lodestone-pipeline](crates/lodestone-pipeline/src/lib.rs) | [Typed plans and a resumable cursor](#try-a-pipeline) |

All five crates build without third-party production dependencies. The
workspace owns build profiles, lint policy and the lockfile. The reader
uses search, regex, JSON and jq. Tests and an example also connect the
pipeline. The [build comparison](../docs/research/build.md) describes a
separate, optional experiment.

[Query a pinned Haematite range](../ops-bench/haematite/README.md#query-a-pinned-range)
to run one filter across stored records. The host owns the snapshot,
page cursor and result limits. Neither library needs a database dependency.

## Try the matcher

From the workspace root, run

```sh
cargo run --quiet -p lodestone-regex --example find -- '(?<=id=)[0-9]{4}(?=;)' 'x id=9021; id=12;'
```

The result `5..9` identifies the four digits in the original input.
The example caps work and prints the first span. The [contract](../docs/queries/regex.md)
covers ordering, rejection and open input. Start a stream with
`re.stream(Order::Forward, 0..=usize::MAX)`. Feed each read at
`stream.next_offset()`, reoffering any unconsumed suffix on yield.

For submatches on a complete slice, compile `CaptureRegex` instead.
For example `(?<number>[0-9]+)` on `id=9021;` gives `3..7` for both
group zero and group one. Use `scan`, resume to a hit and then call
`get(1)`. An empty capture has a zero-length span. A skipped group has
none. See the [branch and yield cases](crates/lodestone-regex/tests/capture.rs).

## Try nested selection

This [example](crates/lodestone-json/examples/select.rs) reads one JSON
value. Run it from the workspace root.

```sh
printf '%s' '{"messages":[{"content":1,"cont\u0065nt":2.0}, {"content":null}]}' |
  cargo run --quiet -p lodestone-json --example select -- - key:messages each key:content
```

```text
24..25	1
41..44	2.0
58..62	null
```

The offsets count bytes from zero and exclude the end. Both spellings
of the first object's key select a value. Substitute `index:0` for `each`
to visit just that object. A missing key yields no output. Omit the steps
to select the root. The arguments describe library calls, with no jq parser.

Choose the result you need. For `{"id":"id","\u0069d":2}`, a selector
with `key:id` returns **both values**. A [key scan](../docs/queries.md#json-and-jq)
returns the first or last eligible **name** at [2,4) or [12,19), keeping
its source spelling. The [jq filter](#try-a-filter) `.id` returns only
the **last value**, `2`. The [key tests](crates/lodestone-json/tests/keys.rs)
also cover an invalid tail that prevents a provisional match from escaping.
Call `KeyScan::finish_member` instead of `finish` when the selected
name and its original value must stay together through navigation.
When validating again, use [held members](../docs/queries.md#json-and-jq)
to check up to two earlier occurrences during the same parse.

Replace `-` with the path of an immutable regular file to validate in
16 KiB reads and seek back for the original bytes. The example checks
file length and modification time before replay. Concurrent changes
require a host snapshot for reliable results. The example retains at
most 1 MiB of stdin plus one overflow byte and allows 4,096 matches.
Invalid input and exhausted limits produce no results. These are example
budgets. [Library callers](../docs/queries.md#json-and-jq) choose their own.

## Try a filter

Run the standalone [example](crates/lodestone-jq/examples/filter.rs) on
one JSON argument from the workspace root.

```sh
cargo run --locked -q -p lodestone-jq --example filter -- \
  '.messages[] | select(.role == "assistant") | .content' \
  '{"messages":[{"role":"assistant","content":"first"},{"role":"user"},{"role":"assistant"}]}'
```

The outputs are "first" as a JSON string and then null. In Rust, compile
once with `Query::compile`, validate each record with `Value::parse` and
pull results from `Query::run`. Each borrowed value retains the original
spelling and byte range. A missing key produces a synthetic null.
The [subset and budgets](../docs/queries/jq.md) apply. The example prints
source tokens verbatim with a newline after each. A selected object can
itself contain newlines. The [pager](../README.md#filter-json-lines) consumes results until the first truthy value per record.

Use `.messages[0]` for the first item, `.messages[-1]` for the last.
A missing position yields null. A misplaced type such as a number
at `.[0]` is an error. `.[0]?` emits nothing for that number. The
[optional cases](crates/lodestone-jq/tests/optional.rs) check that a
later error, cancellation or exhausted budget still reaches the caller.

An optional third argument sets the work cap. Try `filter '.[]' '[]' 3`
and `filter '.[]' '[ ]' 3`. Both print nothing. The first succeeds, the
second exits 6 because the extra byte exhausts the budget. Exit 5 signals
an evaluation error. See [completion and reuse](../docs/queries/pipeline.md#completion-and-reuse).

For interactive callers, `Value::parse_with`, `Children::next_with` and
`Value::equals_str_with` accept a cancellation callback. Pass the same
request state to `Run::pull` to check within a long JSON scan. Callbacks
return true to stop. A cancelled cursor produces no more results.
See [the interval tests](../docs/research/search.md#experiment-r44).

## Where a host belongs

A host chooses its grammar, sources, authority, budgets and output policy.
A pipeline can sequence opaque stages compiled by the host. A direct caller
can supply the same inputs without planning. Keep an adapter local until
two callers need the same semantics. See the [host cases](../docs/queries/pipeline.md#host-cases).

[R46](../docs/research/pipeline.md#experiment-r46) compares the typed
builder with a [direct walk](../tests/selection.rs) through a late error.
Use that serial trace to challenge changes in order, demand and accounting.
[F6](../docs/design.md#current-progress) tracks the remaining checks.
Add a crate with its first independently testable operation. A new package
must pass its own tests and the workspace checks without the reader
acquiring a dependency through a default feature.

## Try a pipeline

The example accepts a closed expression or separate stage arguments.
Both use the same [plan](../examples/pipeline/host.rs). For example

```sh
cargo run --locked -q --example pipeline -- --expr \
  "events | jq('.matches[] | .text') | matches('R52') | limit(2)" \
  '{"matches":[{"text":"See R52"}]}'
```

The expression allows ASCII whitespace and single-quoted jq and regex
operands. Escape a quote as `\'` and a backslash as `\\`. Use a decimal
limit. The host caps the whole expression at 16,512 bytes. A binding
error reports a half-open byte range in the original argument before
reading input, even for a limit of zero. [Caller checks](../tests/binding.rs)
compare positional and expression forms.

Use `--jsonl` before either form to read one record per line from stdin.
This lets a long-running caller such as [station pipe](../ops-bench/liminal/test-exchange.md)
hand over replies without a temporary file.

```sh
printf '%s\n' '{"matches":[]}' '{"matches":[{"text":"See R52"}]}' |
  cargo run --locked -q --example pipeline -- --jsonl \
    '.matches[] | .text' 'R52' 1
```

This prints `1.0 decoded=4..7 source=25..28`. The reader flushes completed
records and exits at the limit even if the writer stays open. It accepts
a final record without LF. An empty line is invalid JSON. Only the LF is
excluded from the 1 MiB cap. Work and output caps span the whole input.
Supply record arguments or stdin, never both.

Run the [example host](../examples/pipeline/main.rs) from the workspace root.
The arguments are a jq filter, byte regex, query limit and JSON records.

```sh
cargo run --locked -q --example pipeline -- \
  '.messages[] | select(.role == "assistant") | .content' \
  '(?<=id=)[0-9]{4}(?=;)' 2 \
  '{"messages":[{"role":"assistant","content":"id=9021;id=\u0039021;"}]}' broken
```

```text
0.0 decoded=3..7 source=47..51
0.1 decoded=11..15 source=55..64
```

Each line starts with the record and occurrence numbers, both from zero.
Decoded offsets are relative to the selected string. Source offsets are
relative to the record. Both ranges exclude the end. The plan and counts
go to stderr. The final `Limit(3)` identifies stage 3, the fourth operator.
Change the argument `2` to `3` to see the same two lines followed by the
second record's syntax error. Use `0` to compile both expressions and
skip all record validation.

This host skips missing fields and rejects explicit null and other
non-strings. It accepts up to 64 record arguments and evaluates up to
1 MiB per record. See [execution and caps](../docs/queries/pipeline.md#serial-execution).
The reader has no pipeline prompt yet.
