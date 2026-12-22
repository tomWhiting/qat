# The heap ban in clippy.toml binds what ships. Tests may allocate.
test_heap := "-A clippy::disallowed_types -A clippy::disallowed_macros -A clippy::disallowed_methods"

verus_version := "0.2026.11.29.f823b28"
kani_version := "0.68.0"
verus := home_directory() / ".verus" / verus_version / "verus"
verus_args := "src/main.rs --edition=2024 --crate-type bin --crate-name qat --no-cheating"

# Must pass before every commit.
check: lint test check-roost check-touchstone check-responses-touchstone
    cd touchstone && cargo build --offline --locked -p touchstone-tools
    python3 -IB roost/tests/touchstone_native.py touchstone/target/debug/ts
    python3 -IB roost/tests/touchstone_keep.py touchstone/target/debug/ts
    cd touchstone && cargo build --release --offline --locked -p touchstone-tools
    python3 -IB roost/tests/touchstone_upgrade.py touchstone/target/release/ts
    python3 -IB roost/tests/touchstone_providers.py

# Listen to the clipboard through Haiku, or use "just listen read FILE" locally.
[positional-arguments]
listen *args:
    @cargo run --quiet --locked --release --manifest-path kks-reader/Cargo.toml -- "$@"

# The standalone speech reader exercises mpv with a null output device.
check-listener:
    cd kks-reader && cargo fmt --all && cargo test --locked --offline -j1 -- --test-threads=1

# Fast allocation guard plus R70 physical footprint and latency on macOS.
[positional-arguments]
bench-switches *before:
    mkdir -p target
    TMPDIR="$PWD/target" cargo nextest run --locked --offline -p qat --bin qat --no-tests=fail -E 'test(=pager::interaction::switches::file_switches_reuse_the_first_page)'
    TMPDIR="$PWD/target" cargo build --locked --offline --release -p qat
    TMPDIR="$PWD/target" python3 -IB research/switches.py "$@" target/release/qat

# Everything, slowest last.
all: check prove mutants

# Show unresolved product and verification cases without building.
gaps:
    python3 -IB tests/progress.py --open

[private]
boundaries:
    python3 -IB tests/boundaries.py

lint: boundaries
    cargo fmt --all
    python3 -IB tests/progress.py
    cargo clippy --locked --workspace
    cargo clippy --locked --workspace --all-targets -- {{ test_heap }}

test:
    cargo nextest run --locked --workspace

# Check the isolated history and dispatch contracts without launching a provider.
[working-directory: 'touchstone']
check-touchstone: boundaries
    cargo fmt --all --check
    cargo clippy --workspace --offline --locked -- -D warnings
    cargo clippy --workspace --all-targets --offline --locked -- -D warnings {{ test_heap }}
    cargo test --workspace --offline --locked

# Keep the pipe-only worker separate from ordinary concurrent builds.
check-responses-touchstone:
    @if [ "$(uname -s)" = Darwin ]; then \
        set -e; \
        cargo test --manifest-path touchstone/Cargo.toml --offline --locked -p touchstone-tools --profile responses-fixture --features responses-fixture --test responses --test agent_routes; \
        worker="$PWD/touchstone/target/responses-fixture/ts"; \
        test "$("$worker" --check-responses-fixture)" = pipe-only; \
        TOUCHSTONE_TS="$worker" cargo test --manifest-path roost/Cargo.toml --offline --locked -p roost-providers --test responses -- --ignored; \
        cargo build --manifest-path roost/Cargo.toml --offline --locked --release -p roost; \
        python3 -IB roost/tests/touchstone_timeline.py "$worker"; \
    fi

# Check the standalone Roost workspace and exercise release binaries with local peers.
[working-directory: 'roost']
check-roost: boundaries
    cargo fmt --all --check
    python3 -IB harness/generate/test_generate.py
    cargo clippy --workspace --offline --locked -- -D warnings
    cargo clippy --workspace --all-targets --offline --locked -- -D warnings {{ test_heap }}
    cargo test --workspace --offline --locked
    cargo build --release --offline --locked -p roost -p roost-plugins
    python3 -IB tests/check.py

# Check claims and replay with all cited Git objects, including the later report.
claims:
    #!/usr/bin/env bash
    set -euo pipefail
    output=${CARGO_TARGET_DIR:-target}
    cargo build --locked -j1 -p ops-bench --example claims --target-dir "$output"
    "$output/debug/examples/claims"
    python3 -IB ops-bench/tests/restart.py "$output/debug/examples/claims"

# Check the pinned Ops Bench investigations without touching the review room.
evidence: claims
    #!/usr/bin/env bash
    set -euo pipefail
    output=${CARGO_TARGET_DIR:-target}
    cargo build --locked -j1 -p ops-bench --bin ops-bench --example evidence --target-dir "$output"
    "$output/debug/examples/evidence"
    scratch=$(mktemp -d)
    trap 'rm -rf -- "$scratch"' EXIT
    "$output/debug/ops-bench" > "$scratch/review.html"
    python3 -IB ops-bench/tests/review.py "$scratch/review.html"
    "$output/debug/ops-bench" --chronicle "$scratch/chronicle"
    python3 -IB ops-bench/tests/chronicle.py "$scratch/chronicle"

