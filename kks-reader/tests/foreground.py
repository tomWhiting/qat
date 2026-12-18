"""Shared foreground PTY and trace checks for the native reader."""
import codecs, fcntl, json, os, re, select, shutil, signal, struct, subprocess, sys, tempfile, termios, time

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE = os.path.join(HERE, "target", "debug", "kks-reader")


class Screen:
    """Just enough of a terminal: addresses, erase, scroll, inverse."""

    def __init__(self, rows, cols):
        self.resize(rows, cols)
        self.decoder = codecs.getincrementaldecoder("utf-8")("replace")
        self.pending = ""
        self.modes = set()

    def resize(self, rows, cols):
        self.rows, self.cols = rows, cols
        self.grid = [[(" ", False)] * cols for _ in range(rows)]
        self.r = self.c = 0
        self.inv = False

    def feed(self, data):
        text = self.pending + self.decoder.decode(data)
        i = 0
        while i < len(text):
            ch = text[i]
            if ch == "\x1b":
                m = re.match(r"\x1b\[([?<]?)([0-9;]*)([A-Za-z])", text[i:])
                if not m:
                    if len(text) - i < 24:
                        break  # an incomplete sequence: wait for the rest
                    i += 1
                    continue
                self.csi(*m.groups())
                i += m.end()
            elif ch == "\n":
                self.r = min(self.r + 1, self.rows - 1)
                i += 1
            elif ch == "\r":
                self.c = 0
                i += 1
            else:
                if self.r < self.rows and self.c < self.cols:
                    self.grid[self.r][self.c] = (ch, self.inv)
                self.c += 1
                i += 1
        self.pending = text[i:]

    def csi(self, private, params, final):
        nums = [int(p) if p else 0 for p in params.split(";")] if params else []
        if private == "?":
            (self.modes.add if final == "h" else self.modes.discard)(params)
        elif final == "H":
            self.r = (nums[0] - 1) if nums else 0
            self.c = (nums[1] - 1) if len(nums) > 1 else 0
        elif final == "J":
            self.grid = [[(" ", False)] * self.cols for _ in range(self.rows)]
        elif final == "K":
            # A frame painted for the previous size can still be in flight.
            if self.r < self.rows:
                self.grid[self.r] = [(" ", False)] * self.cols
        elif final == "S":
            self.grid = self.grid[1:] + [[(" ", False)] * self.cols]
        elif final == "T":
            self.grid = [[(" ", False)] * self.cols] + self.grid[:-1]
        elif final in ("L", "M") and 0 <= self.r < self.rows:
            for _ in range(min(self.rows, (nums or [1])[0] or 1)):
                blank = [(" ", False)] * self.cols
                if final == "M":
                    self.grid.pop(self.r)
                    self.grid.append(blank)
                else:
                    self.grid.insert(self.r, blank)
                    self.grid.pop()
            self.c = 0
        elif final == "m":
            for n in nums or [0]:
                if n == 7:
                    self.inv = True
                elif n in (0, 27):
                    self.inv = False

    def line(self, r):
        return "".join(ch for ch, _ in self.grid[r]).rstrip()

    def lines(self):
        return [self.line(r) for r in range(self.rows)]

    def inverse(self):
        return " ".join(
            "".join(ch for ch, inv in row if inv) for row in self.grid if any(inv for _, inv in row)
        )

    def dump(self):
        return "\n".join(f"{r + 1:2}|{line}" for r, line in enumerate(self.lines()))


