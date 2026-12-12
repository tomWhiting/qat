"""R8. Model terminal recovery in fresh private sessions, Python 3.11+."""
import os
import select
import signal
import subprocess
import sys
import termios

ENTER, LEAVE = b"\x1b[?1049h", b"\x1b[?1049l"
CASES = ("resume", "direct-loss", "renderer-loss", "owner-loss", "output-error")


def receive(fd, expected):
    data = b""
    while len(data) < len(expected):
        chunk = os.read(fd, len(expected) - len(data))
        assert chunk, (data, expected)
        data += chunk
    assert data == expected, (data, expected)


def owner(case, commands, events):
    os.setpgid(0, 0)
    os.write(events, b"ready")
    receive(commands, b"go")
    while True:
        assert os.tcgetpgrp(0) == os.getpgrp()
        original = termios.tcgetattr(0)
        trial = original.copy()
        trial[3] &= ~(termios.ICANON | termios.ECHO)
        termios.tcsetattr(0, termios.TCSANOW, trial)
        command = b""
        try:
            os.write(1, ENTER + str(termios.tcgetwinsize(1)[0]).encode())
            command = os.read(commands, 1)
            if command == b"r":
                # A renderer with no terminal descriptors. Report only after waitpid.
                gate, hold = os.pipe()
                pid = os.fork()
                if pid == 0:
                    for fd in (0, 1, 2, commands, hold):
                        os.close(fd)
                    os.write(events, b"detached")
                    os.close(events)
                    os.read(gate, 1)
                    os._exit(2)
                os.close(gate)
                try:
                    receive(commands, b"detached")
                    os.kill(pid, signal.SIGKILL)
                finally:
                    os.close(hold)
                    _, status = os.waitpid(pid, 0)
                assert os.waitstatus_to_exitcode(status) == -signal.SIGKILL
                os.write(events, b"reaped")
                receive(commands, b"finish")
        finally:
            try:
                if case == "output-error":
                    os.close(1)
                os.write(1, LEAVE)
            except OSError:
                if case != "output-error":
                    raise
                command = b"e"
            finally:
                termios.tcsetattr(0, termios.TCSANOW, original)
        if command != b"s":
            return {b"q": 0, b"r": 1, b"e": 2}[command]
        os.write(events, b"restored")
        receive(commands, b"resume")


def check(master, case):
    termios.tcsetwinsize(0, (5, 40))
    initial = termios.tcgetattr(0)
    read, send = os.pipe()
    events, write = os.pipe()
    pid = os.fork()
    if pid == 0:
        os.close(master)
        os.close(send)
        os.close(events)
        os._exit(owner(case, read, write))
    os.close(read)
    os.close(write)
    signal.signal(signal.SIGTTOU, signal.SIG_IGN)
    receive(events, b"ready")
    os.tcsetpgrp(0, pid)
    os.write(send, b"go")
    receive(master, ENTER + b"5")
    assert not termios.tcgetattr(0)[3] & termios.ICANON
    if case == "resume":
        os.write(send, b"s")
        receive(events, b"restored")
        os.kill(pid, signal.SIGSTOP)
        _, status = os.waitpid(pid, os.WUNTRACED)
        assert os.WIFSTOPPED(status)
        receive(master, LEAVE)
        os.tcsetpgrp(0, os.getpgrp())
        assert termios.tcgetattr(0)[3] & termios.ICANON
        initial[3] ^= termios.ECHO
        termios.tcsetattr(0, termios.TCSANOW, initial)
        termios.tcsetwinsize(0, (9, 60))
        os.tcsetpgrp(0, pid)
        os.kill(pid, signal.SIGCONT)
        os.write(send, b"resume")
        receive(master, ENTER + b"9")
    if case in ("renderer-loss", "owner-loss"):
        os.write(send, b"r")
        receive(events, b"detached")
        os.write(send, b"detached")
        receive(events, b"reaped")
    lost = case in ("direct-loss", "owner-loss")
    if lost:
        os.kill(pid, signal.SIGKILL)
    else:
        os.write(send, b"finish" if case == "renderer-loss" else b"q")
    _, status = os.waitpid(pid, 0)
    code = os.waitstatus_to_exitcode(status)
    assert code == (-signal.SIGKILL if lost else {"resume": 0, "renderer-loss": 1, "output-error": 2}[case])
    os.tcsetpgrp(0, os.getpgrp())
    if not lost and case != "output-error":
        receive(master, LEAVE)
    assert not select.select([master], [], [], 0)[0]
    if lost:
        assert not termios.tcgetattr(0)[3] & termios.ICANON
    else:
        # A canonical read clears Darwin's transient PENDIN bit (R2).
        os.write(master, b"ok\n")
        receive(0, b"ok\n")
        assert termios.tcgetattr(0) == initial
    return f"{case} exit={code} restored={not lost}"


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Assertions must be enabled")
    if len(sys.argv) == 1:
        for case in CASES:
            trial = subprocess.run([sys.executable, "-I", __file__, case],
                                   timeout=5, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE)
            print(trial.stdout.decode())
            trial.check_returncode()
    else:
        report = os.dup(1)
        master, slave = os.openpty()
        os.login_tty(slave)
        try:
            result = check(master, sys.argv[1])
            os.write(report, result.encode())
        except Exception:
            import traceback
            os.write(report, traceback.format_exc().encode())
            sys.exit(1)
