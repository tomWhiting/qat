# Shared POSIX trial, sourced by the platform launcher. No provider login.
welcome_id() {
    id=$(cat "$trial/welcome.id")
    case $id in *[!0-9a-f]*|'') die 'Invalid trial ID. Your files have not been changed.';; esac
    [ "${#id}" = 16 ] || die 'Invalid trial ID. Your files have not been changed.'
    printf '%s\n' "$id"
}
paths() {
    printf 'Roost: %s\nLonghand: %s\nTrial data: %s\n' "$bin/roost" "$bin/roost-longhand" "$trial"
    if [ -f "$trial/welcome.id" ]; then
        id=$(welcome_id)
        printf 'Welcome Markdown: %s/.touchstone/sessions/%s/prime\n' "$trial" "$id"
    else
        printf 'No welcome conversation yet. Start the trial to create a conversation.\n'
    fi
}
[ $# -le 1 ] || die 'Use --help for options.'
case ${1-} in
    -h|--help) echo 'Run without arguments for offline notes. --paths shows local folders. --check checks setup. --demo runs the simulator.'; exit;;
    --paths) paths; exit;;
    --check|--demo|'') ;;
    *) die 'Unknown option. Use --help for options.';;
esac
for file in "$bin/roost" "$bin/roost-longhand" "$root/bin/offline"; do
    [ -f "$file" ] && [ -x "$file" ] || die "Cannot execute $file. Extract the entire archive on an executable filesystem."
done
[ -x /usr/bin/id ] || die 'Roost requires /usr/bin/id (coreutils).'

if [ "${1-}" = --check ]; then
    printf '%s %s\n' "$os" "$arch"
    paths
    run --help >/dev/null 2>&1 || die 'Cannot run Roost here.'
    env -i HOME="$trial" PATH="$PATH" "$bin/roost-longhand" --help >/dev/null 2>&1 || die 'Cannot run Longhand here.'
    have_git || die 'Install Git for notes or use --demo for the terminal simulator.'
    git --version
    echo 'Ready for offline notes.'
    exit
fi
[ -t 0 ] && [ -t 1 ] || die 'Open a terminal to run Roost, or use --check to check setup.'
[ ! -L "$trial" ] || die "Expected an ordinary directory at $trial"
mkdir -p "$trial"
cd "$trial"
if [ "${1-}" = --demo ] || ! have_git; then
    if [ "${1-}" != --demo ]; then
        echo 'No Git found. The terminal simulator works without it; notes need Git.'
        echo 'Press Return to see the simulator, then Ctrl-D on an empty draft to leave.'
        read -r ignored
    fi
    trap 'run --demo stop --force >/dev/null 2>&1 || :' EXIT
    run demo 8
    exit
fi
session() { run --provider longhand "$@"; }
# Stop only the trial host, never another client or a busy turn.
if session list >/dev/null 2>&1; then
    echo 'Joining an existing trial. Save before closing your other window.'
else
    trap 'session stop >/dev/null 2>&1 || :' EXIT
fi
if [ -f welcome.id ]; then
    id=$(welcome_id)
    session open "$id"
else
    slot=$(session ask 'Show me how to try the editor.')
    # The slot can appear before Longhand publishes the conversation ID.
    count=0
    until repo=$(run longhand "$slot" path 2>/dev/null); do
        count=$((count+1))
        if [ "$count" -ge 60 ]; then
            session show "$slot" >&2
            exit 1
        fi
        sleep 0.1
    done
    id=$(basename "$(dirname "$repo")")
    tmp=$(mktemp "$trial/.welcome.XXXXXXXX")
    printf '%s\n' "$id" > "$tmp"
    mv "$tmp" welcome.id
    session attach "$slot"
fi
paths
