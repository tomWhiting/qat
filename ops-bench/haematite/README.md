# Haematite storage trials

The [B3 caller](check.py), [catalogue](check_catalog.py),
[focus trial](check_focus.py) and [query trial](check_query.py) start
a process for each write and read.
Use a separate directory for each trial. The repository owns
the [published cell](cell.tsv). The two simulated attempts and two reviews
make no additional claim about that measurement.

## Reproduce

Use a Unix host, Python 3.11 or later, a local ablative-mono checkout and
its offline Cargo cache. From the qat root, with the pinned Git objects
available, run the following commands. The scratch directory holds the
build, outside both worktrees.

```sh
scratch=$(mktemp -d)
cargo build --offline --locked -j1 -p ops-bench --example claims --example catalog --target-dir "$scratch/qat"
python3 -IB ops-bench/haematite/trial.py ../../projects/ablative-mono "$scratch" \
    "$scratch/qat/debug/examples/claims" --catalog "$scratch/qat/debug/examples/catalog" --lint
```

[The driver](trial.py) creates a temporary isolated Cargo workspace,
depends on the sibling Haematite path, and removes unrelated entries
from a scratch copy of the sibling lock. It checks the resolved package
identities against that lock before building frozen with one job.
Use a trusted checkout. Local path contents are not locked by Cargo.
The three local packages added to that lock are the trial itself,
`lodestone-json` and `lodestone-jq`. The qat dependency graph and
services stay unchanged.

## Query a pinned range

For just the query caller, run the following from the qat root with the
same sibling checkout and offline cache. This builds the executable and
exercises it against fresh stores without building the other trials.

```sh
scratch=$(mktemp -d)
just haematite-query "$scratch" ../../projects/ablative-mono
```

Either build produces the following executable. The loader writes a new
private store and prints its committed root. Only query stores made by
this loader.

```sh
query="$scratch/target/debug/bench-query"
rows=$(mktemp -d)/rows
pin=$(printf '%s\n' '{"state":"done"}' '{"state":"open","tags":["a","a"]}' |
    "$query" "$rows" load)
"$query" "$rows" query "$pin" 1 'select(.state == "open") | .tags[]'
```

The two matches have the same spelling and different addresses.

```text
2	24..27	"a"
2	28..31	"a"
```

To find decisions including explicit null and false, select by presence
before projecting the stored value.

```sh
decisions=$(mktemp -d)/rows
pin=$(printf '%s\n' '{"id":1}' '{"id":2,"decision":null}' '{"id":3,"decision":false}' |
    "$query" "$decisions" load)
"$query" "$decisions" query "$pin" 1 'select(has("decision")) | .decision'
```

The result is record 2 at `19..23` (`null`) and record 3 at `19..24`
(`false`). Record 1 has no decision. With duplicate names the object is
selected once and the projection returns its last value.

The first two tabs separate the one-based record number, half-open
byte span within its stored value and original JSON token. A computed
null has `-` for its span. Keep the root with the result. The root
identifies this input and confers no access.

Split on LF only, then on the first two tabs. A projected object or
array can contain tabs and carriage returns. Count offsets from the
first byte of the stored line, including any leading spaces. Loading
removes LF and retains the CR in a CRLF ending.

[The adapter](query.rs) compiles the expression once. It opens a
read-only snapshot, verifies its single committed root, and walks
`row/` in key order using the first unreturned key on each page.
Haematite supplies bytes. Lodestone validates each record and runs
the filter. The adapter accumulates a complete answer before writing
anything. Treat a failed write as incomplete even if bytes arrived.

Load accepts up to 4,096 JSON lines and 1 MiB total. The number after
the root is a page size from 1 to 64. Work and output counts carry
across records and pages. An optional final argument lowers the default
work budget. The formatted result is limited to 1 MiB. These limits
exclude database internals and assume the private loader's store.
The adapter checks successive keys but relies on the database to signal
the end of the range. It has no independent row count to detect a
missing final page.

[Caller checks](check_query.py) vary page size, duplicate projections,
exact decimals, computed nulls, a wrong root, invalid records, a late
type error and an exact work budget versus one unit less. This is a
single-shard trial without expiration or concurrent writers. Index
selection, query planning and resumable client cursors remain open.

## Publish a curated snapshot

Only the trusted operator chooses the [producer](../examples/catalog.rs),
directory and expected root. A new publication gets a new directory.
The importer closes its writer and verifies the bytes through a read-only
observer before returning the committed Haematite root. Keep that pin
separate from the store.

```sh
catalog="$scratch/target/debug/bench-catalog"
"$scratch/qat/debug/examples/catalog" > "$scratch/input" &&
    pin=$("$catalog" "$scratch/published" import < "$scratch/input") &&
    "$catalog" "$scratch/published" export "$pin" > "$scratch/output" &&
    cmp "$scratch/input" "$scratch/output"
```

Give a service only the export operation with a fixed executable, directory
and pin. Export captures the current committed root once. It must equal
the supplied pin. Read the one value through that same snapshot. A
different root or malformed export yields status 1 and no catalogue.
The [caller](check_catalog.py) checks the curated bytes, swaps two valid
pins, compares sizes and modification times before and after reads, and
exercises the exact 256 KiB limit and one byte beyond it.

