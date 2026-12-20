# Read Ops Bench evidence through Liminal

The station answers questions about a small, published set of Git
excerpts. A reviewer can retrieve the wording of a decision, see which
checks were registered and inspect a reported failure. A report and a
test registration each get their own role. Neither proves a run.

## Start with a disposable exchange

From the qat root, with the [local prerequisites](test-exchange.md),
choose two new filenames and run

```sh
just station ../../projects/ablative-mono target/public-reads.json
just replay target/public-reads.json target/public-reads.html
```

Open the HTML, go to step two and search for `R52`. Press Escape then
`s` to inspect the exact line. Step three asked for a revision the
station could not supply. Step four revisits the same decision with
its own selection. Replaying the file makes no calls. An edited file
cannot certify its own origin.

## Run the public reader

Use an isolated loopback exchange you control. The commands below
assume the [Haematite export](../haematite/README.md#publish-a-curated-snapshot)
has been checked into the temporary file `$scratch/output`. Keep the
operator's selected root outside the database. The publishing process
alone chooses the passages permitted for this audience.

Build from the repository root with the sibling checkout in the default
location. Set `address` to the numeric loopback address and port reported
by the exchange. Use the same address and scratch directory in a second
terminal.

```sh
(cd ops-bench/liminal && GOWORK=off GOPROXY=off go build -mod=readonly -o "$scratch/station" .)
cargo build --offline --locked -j1 --example pipeline
"$scratch/station" serve --server "$address" --catalog "$scratch/output"
```

Wait for `ready`. The worker loads the export once. Run these commands
in the second terminal.

```sh
"$scratch/station" describe --server "$address"
read_decision='{"action":"read","case":"membership","role":"decision"}'
printf '%s\n' "$read_decision" | "$scratch/station" call --server "$address"
read_old='{"action":"read","case":"membership","role":"decision","revision":"d25c744780d0a67554465450e1157b628b103216"}'
printf '%s\n' "$read_decision" "$read_old" "$read_decision" |
  "$scratch/station" pipe --server "$address" |
  target/debug/examples/pipeline --jsonl 'select(.result == "ok") | .matches[] | .text' 'R52' 2
```

The last command reports byte offsets in decoded text and on the
original response line. Expect hits on records 0 and 2. The middle read
asks for a revision without that decision. Its refusal has no `matches`
array, so select successful public reads before traversing their text.
To inspect refusals, run the same requests through `pipe` alone.

`pipe` returns one response per LF-terminated request. It keeps the
client connection open between reads. End input at a line boundary.
Stop the station with Ctrl-C when finished.

## Record chosen reads

Supply one to 64 public reads of at most 1,024 bytes each, all ending
in LF. The recorder checks the complete list before connecting. A
missing revision takes the operator's local catalogue pin. An explicit
full lowercase Git ID stays as supplied, including when it produces a
refusal. A repeated read keeps its own place in the sequence.

```sh
read_table='{"action":"read","case":"membership","role":"table"}'
printf '%s\n' "$read_decision" "$read_table" "$read_decision" |
  "$scratch/station" record --server "$address" --catalog "$scratch/output" > "$scratch/reads.json" &&
  just replay "$scratch/reads.json" "$scratch/reads.html"
```

Each reply must match the local catalogue's exact encoding. A different
last passage, cancelled call or malformed request prevents the recorder
from emitting even the earlier steps. Only a complete result of at most
4 MiB reaches stdout. Check the exit status before using a redirected
file. The shell can create an empty file, and disk writes can fail.

The [joined test](test-exchange.md) also exercises optional synthetic
history and focus readers. Neither is eligible for this recording.
The station has no write, microphone, live review room or agent launch
operation. The disposable trial uses open loopback transport. It does
not establish authenticated per-viewer isolation.
