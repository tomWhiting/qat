"""N3. python3 -IB research/session_failures.py [revision] [--working-terminal]

Build one private Git snapshot with selected syscall results replaced. Each
case runs the executable on its own controlling PTY. --stock PATH runs just
the renderer and foreground cases against a supplied unmodified binary.
"""
import argparse
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import termios

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent / "tests")]
import key_replay
import pager


# One command per attempted attribute change. Log the mode in effect BEFORE
# the attempt so a refusal after a real mode change cannot become a no-op.
# . passes through, s refuses the set, r corrupts the readback, i and j
# interrupt either side of the set, h hands off the PTY during interruption.
BEFORE = r'''
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let index = N.fetch_add(1, Ordering::Relaxed);
        let script = std::env::var("ATTEMPTS").unwrap_or_default();
        let action = script.as_bytes().get(index).copied().unwrap_or(b'.');
        if !script.is_empty() {
            use std::io::Write;
            let mode = if Self::get(fd)?.local & abi::CANON_ECHO_SIGNAL == 0 { b'K' } else { b'C' };
            let mut log = std::fs::File::options().create(true).append(true).open("attempts")?;
            log.write_all(&[mode])?;
        }
        match action {
            b's' => return Err(io::Error::other("refused set")),
            b'i' => return Err(io::ErrorKind::Interrupted.into()),
            b'h' => {
                suspend()?;
                return Err(io::ErrorKind::Interrupted.into());
            }
            _ => (),
        }
'''

AFTER = r'''
        if action == b'j' { return Err(io::ErrorKind::Interrupted.into()); }
        let mut actual = Self::get(fd)?;
        if action == b'r' { actual.local ^= abi::CANON_ECHO_SIGNAL; }
'''


def instrument(root, working):
    src = Path("crates/qat-terminal/src")
    if working:
        # The owner's modules depend on the profile in lib.rs.
        for path in (HERE.parent / src).glob("*.rs"):
            shutil.copyfile(path, root / src / path.name)
    syscall = root / src / "sys.rs"
    anchor = "// SAFETY: self has native termios layout and lives through TCSANOW."
    key_replay.replace(syscall, anchor, BEFORE + anchor)
    key_replay.replace(syscall, "let mut actual = Self::get(fd)?;", AFTER)
    anchor = "fn transition(&mut self, mut bytes: &[u8]) -> io::Result<()> {"
    key_replay.replace(root / src / "owner.rs", anchor, anchor + r'''
        if bytes == ENTER && std::env::var_os("FAIL_ENTER").is_some() {
            self.tty.write_all(b"\x1b[?1049h")?;
            return Err(io::Error::other("refused enter"));
        }
        if bytes == LEAVE && std::env::var_os("FAIL_LEAVE").is_some() {
            return Err(io::Error::other("refused leave"));
        }''')


def observe_exit(trial, code, enters, leaves, raw):
    errors = trial.collect(code)
    assert (trial.trace.count(pager.ENTER), trial.trace.count(pager.LEAVE)) == (enters, leaves)
    state = termios.tcgetattr(1)
    assert bool(state[3] & termios.ICANON) != raw, (errors, state)
    if raw:
        # Deliberately unrecovered. Repair this private slave only after
        # recording the failure. pager.run checks the group and typeahead.
        os.tcsetpgrp(1, os.getpgrp())
        termios.tcsetattr(1, termios.TCSANOW, trial.original)
    return errors


def promote(script, log, failure=b""):
    with pager.run(pipe=True, mono=True, settings={"ATTEMPTS": script}) as trial:
        trial.child.stdin.write(pager.FOUR)
        trial.observe(lambda: b"four" in trial.trace)
        trial.child.stdin.write(b"five\n")
        trial.child.stdin.close()
        errors = observe_exit(trial, int(bool(failure)), 0, 0, script.endswith("s"))
        expected = pager.FOUR if failure else pager.FOUR + b"five\n"
        assert trial.trace.replace(b"\r\n", b"\n") == expected, trial.trace
    assert Path("attempts").read_bytes() == log
    if failure:
        primary, _, cleanup = errors.partition(b"terminal restoration also failed")
        assert b"terminal mode readback failed" in primary and failure in cleanup, errors