# Round-trip pinned evidence through isolated Haematite and Liminal processes.
station mono="../../projects/ablative-mono" recording="":
    python3 -IB ops-bench/liminal/trial.py {{quote(mono)}} {{quote(recording)}}

# Build and check the pinned Lodestone query caller outside both checkouts.
haematite-query scratch mono="../../projects/ablative-mono":
    python3 -IB ops-bench/haematite/trial.py {{quote(mono)}} {{quote(scratch)}} --query-only

# Revisit a recorded public exchange offline. Both paths belong to the caller.
replay recording output:
    node ops-bench/review/trace.mjs {{quote(recording)}} {{quote(output)}}

# Check the UI without a browser, installing packages or emitting JavaScript.
ui:
    tsc -p ops-bench
    for file in ops-bench/review/bridge.js ops-bench/review/*.mjs ops-bench/tests/*.mjs; do node --check "$file" || exit 1; done
    for test in ops-bench/tests/*.ts; do node "$test" || exit 1; done

# Exercise public interactions against scratch rooms and browser profiles.
review chromium: ui
    node ops-bench/tests/review-server.mjs
    node ops-bench/tests/recording-room.mjs
    node ops-bench/tests/delivery.mjs
    node ops-bench/tests/room-delivery.mjs "{{chromium}}"
    node ops-bench/tests/trace-view.mjs "{{chromium}}"
    node ops-bench/tests/review-trace.mjs "{{chromium}}"
    node ops-bench/tests/voice-host.mjs "{{chromium}}"
    node ops-bench/tests/toolbar.mjs "{{chromium}}"
    node ops-bench/tests/private-voice.mjs "{{chromium}}"
    node ops-bench/tests/walk-controls.mjs "{{chromium}}"
    node ops-bench/tests/walk-browser.mjs "{{chromium}}"
    node ops-bench/tests/live.mjs "{{chromium}}"

# Require ordinary controlling-terminal access for the shipping executable.
release-pty:
    #!/usr/bin/env bash
    set -euo pipefail
    output=${CARGO_TARGET_DIR:-target}
    cargo build --release --locked --target-dir "$output"
    for suite in pager search table records pretty detail; do
        python3 -IB "tests/$suite.py" "$output/release/qat" --require-device
    done
    cargo build --release --locked --target-dir "$output" -p qat-terminal --examples
    for example in byte prompt scratch; do
        python3 -IB "tests/$example.py" "$output/release/examples/$example" --require-device
    done

prove: kani verus

# Model-check every `#[kani::proof]` harness, up to its bounds.
kani:
    cargo kani --workspace

# Use the verified libraries when checking the executable.
verus: (verify "summary")

# Include only workspace functions in the verification report.
verified: (verify "functions")

[private]
verify report: verus-cfg
    #!/usr/bin/env bash
    set -euo pipefail
    work="$(mktemp -d)"
    trap 'rm -rf "$work"' EXIT
    prove() {
        if [[ '{{ report }}' == functions ]]; then
            {{ quote(verus) }} "$@" --output-json | jq -r '."func-details" | keys[] | select(test("^(qat|qat_source|qat_view)::"))'
        else
            {{ quote(verus) }} "$@"
        fi
    }
    deps=()
    for package in source view; do
        name="qat_$package"
        prove "crates/qat-$package/src/lib.rs" --edition=2024 --crate-type lib --crate-name "$name" --no-cheating --compile --out-dir "$work" --export "$work/$name.vir"
        deps+=(--extern "$name=$work/lib$name.rlib" --import "$name=$work/$name.vir")
    done
    # Build dependencies without specs with the compiler bundled with Verus.
    for package in index session table terminal; do
        rustc +1.100.0 --edition=2024 "crates/qat-$package/src/lib.rs" --crate-type lib --crate-name "qat_$package" --out-dir "$work"
        deps+=(--extern "qat_$package=$work/libqat_$package.rlib")
    done
    for package in json regex search; do
        rustc +1.100.0 --edition=2024 "lodestone/crates/lodestone-$package/src/lib.rs" --crate-type lib --crate-name "lodestone_$package" --out-dir "$work"
        deps+=(--extern "lodestone_$package=$work/liblodestone_$package.rlib")
    done
    rustc +1.100.0 --edition=2024 lodestone/crates/lodestone-jq/src/lib.rs --crate-type lib --crate-name lodestone_jq --extern "lodestone_json=$work/liblodestone_json.rlib" --out-dir "$work"
    deps+=(-L "dependency=$work" --extern "lodestone_jq=$work/liblodestone_jq.rlib")
    prove {{ verus_args }} "${deps[@]}"

# A surviving mutant is behaviour no test pins down.
mutants:
    cargo mutants --workspace

# Install the test runner for just check.
setup-check:
    cargo install --locked cargo-nextest@0.9.146

# Install all development tools once per machine.
setup: proof-tools setup-check
    cargo install --locked cargo-mutants@27.1.0

# Code behind `verus_only` never ships, so it may add specs and proofs, never behaviour.
[private]
verus-cfg:
    #!/usr/bin/env bash
    set -euo pipefail
    find src crates lodestone/crates -name '*.rs' -print0 | xargs -0 awk '
        function bad() {
            printf "%s:%d: verus_only may gate only verus_spec, verus_verify, use vstd, verus!, proof! and proof_decl!\n", FILENAME, FNR
            failed = 1
        }
        gated { gated = 0; if ($0 !~ /^[ \t]*(use vstd::|verus! \{|proof! \{|proof_decl! \{)/) bad() }
        !/verus_only/ { next }
        /^#!\[cfg_attr\(verus_only, feature\(proc_macro_hygiene\)\)\]$/ { next }
        /^[ \t]*#\[cfg_attr\(verus_only, verus_(spec|verify)[()]/ { next }
        /^[ \t]*#\[cfg\(verus_only\)\]$/ { gated = 1; next }
        { bad() }
        END { exit failed }
    '

# SHA-256 from verus-lang/verus release/<version> and model-checking/kani kani-<version>.
[private]
proof-tools:
    #!/usr/bin/env bash
    set -euo pipefail
    host=$(rustc -vV | awk '$1 == "host:" {print $2}')
    case "$host" in
        aarch64-apple-darwin)
            platform=arm64-macos
            verus_sha=ba1f2414ad310b244e5ce69d92346cce69f63d03a3ebb74e452f5e064335e45d
            kani_sha=a5d39a5d5e748253a553aa62f295c6c397287927a28e5e32691d7ff2eda0c398 ;;
        x86_64-apple-darwin)
            platform=x86-macos
            verus_sha=41e7fc6f9b479404c2b62eaaa3ba3ea818e0b5aa7841afb51cafc5419f2d989c
            kani_sha=b1367f694c1350abcae133701f78b3be3fd6e9beb66681a22ea0bcac0cc34808 ;;
        aarch64-unknown-linux-gnu)
            platform=arm64-linux
            verus_sha=04d4734090552428266cf1b15435f0b604603c4b9ec02dbb1dd1120e62bc3e09
            kani_sha=0042d2688bf1550270def4a79c96aaeea138631818cb4ab5480120f2d51a942c ;;
        x86_64-unknown-linux-gnu)
            platform=x86-linux
            verus_sha=1cb9ec46bb68674a46697f1abb50b2471eda7bd91604cc5fca616821678acb16
            kani_sha=32e2b484d73ede0bbf64a2cf0879c4259422497d8aec4ee67d448de9ae7843d3 ;;
        *) echo "No pinned proof tools for $host" >&2; exit 1 ;;
    esac
    dest=$(dirname {{ quote(verus) }})
    mkdir -p "$(dirname "$dest")"
    tmp=$(mktemp -d "$(dirname "$dest")/.setup.XXXXXXXX")
    trap 'rm -rf "$tmp"' EXIT
    sha=(shasum -a 256)
    if command -v sha256sum >/dev/null; then sha=(sha256sum); fi
    fetch() {
        curl -q --proto '=https' -fsSL -o "$tmp/$1" "$2"
        printf '%s  %s\n' "$3" "$tmp/$1" | "${sha[@]}" -c -
    }
    rustup toolchain install 1.100.0 --profile minimal --no-self-update
    if [[ ! -x "$dest/verus" ]]; then
        if [[ -e "$dest" ]]; then echo "Incomplete Verus installation at $dest" >&2; exit 1; fi
        fetch verus.zip "https://github.com/verus-lang/verus/releases/download/release/{{ verus_version }}/verus-{{ verus_version }}-$platform.zip" "$verus_sha"
        unzip -q "$tmp/verus.zip" -d "$tmp"
        test -x "$tmp/verus-$platform/verus"
        mv "$tmp/verus-$platform" "$dest"
    fi
    cargo install --locked kani-verifier@{{ kani_version }}
    if [[ ! -x "${KANI_HOME:-$HOME/.kani}/kani-{{ kani_version }}/bin/kani-driver" ]]; then
        fetch kani.tar.gz "https://github.com/model-checking/kani/releases/download/kani-{{ kani_version }}/kani-{{ kani_version }}-$host.tar.gz" "$kani_sha"
        cargo kani setup --use-local-bundle "$tmp/kani.tar.gz"
    fi

# Evaluate the editable assignment catalogue directly.
[positional-arguments]
assignments *args:
    @ops-bench/assignments/assignments "$@"

# Use this checkout's Nix definitions from any project.
install-assignments:
    mkdir -p "$HOME/.local/bin"
    ln -sfn "$PWD/ops-bench/assignments/assignments" "$HOME/.local/bin/assignments"

check-assignments:
    @cd ops-bench/assignments && sh smoke.sh

# Run one headless Lyx assignment and an optional separate review.
[positional-arguments]
dispatch +args:
    @ops-bench/assignments/assignments dispatch "$@"
