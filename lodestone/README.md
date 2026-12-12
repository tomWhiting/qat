# Lodestone

Lodestone is the search and query part of this workspace. Start with
the smallest library that answers the question. [Lodestar](NORTH_STAR.md)
preserves the two design discussions. The [delivery plan](../docs/queries.md)
tracks what still needs evidence.

| Question | Entry point | Available now |
|---|---|---|
| Where are these exact bytes? | [lodestone-search](crates/lodestone-search/src/lib.rs) | Live literal search in qat |
| Is this a JSON value and where are its members? | [lodestone-json](crates/lodestone-json/src/lib.rs) | Incremental validation and top-level spans in qat |
| Which byte span does this pattern select? | [lodestone-regex](crates/lodestone-regex/src/lib.rs) | Byte slices and contiguous streams |
| Which values does this filter emit? | [jq design](../docs/queries/jq.md) | Reference cases only |
| How should several stages run together? | [Execution design](../docs/queries/pipeline.md) | [Pull](../research/pipeline.rs) and [resume](../research/resume.rs) experiments |

All three crates build independently using the standard library. The root
Cargo workspace owns build profiles, lint policy and the lockfile. The
reader uses only the first two. The [build comparison](../docs/research/build.md)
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

## Where a host belongs

A host chooses its grammar, sources, authority, budgets and output policy.
A pipeline can sequence opaque stages compiled by the host. A direct caller
can supply the same inputs without planning. Keep an adapter local until
two callers need the same semantics. See the [host cases](../docs/queries/pipeline.md#host-cases).

Add a crate with its first independently testable operation. Next prove
interactive regex search, then nested JSON selection, then ordered jq
generation. A typed execution builder can advance against synthetic stages
in parallel. A new package must pass its own tests and the workspace checks
without the reader acquiring a dependency through a default feature.
