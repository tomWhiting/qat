# Lodestone

Lodestone is the search and query part of this workspace. Start with
the smallest library that answers the question. [Lodestar](NORTH_STAR.md)
preserves the two design discussions. The [delivery plan](../docs/queries.md)
tracks what still needs evidence.

| Question | Entry point | Available now |
|---|---|---|
| Where are these exact bytes? | [lodestone-search](crates/lodestone-search/src/lib.rs) | Live literal search in qat |
| Is this a JSON value and where are its members? | [lodestone-json](crates/lodestone-json/src/lib.rs) | Nested selection and decoded source mapping, top-level projection in qat |
| Which byte span does this pattern select? | [lodestone-regex](crates/lodestone-regex/src/lib.rs) | Byte slices, contiguous streams and live regex in qat |
| Which values does this filter emit? | [jq design](../docs/queries/jq.md) | Reference cases only |
| How should several stages run together? | [Execution design](../docs/queries/pipeline.md) | [Pull](../research/pipeline.rs) and [resume](../research/resume.rs) experiments |

All three crates build independently using the standard library. The root
Cargo workspace owns build profiles, lint policy and the lockfile. The
reader depends directly on all three. The [build comparison](../docs/research/build.md)
describes a separate, optional experiment.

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

Replace `-` with the path of an immutable regular file to validate in
16 KiB reads and seek back for the original bytes. The example checks
file length and modification time before replay. Concurrent changes
require a host snapshot for reliable results. The example retains at
most 1 MiB of stdin plus one overflow byte and allows 4,096 matches.
Invalid input and exhausted limits produce no results. These are example
budgets. [Library callers](../docs/queries.md#json-and-jq) choose their own.

## Where a host belongs

A host chooses its grammar, sources, authority, budgets and output policy.
A pipeline can sequence opaque stages compiled by the host. A direct caller
can supply the same inputs without planning. Keep an adapter local until
two callers need the same semantics. See the [host cases](../docs/queries/pipeline.md#host-cases).

Add a crate with its first independently testable operation. Next prove
ordered jq generation against direct traversal. A typed execution builder can advance against synthetic stages
in parallel. A new package must pass its own tests and the workspace checks
without the reader acquiring a dependency through a default feature.
