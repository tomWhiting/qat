#!/bin/sh
# An unsupported construct blocks only what depends on it, and the findings say
# where it is. The overlay adds one method with a required RegExp member to the
# pinned Resend SDK and its specification.
#
# Passes when, with the overlay: every other operation still compiles and
# passes replay and fixtures; only the files of the touched module change; and
# the findings name the root, its range, the specification entry, an
# implementation reference and the command to reproduce it.
set -eu
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fail() {
    echo "isolation: $1" >&2
    exit 1
}

node gen/cli.ts check resend --out "$work/base" >"$work/base.log" || fail "the unchanged API does not pass: $(tail -1 "$work/base.log")"
node gen/cli.ts check resend --overlay unsupported-construct --out "$work/with" >"$work/with.log" || fail "an unaffected operation stopped passing: $(tail -1 "$work/with.log")"
grep -q "replay 1509/1509 cases pass" "$work/with.log" || fail "the replayed cases changed: $(tail -1 "$work/with.log")"
for tree in base with; do
    cargo run --quiet --offline --release --manifest-path report/Cargo.toml -- "$work/$tree"
done

changed=$(diff -rq -x target -x Cargo.lock "$work/base" "$work/with" | sed -e "s#$work/[a-z]*/##g" -e "s#$work/##g" | LC_ALL=C sort)
expected=$(LC_ALL=C sort <<'LIST'
Files FINDINGS.md and FINDINGS.md differ
Files PROVENANCE and PROVENANCE differ
Files coverage.json and coverage.json differ
Files ledger.json and ledger.json differ
Files src/ops/emails/mod.rs and src/ops/emails/mod.rs differ
Files src/types/emails/mod.rs and src/types/emails/mod.rs differ
Only in src/types/emails: emails.rs
LIST
)
[ "$changed" = "$expected" ] || fail "files changed beyond the touched module:
$changed"

findings="$work/with/FINDINGS.md"
for line in \
    'Root: unsupported type lib:RegExp in `MatchEmailOptions.pattern` at `src/emails/emails.ts:5:3-5:19`' \
    '`emails.match#0` (`Emails.match`) at `src/emails/emails.ts:' \
    'Specification, by the path text: `POST /emails/match` at `/paths/~1emails~1match/post`' \
    'Implementation: `src/resend.ts:' \
    "Reproduce: \`node gen/cli.ts explain resend 'emails.match#0' --overlay unsupported-construct\`" \
    'types::emails::emails::MatchEmailOptions'; do
    grep -qF -- "$line" "$findings" || fail "the findings lack: $line"
done
grep -qF '"id":"emails.match#0","disposition":"gap"' "$work/with/coverage.json" || fail "coverage does not list the operation as a gap"
echo "isolation: ok (1 operation blocked, 1509 replayed cases and all fixtures pass beside it)"
