#!/bin/bash
# Peak memory and time for a Shell command that prints SIZE bytes, then for
# reading the recording back. Run from touchstone/ with a release `ts`:
#
#   history/research/output.sh target/release/ts 16777216 268435456 1073741824
#
# Peak is `/usr/bin/time -l` on macOS: the largest resident size of any
# process in the tree, so it covers ts, Bash, the command and Git.
# Histories are disposable, under target/output-research/.
set -u
TS=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
shift
BASE=$PWD/target/output-research/$(basename "$TS")-$$
LINE='the quick brown fox jumps over the lazy dog'

report() {
    awk -v what="$1" '/ real / {t=$1} /maximum resident set size/ {m=$1}
        END {printf "%-58s %6.2f s  peak %11d bytes (%.1f MiB)\n", what, t, m, m/1048576}' "$2"
}

for SIZE in "$@"; do
    export HOME=$BASE/$SIZE
    export TOUCHSTONE_HOME=$HOME/.touchstone
    unset TOUCHSTONE_HISTORY
    mkdir -p "$HOME" && cd "$HOME" || exit 1
    TOUCHSTONE_HISTORY=$("$TS" init < /dev/null)
    export TOUCHSTONE_HISTORY
    /usr/bin/time -l "$TS" shell \
        "{\"description\":\"Print $SIZE bytes\",\"command\":\"yes '$LINE' | head -c $SIZE\"}" \
        < /dev/null > receipt.json 2> time.txt
    report "shell prints $SIZE" time.txt
    echo "  receipt $(wc -c < receipt.json | tr -d ' ') bytes, Git directory $(du -sk "$TOUCHSTONE_HISTORY/.git" | cut -f1) KiB"
    MID=$((SIZE / 2))
    REF=$(grep -o '"ref":"[0-9a-f]*:stdout"' receipt.json | head -1 | cut -d'"' -f4)
    if [ -z "$REF" ]; then
        # No output reference. The one way to any byte is Follow of the result.
        RESULT=$(head -c 400 receipt.json | grep -o '"result":"[0-9a-f]*"' | cut -d'"' -f4)
        /usr/bin/time -l "$TS" follow "{\"description\":\"Read it back\",\"ref\":\"$RESULT\"}" \
            < /dev/null 2> time.txt | head -c 100 > /dev/null
        report "follow the result to reach 100 bytes of $SIZE" time.txt
        continue
    fi
    /usr/bin/time -l "$TS" read "$REF:$MID..$((MID + 100))" < /dev/null 2> time.txt > range.bin
    report "read 100 bytes at $MID" time.txt
    yes "$LINE" | head -c $((MID + 100)) | tail -c 100 | cmp - range.bin || echo "  RANGE DIFFERS"
    /usr/bin/time -l "$TS" follow "{\"description\":\"Range\",\"ref\":\"$REF:$MID..$((MID + 100))\"}" \
        < /dev/null 2> time.txt > /dev/null
    report "follow 100 bytes at $MID (recorded)" time.txt
    /usr/bin/time -l "$TS" read "$REF" < /dev/null 2> time.txt | cksum > sum.txt
    report "read all $SIZE into a pipe" time.txt
    yes "$LINE" | head -c "$SIZE" | cksum | cmp - sum.txt || echo "  WHOLE DIFFERS"
    # Without the plain copy the bytes come from the Git object.
    COPY=$TOUCHSTONE_HISTORY/.git/touchstone/outputs/${REF%%:*}
    mv "$COPY" "$COPY.aside"
    /usr/bin/time -l "$TS" read "$REF:$MID..$((MID + 100))" < /dev/null 2> time.txt | cmp - range.bin || echo "  RANGE DIFFERS"
    report "read 100 bytes at $MID from Git" time.txt
    /usr/bin/time -l "$TS" read "$REF" < /dev/null 2> time.txt | cksum | cmp - sum.txt || echo "  WHOLE DIFFERS"
    report "read all $SIZE from Git" time.txt
    mv "$COPY.aside" "$COPY"
done

# Twenty short commands in one history: the fixed cost of a call.
export HOME=$BASE/short
export TOUCHSTONE_HOME=$HOME/.touchstone
unset TOUCHSTONE_HISTORY
mkdir -p "$HOME" && cd "$HOME" || exit 1
TOUCHSTONE_HISTORY=$("$TS" init < /dev/null)
export TOUCHSTONE_HISTORY
export TS
/usr/bin/time -l bash -c 'for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do
    "$TS" shell "{\"description\":\"Short\",\"command\":\"printf hello\"}" < /dev/null > /dev/null; done' 2> time.txt
report "twenty calls printing five bytes" time.txt
rm -rf "$BASE"
