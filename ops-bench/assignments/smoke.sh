#!/bin/sh
# Exercise the editable package, including an out-of-tree kind. No provider calls.
set -eu
root=$PWD
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
nix-instantiate --eval --strict --json test.nix > "$work/examples.json"
jq -e 'all(.[]; all(.[]; .))' "$work/examples.json" >/dev/null

# A fresh install without this checkout on PATH.
cp -R "$root" "$work/package"
cd "$work"
export HOME="$PWD/home"
export PATH="$HOME/.local/bin:$PATH"
unset LYX_HOME CLAUDE_CONFIG_DIR ASSIGNMENTS_CONFIG
mkdir -p "$HOME/.local/bin"
ln -s "$PWD/package/assignments" "$HOME/.local/bin/assignments"
assignments setup >/dev/null
profile="$HOME/.lyx/profiles/assignments-claude.nix"
printf '\n# local edit\n' >> "$profile"
cp "$profile" expected
if assignments setup >/dev/null 2>&1; then exit 1; fi
cmp expected "$profile"

cp package/example-config.nix team.nix
export ASSIGNMENTS_CONFIG="$PWD/team.nix"
assignments example review-portability > brief.json
assignments request brief.json > request.json
jq -e '.schema.properties.responses.required == ["J1"]' request.json >/dev/null
sed 's/on another machine/on a new laptop/' team.nix > changed.nix
ASSIGNMENTS_CONFIG="$PWD/changed.nix" assignments bind brief.json |
    jq -e '.properties.responses.properties.J1.properties.assessment.description | contains("new laptop")' >/dev/null

# A substitute records what Lyx was asked to run. Exercise failure before review.
cat > "$HOME/.local/bin/lyx" <<'EOF'
#!/bin/sh
set -eu
test "$1" = dispatch && test "$2" = --headless || exit 1
while [ "$1" != --schema ]; do shift; done
printf '%s\n' "$2" >> calls
test ! -f refuse || exit 2
case $(wc -l < calls | tr -d ' ') in
    1) kind=plan ;;
    2) kind=review-intent ;;
    *) exit 1 ;;
esac
jq '{session:"fixture",result:.}' "package/pairs/$kind/result.json"
EOF
chmod +x "$HOME/.local/bin/lyx"
pair() { assignments dispatch package/pairs/plan/task.json "$1" --review package/pairs/review-intent/task.json; }
pair run >/dev/null
jq -es 'length == 2 and .[0].properties.responses.required[0] == "S1" and .[1].properties.responses.required[0] == "V1"' calls >/dev/null
jq -e '.context[-1].content | fromjson | .task.kind == "plan" and has("result")' run/review/task.json >/dev/null
touch refuse
if pair failed >/dev/null 2>&1; then exit 1; fi
test ! -e failed/review
jq -e '.status == "failed"' failed/work/run.json >/dev/null
echo 'Catalogue, Markdown, local extension, handoff and refused launch passed.'
