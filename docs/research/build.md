# Build experiments

[Research index](../research.md) · [Decision](../decisions.md#2026-12-13--d28--build-comparison)

Both experiments target the reader at `701495fed90de2bd661c5874a9a05192421e06d6`
before the Lodestone move. Apple M5 Pro, macOS 26.6.2 arm64, rustc 1.100.1
(20ddd0171), Cargo 1.100.1 (3acc79c0c). Other host load uncontrolled.

## Experiment R31

**Which edits cost a rebuild and which change the product?** Run the
[driver](../../research/cargo_baseline.py) from the repository root with
Python 3.12+ and a local sparse index covering the locked dependencies.

```sh
python3 -IB research/cargo_baseline.py 701495f --rounds 3
python3 -IB research/cargo_baseline.py 701495f --profile release --rounds 1
```

Each round builds a fresh Git archive and target directory offline with
two jobs, repository target flags and the selected profile. Each edit
starts from a rebuilt baseline. Alternate edit order between rounds. Read
rebuilt units from Cargo JSON. Time only the build. Verify redirected bytes,
status and diagnostics and hash the binary separately. CPU is user plus
system time. RSS is the invocation high-water value from wait4 in MiB.
Concurrent process footprints cannot be added from that value.

| Change | Rebuilt units | Dev wall ms median (range) | CPU ms | RSS MiB | Release wall ms | CPU ms | RSS MiB |
|---|---:|---:|---:|---:|---:|---:|---:|
| Clean | 9 | 2064 (1634–3561) | 2805 | 213.89 | 4831 | 5005 | 281.53 |
| No change | 0 | 38 (33–39) | 30 | 31.16 | 36 | 32 | 31.34 |
| Comment | 2 | 413 (343–608) | 556 | 157.89 | 4433 | 4383 | 281.41 |
| Private body | 2 | 501 (391–756) | 533 | 157.09 | 4638 | 4532 | 280.69 |
| Public signature | 2 | 582 (579–1179) | 891 | 200.28 | 4560 | 4486 | 281.88 |
| Two codegen units | 9 | 1231 (1030–1400) | 1649 | 281.05 | 4223 | 4915 | 285.19 |

Only the search library and executable rebuilt for each source edit and
restore. The comment and saturating-add edits reproduced the baseline
release SHA-256 `bdb2f0dfb23aa5846f0b47983b7be9bfb756550e36d35a682fe4fa8f228871fd`
at 585,280 bytes. A generic constructor changed the digest at the same
size. Codegen changed size to 585,296. Dev digests differed even after
restoration. Distinguish artifact equality, instruction equality and
observable behaviour. A single release run identifies a question for
incremental builds. It cannot rank build systems.

An empty Cargo home failed frozen resolution for proptest. The driver
seeded only the sparse index configuration and 16 metadata entries.
All 36 builds then succeeded without package archives. Dependency-free
production code still has a workspace resolution cost.

**After the move.** On the same host,
`python3 -IB research/cargo_baseline.py 7883de3 --rounds 1` repeated the
nine dev builds. The clean build took 1,721 ms for nine units. No change
took 32 ms and rebuilt none. The comment, private and public edits took
360, 350 and 559 ms. Each edit and restore rebuilt only lodestone-search
and qat. Codegen rebuilt all nine. The reader still excludes regex. This
single run checks graph membership. Timing comparisons need repeated trials.

## Experiment R32

**Can an isolated Lua D build catch a missing source?** Use the
[leaf driver](../../research/fuck2_leaf.py) with the native fork binary.
The measured executable had SHA-256
`71e9339307f6d80a82b9f7f403e9dc5d42aefa55938b102796a5c4877bf2c0db`
and build ID `d7f377bc60993a648af89692b148c672`.

```sh
checkout=$(mktemp -d)
git archive 701495f | tar -x -C "$checkout"
python3 -IB research/fuck2_leaf.py "$native_fuck2" "$checkout"
```

Keep the explicit cell in the driver. Before switching to generated
files, use the exact binary under test to initialise a scratch project,
load both generated rules and build the sample target. A template change
in source does not establish which templates an installed binary emits.

Cargo metadata supplies the leaf entry and edition. The scratch cell
declares the Rust inputs, invokes rustc for a test harness and uses local
execution without a persistent daemon or remote cache. Compare the exact
passing test names. All ten qat-index tests agreed. Adding a module canary
made eleven. Omitting tests.rs from the declared inputs while leaving it
on disk caused E0583 as required. Each successful build used one local
action. The driver ran the harness directly.

Repeating the driver against the tree committed as `7883de3` with the
same native binary reproduced the ten names, canary and E0583 failure.
This covers one dependency-free library. It establishes no speedup, fully
hermetic toolchain, native test discovery or incremental cache behaviour.
Next add a dependent library and binary. Pin compiler, SDK, environment,
profile and CPU identity. Compare a changed public signature, a private edit,
a restored input and a deliberately undeclared module. Require matching
tests and release behaviour before timing. A warm daemon comparison must
include startup, idle memory and wakeups as separate measurements.
