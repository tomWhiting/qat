#!/bin/sh
# Run the distributed binary with only its embedded examples and a disposable home.
set -eu
work=$(mktemp -d)
work=$(cd "$work" && pwd)
trap 'rm -rf "$work"' EXIT
trap 'exit 130' INT TERM
mkdir "$work/bin"
cp "$1" "$work/bin/assignments"
cd "$work"
export PATH="$PWD/bin:$PATH" HOME="$PWD/home"
unset CLAUDE_CONFIG_DIR LYX_HOME
mkdir "$HOME"
test "$(command -v assignments)" = "$PWD/bin/assignments"

assignments list > kinds
test "$(sort -u kinds | wc -l)" -eq 13
while IFS= read -r kind; do
    assignments example "$kind" > "$kind.json"
    assignments input "$kind" > "$kind.input"
    assignments render "$kind.json" > "$kind.md"
    assignments bind "$kind.json" > "$kind.schema"
    test -s "$kind.md"
    test -s "$kind.schema"
done < kinds
grep -q '^# ' plan.md
if assignments bind absent.json 2>/dev/null; then
    echo 'bound a missing brief' >&2
    exit 1
fi

assignments setup >/dev/null
profile="$HOME/.lyx/profiles/assignments-claude.nix"
grep -Fq 'harness = "claude-code";' "$profile"
test "$(find "$HOME" -type f)" = "$profile"
printf '\n# local change\n' >> "$profile"
cp "$profile" expected.nix
if assignments setup >/dev/null 2>&1; then
    echo 'second setup succeeded over a local edit' >&2
    exit 1
fi
cmp expected.nix "$profile"
echo 'Offline install passed for 13 briefs. Local profile edit preserved.'