class Session:
    def __init__(self, argv, rows=30, cols=100, path="/nonexistent-bin"):
        self.master, self.slave = os.openpty()
        fcntl.ioctl(self.slave, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
        self.screen = Screen(rows, cols)
        self.raw = b""
        self.status = None
        self.report = tempfile.mktemp(prefix="kks-pty-report-")
        self.pid = os.fork()
        if self.pid == 0:
            # A small session leader that outlives the reader, so terminal
            # settings and leftover processes can be read after it exits.
            os.setsid()
            fcntl.ioctl(self.slave, termios.TIOCSCTTY, 0)
            for fd in (0, 1, 2):
                os.dup2(self.slave, fd)
            os.close(self.master)
            os.close(self.slave)
            before = termios.tcgetattr(0)
            # No pbpaste, claude, koko or mpv can be found unless a test names one.
            env = {"TERM": "xterm-256color", "PATH": path, "HOME": "/nonexistent"}
            env["TMPDIR"] = tempfile.gettempdir()
            kid = os.fork()
            if kid == 0:
                os.execve(argv[0], argv, env)
            _, st = os.waitpid(kid, 0)
            after = termios.tcgetattr(0)
            listing = subprocess.run(["ps", "-axo", "pid=,pgid=,command="], capture_output=True, text=True)
            ps = listing.stdout
            left = [
                l.strip() for l in ps.splitlines()
                if len(l.split()) > 2 and l.split()[1] == str(os.getpgrp())
                and int(l.split()[0]) != os.getpid() and "ps -axo" not in l
            ]
            # Returning to canonical input sets PENDIN in the line discipline.
            # qat-terminal's own readback excludes that one bit, and so does this.
            pendin = getattr(termios, "PENDIN", 0x20000000)
            names = ["iflag", "oflag", "cflag", "lflag", "ispeed", "ospeed", "cc"]
            differ = [f"{n}: {b!r} -> {a!r}" for n, b, a in zip(names, before, after) if b != a]
            masked = [list(before), list(after)]
            for m in masked:
                m[3] &= ~pendin
            with open(self.report, "w") as f:
                json.dump({"exit_status": os.waitstatus_to_exitcode(st), "termios_restored": masked[0] == masked[1],
                           "termios_raw_differences": differ,
                           "processes_left_in_group": left, "ps_exit": listing.returncode,
                           "ps_listed_self": any(l.split()[0] == str(os.getpid()) for l in ps.splitlines() if l.split())}, f)
            os._exit(0)
        self.argv = argv

    def pump(self, seconds=0.05):
        end = time.time() + seconds
        while True:
            left = end - time.time()
            ready, _, _ = select.select([self.master], [], [], max(left, 0))
            if ready:
                try:
                    data = os.read(self.master, 65536)
                except OSError:
                    data = b""
                if data:
                    self.raw += data
                    self.screen.feed(data)
            if self.status is None:
                pid, status = os.waitpid(self.pid, os.WNOHANG)
                if pid:
                    self.status = status
            if left <= 0:
                return

    def wait(self, what, test, timeout=15):
        """Wait for an observed screen state. A timeout is a failure."""
        end = time.time() + timeout
        while time.time() < end:
            self.pump(0.02)
            try:
                found = test()
            except Exception:
                found = None
            if found:
                return found
            if self.status is not None:
                break
        raise AssertionError(f"never saw: {what}\nexit={self.status}\n{self.screen.dump()}")

    def send(self, keys):
        os.write(self.master, keys if isinstance(keys, bytes) else keys.encode())

    def resize(self, rows, cols):
        fcntl.ioctl(self.master, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
        self.screen.resize(rows, cols)

    def finish(self, timeout=10):
        end = time.time() + timeout
        while self.status is None and time.time() < end:
            self.pump(0.05)
        self.pump(0.2)
        if self.status is None:
            os.kill(self.pid, signal.SIGKILL)
            raise AssertionError("the reader did not exit\n" + self.screen.dump())
        with open(self.report) as f:
            result = json.load(f)
        os.unlink(self.report)
        result.update({
            "left_alternate_screen": b"\x1b[?1049l" in self.raw and "1049" not in self.screen.modes,
            "cursor_shown": "25" in self.screen.modes,
            "mouse_reporting_off": "1000" not in self.screen.modes,
            "tail": self.raw[self.raw.rfind(b"\x1b[?1049l") + 8:].decode("utf-8", "replace").strip(),
        })
        return result


def cleanup(result, what, want_exit):
    """Report each part of the exit separately: none stands in for another."""
    print(f"cleanup after {what}:", json.dumps(result, ensure_ascii=False))
    say(result["exit_status"] == want_exit, f"{what}: exit status", result["exit_status"])
    say(result["termios_restored"], f"{what}: terminal settings restored (PENDIN excluded)", result["termios_raw_differences"])
    say(result["left_alternate_screen"] and result["cursor_shown"] and result["mouse_reporting_off"], f"{what}: alternate screen left, cursor shown, mouse reports off")
    say(result["ps_exit"] == 0, f"{what}: ps ran and exited 0", result["ps_exit"])
    say(result["ps_listed_self"], f"{what}: ps listing included the session leader, so it could see the group")
    say(result["processes_left_in_group"] == [], f"{what}: no process left in the reader's group", result["processes_left_in_group"])


def trace(path):
    out = []
    for line in open(path, encoding="utf-8"):
        kind, _, rest = line.strip().partition(" ")
        fields = dict(f.split("=", 1) for f in rest.split(" ") if "=" in f)
        out.append((kind, fields, line.strip()))
    return out


def last_frame(path):
    return [f for k, f, _ in trace(path) if k == "frame"][-1]


def status(s):
    return s.screen.line(s.screen.rows - 1)


def marked(s):
    # The history edge shows one `›` in the first column.
    rows = (l.strip(" ›") for l in s.screen.lines()[: s.screen.rows - 2])
    return [l for l in rows if l.startswith("▌")]


def say(ok, what, detail=""):
    print(f"{'ok  ' if ok else 'FAIL'} {what}{': ' + str(detail) if detail != '' else ''}")
    if not ok:
        raise AssertionError(what)
