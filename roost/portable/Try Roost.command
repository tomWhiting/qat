#!/bin/sh
# Keep offline history separate from real projects and accounts.
set -eu
umask 077
unset CDPATH
export PATH=/usr/bin:/bin:/usr/sbin:/sbin:/usr/local/bin
die() { printf '%s\n' "$*" >&2; exit 1; }
case ${HOME-} in /*) ;; *) die 'Start from your own account with an absolute HOME.';; esac
root=$(cd -P "$(dirname "$0")" && pwd -P)
os=$(uname -s)
arch=$(uname -m)
[ "$os" = Darwin ] || die 'This download is for Apple Silicon Macs.'
bin="$root/bin"
trial="$HOME/Library/Application Support/Roost Tryout"
run() {
    env -i HOME="$trial" PATH="$PATH" TERM="${TERM:-xterm-256color}" LANG=en_US.UTF-8 \
        ROOST_DEVICE_DIR='' TOUCHSTONE_AGENT="$bin/offline" "$bin/roost" "$@"
}
have_git() {
    # /usr/bin/git can be a stub that opens a developer-tools installer.
    if ! xcode-select -p >/dev/null 2>&1; then
        if [ -x /opt/homebrew/bin/git ] || [ -x /usr/local/bin/git ]; then
            PATH=/opt/homebrew/bin:/usr/local/bin:$PATH
        else
            return 1
        fi
    fi
    git --version >/dev/null 2>&1
}
[ -r "$bin/trial.sh" ] || die 'Extract the entire Roost folder before running the trial.'
. "$bin/trial.sh"