def quit_with(script, log, diagnostic=b"", leave=True):
    settings = {"ATTEMPTS": script}
    if not leave:
        settings["FAIL_LEAVE"] = "1"
    with pager.run("--paging=always", pipe=True, mono=True, settings=settings,
                   typeahead=b"kept\n") as trial:
        pager.active_pipe(trial)
        os.write(pager.master, b"qkept\n")
        errors = observe_exit(trial, int(bool(diagnostic)), 1, int(leave), script.endswith(("s", "i")))
        pager.reader_closed(trial)
    assert Path("attempts").read_bytes() == log
    assert diagnostic in errors, errors
    if not leave:
        assert b"refused leave" in errors, errors


def partial_enter():
    # Real alternate-screen change, failure before cursor hide or renderer.
    with pager.run("--paging=always", pipe=True, settings={"FAIL_ENTER": "1"}) as trial:
        errors = observe_exit(trial, 1, 1, 1, False)
        assert b"refused enter" in errors, errors
        assert trial.trace == pager.ENTER + b"\x1b[0m\x1b[?25h" + pager.LEAVE, trial.trace
        pager.reader_closed(trial)


def handoff():
    # Suppress the one retry if the shell owns the terminal by then.
    # An incorrect third attempt gets logged and refused before tcsetattr.
    with pager.run("--paging=always", pipe=True, mono=True, settings={"ATTEMPTS": ".hs"},
                   typeahead=b"kept\n") as trial:
        pager.active_pipe(trial)
        os.write(pager.master, b"qkept\n")
        trial.observe(lambda: pager.LEAVE in trial.trace)
        trial.wait_stopped()
        os.tcsetpgrp(1, os.getpgrp())
        os.kill(trial.child.pid, signal.SIGCONT)
        errors = observe_exit(trial, 1, 1, 1, True)
        pager.reader_closed(trial)
    assert Path("attempts").read_bytes() == b"CK"
    assert b"interrupted" in errors and b"lost terminal foreground before restoration" in errors, errors


STOCK = {"renderer": pager.renderer_lost, "foreground": pager.foreground_lost}
CASES = dict(STOCK,
             refused=lambda: promote("s.", b"CC"),
             partial=lambda: promote("r.", b"CK"),
             rollback=lambda: promote("ri.", b"CKK"),
             unverified=lambda: promote("rs", b"CK", b"refused set"),
             stale_readback=lambda: promote("rr", b"CK", b"terminal mode readback failed"),
             partial_enter=partial_enter,
             retry_set=lambda: quit_with(".i.", b"CKK"),
             retry_read=lambda: quit_with(".j.", b"CKC"),
             exhausted=lambda: quit_with(".ii", b"CKK", b"interrupted"),
             handoff=handoff,
             screen=lambda: quit_with("..", b"CK", b"refused leave", False),
             combined=lambda: quit_with(".s", b"CK", b"refused set", False))


def run(binary, cases):
    failed = []
    for case in cases:
        print(case, flush=True)
        result = subprocess.run([sys.executable, "-IB", __file__, "--trial", case, str(binary)])
        if result.returncode:
            failed.append(case)
    if failed:
        raise SystemExit(f"Failed: {', '.join(failed)}")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run with assertions enabled")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("revision", nargs="?", default="HEAD")
    parser.add_argument("--working-terminal", action="store_true")
    parser.add_argument("--stock", type=Path)
    parser.add_argument("--trial", choices=CASES, help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.trial:
        pager.ensure_nonleader()
        sys.argv[1:] = [args.revision, "--require-device"]
        pager.suite(CASES[args.trial])
    elif args.stock:
        run(args.stock, STOCK)
    else:
        with tempfile.TemporaryDirectory() as directory:
            binary = key_replay.build(Path(directory), args.revision, instrument, args.working_terminal)
            run(binary, CASES)
