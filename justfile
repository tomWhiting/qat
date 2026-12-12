# The heap ban in clippy.toml binds what ships. Tests may allocate.
test_heap := "-A clippy::disallowed_types -A clippy::disallowed_macros -A clippy::disallowed_methods"

verus_version := "0.2026.11.29.f823b28"
verus_sha256 := "ba1f2414ad310b244e5ce69d92346cce69f63d03a3ebb74e452f5e064335e45d"
verus := home_directory() / ".verus" / verus_version / "verus"
verus_args := "src/main.rs --edition=2024 --crate-type bin --crate-name qat --no-cheating"
source_args := "crates/qat-source/src/lib.rs --edition=2024 --crate-type lib --crate-name qat_source --no-cheating"

# Must pass before every commit.
check: lint test

# Everything, slowest last.
all: check prove mutants

lint:
    cargo fmt --all
    cargo clippy --locked --workspace
    cargo clippy --locked --workspace --all-targets -- {{ test_heap }}

test:
    cargo nextest run --locked --workspace

prove: kani verus

# Model-check every `#[kani::proof]` harness, up to its bounds.
kani:
    cargo kani --workspace

# The two crates with Verus specs share the same checked dependency build.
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
            "{{ verus }}" "$@" --output-json | jq -r '."func-details" | keys[] | select(test("^(qat|qat_source)::"))'
        else
            "{{ verus }}" "$@"
        fi
    }
    prove {{ source_args }} --compile --out-dir "$work" --export "$work/qat_source.vir"
    # Match the compiler bundled with Verus. The view has no Verus specs.
    rustc +1.100.0 --edition=2024 crates/qat-view/src/lib.rs --crate-type lib --crate-name qat_view --out-dir "$work"
    for package in search session terminal; do
        rustc +1.100.0 --edition=2024 "crates/qat-$package/src/lib.rs" --crate-type lib --crate-name "qat_$package" --out-dir "$work"
    done
    prove {{ verus_args }} --extern qat_search="$work/libqat_search.rlib" --extern qat_session="$work/libqat_session.rlib" --extern qat_terminal="$work/libqat_terminal.rlib" --extern qat_source="$work/libqat_source.rlib" --import qat_source="$work/qat_source.vir" --extern qat_view="$work/libqat_view.rlib"

# A surviving mutant is behaviour no test pins down.
mutants:
    cargo mutants --workspace

# Once per machine.
setup: verus-install
    cargo install --locked cargo-nextest@0.9.146 cargo-mutants@27.1.0 kani-verifier@0.68.0
    cargo kani setup

# Code behind `verus_only` never ships, so it may add specs and proofs, never behaviour.
[private]
verus-cfg:
    #!/usr/bin/env bash
    set -euo pipefail
    find src crates -name '*.rs' -print0 | xargs -0 awk '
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

# Verus is a prebuilt bundle that needs Rust 1.100.0 beside it. This fetches the arm64 macOS one.
[private]
verus-install:
    #!/usr/bin/env bash
    set -euo pipefail
    [ -x '{{ verus }}' ] && exit 0
    dest="$(dirname '{{ verus }}')"
    tmp="$(mktemp -d)"
    curl -fsSL -o "$tmp/verus.zip" "https://github.com/verus-lang/verus/releases/download/release/{{ verus_version }}/verus-{{ verus_version }}-arm64-macos.zip"
    echo "{{ verus_sha256 }}  $tmp/verus.zip" | shasum -a 256 -c -
    unzip -q "$tmp/verus.zip" -d "$tmp"
    mkdir -p "$(dirname "$dest")"
    mv "$tmp/verus-arm64-macos" "$dest"
    rustup toolchain install 1.100.0 --profile minimal