Validate the version, case order, framing and byte lengths before creating
the directory. Allow up to 64 excerpts per case, 512 bytes per header,
16 KiB per excerpt and a source range ending at or before byte 65,536.
A revision is forty lowercase hex digits. A path holds something other
than white space and byte order marks, and no control character, parent
step or leading slash. The [service parser](../liminal/catalog.go) applies
the same two rules and also validates the role vocabulary.
Only a curated producer can establish that an excerpt is public.
The root checks identity. It carries no proof of operator approval.

## Reopen a selection

```sh
b3="$scratch/target/debug/bench-b3"
store="$scratch/history"
"$b3" "$store" seed
"$b3" "$store" append-attempt
"$b3" "$store" append-review
"$b3" "$store" open revoked
"$b3" "$store" head revoked
```

- Seed requires an absent destination. A private directory holds an
  embedded database and two BLAKE3 commitments. Each binds the
  schema, pinned cell, logical origin and ordered length-prefixed
  payloads. Sequence numbers must be contiguous from zero. Storage
  timestamps can change on reconstruction.
- Each append uses the expected next sequence of its own stream. A
  repeat fails without another event. Both heads come from a single
  committed shard root. The saved read requests only the original two
  events per origin. The head read permits one additional event each.
- Both reads verify the original prefixes before applying today's
  visibility. Under `revoked`, the commands above return two attempts
  and one review at the saved cut, then three attempts and two reviews
  at the head. `granted` adds one simulated private correction in each.
  The caller compares both append orders with a direct rebuild and
  checks the pinned result against the [Git-backed claims example](../examples/claims/restart.rs).
- For a replacement control, seed a second directory with
  `seed changed-review` or `seed changed-attempt`. The caller exchanges
  the private bases. Even with identical tails, both directions must
  refuse both access settings with exit 1, no view and one generic
  diagnostic. It also checks a missing, edited, short or long receipt.

These are trusted synthetic directories. The access argument exercises
projection only. It cannot authenticate a caller. Replacing both the
store and its private basis together is outside this trial. Keep receipts,
store names and private links out of public responses. The observer checks
payload size after reading, so this is unsuitable for arbitrary stores.
The test uses normal process exit and explicit writer close. No claim
about crash recovery, simultaneous restoration or multi-shard snapshots
follows from it.

## Reopen a focus after revocation

The [E11 trial](focus.rs) stores synthetic Philosophy and Tools walks
in one shard. They share local IDs and step bytes. Each can independently
add a third save with the same bytes as the first. A link cites an exact
occurrence. Neither its ID nor its endpoints depend on visible order.
The trial stores no drafts.

```sh
focus="$scratch/target/debug/bench-focus"
dir="$scratch/focus"
"$focus" "$dir" seed
"$focus" "$dir" advance-philosophy
"$focus" "$dir" head philosophy
"$focus" "$dir" open tools
"$focus" "$dir" permit tools
"$focus" "$dir" open tools
```

Only the trusted host runs `seed`, `advance-philosophy`, `advance-tools`
and `permit`. Seed a new directory with both focuses visible. Pass
`seed unlinked` to build the independent control without the obstruction.
The host can permit `both`, `tools`, `philosophy`, `neither` or `no-link`.
The last setting permits both focuses but withholds the cross-link.

Allow a service only `open` (saved root) or `head` (current root) and a
focus of `tools` or `philosophy`. Fix the executable and directory at
startup. After the move, Philosophy at the head has no inherited links.
Tools still cites Philosophy at save 1 until revocation. With access to
Tools alone, its output must equal the unlinked control byte for byte,
including the surviving `fixture` link and a count of one.

The host owns `DIR/permission`, a one-byte file created with mode 0600.
Never replace the inode. A policy update takes an exclusive flock and
syncs in place. A reader takes a nonblocking shared flock, reads the policy
and holds through output flush. Missing, invalid, busy or denied reads
give exit 1, empty stdout and `focus unavailable` on stderr. A host
forwarding the bytes needs its own shared lock from before launch through
exchange handoff, with a deadline. A previous result cannot stand in for
a fresh read. This relies on trusted local writers and one policy for
the whole directory. It provides no client-side invalidation or user
authentication.

## Observed boundary

On 14 December 2026, qat `f32e086` plus the trial edits and the sibling
checkout at `ce8b9cf54e` ran all three callers on macOS. The public catalogue
reopened byte for byte at 24,919 bytes. The B3 caller rejected three
deliberately broken scratch versions that checked only the last record,
advanced the saved cut to the head or inverted the private grant.
The E11 caller checked cold reopen against the unlinked store and
interoperability with Python's shared and exclusive flock. The Rust
test rejected a stale grant and an unlock before the final flush.
The storage crate emitted warnings. Strict Clippy covers the adapters only.
The catalogue caller also imported 98,776 distinct valid bytes into a
new directory with the receipt on a pipe whose reader had already closed.
The import gave status 1, `catalogue unavailable` and no pin. The store
had committed: an acknowledged import of the same bytes elsewhere gave
the root for this case, and that pin exported them from the
unacknowledged directory. Importing into it again was refused. Each pin
was refused by the other directory. Every entry of the accepted
directory kept its digest and modification time, and it exported the
same catalogue, also after the unacknowledged directory was removed.
Status 1 therefore cannot tell a committed import from a rejected one,
so an operator discards the directory or imports the bytes again
elsewhere. The reader was closed before launch. Nothing here covers a
partial write of the receipt or a stop between commit and write.

The earlier binary accepted an uppercase revision, a carriage return in
a path and a path of only a no-break space or a byte order mark, which
the service refuses. The caller fails on that binary at those cases and
passes on a fresh build of the aligned importer.
