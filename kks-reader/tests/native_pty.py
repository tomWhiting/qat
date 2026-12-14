#!/usr/bin/env python3
"""Independent native acceptance: real Kokoro, real MPV, real foreground PTY.

  python3 -IB tests/native_pty.py run [--exe PATH]      full journey + rejections
  python3 -IB tests/native_pty.py journey|early|paused|silent|uniform|fast

Nothing here is a demo or a fixture. The reader runs `read FILE` on a
purpose-written harmless document, synthesises it with the real `koko` and
the timestamped ONNX model, and plays it through the real `mpv` with
`--ao=null` (real-time clock, no device output). Two wrappers stand between
the reader and those programs, recording without replacing them:

  koko wrapper  runs real koko, then copies the WAV and word TSV it produced
                before the reader's private directory is removed.
  mpv wrapper   runs real mpv on an inner socket and relays the reader's IPC,
                logging every command and reply and copying each loaded file.

Assertions use only what those programs actually produced, the trace file,
the reconstructed screen, exit status, terminal settings and the process
table. Rejection cases rerun the same assertions with silent audio, uniform
word times and a fast player clock and require them to FAIL.

Evidence stays private under a temporary directory printed at the end.
"""
import codecs, fcntl, json, math, os, re, select, shutil, signal, socket, struct, subprocess
import sys, tempfile, termios, time

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE = os.environ.get("KR_EXE", os.path.join(HERE, "target", "release", "kks-reader"))
SELF = os.path.abspath(__file__)
# Resolved once by the harness, from its own PATH, and handed to the wrappers.
# A wrapper must never look itself up on PATH: in the bare case it is first.
REAL_KOKO = os.environ.get("KR_REAL_KOKO") or os.path.realpath(shutil.which("koko") or "/usr/local/bin/koko")
REAL_MPV = os.environ.get("KR_REAL_MPV") or os.path.realpath(shutil.which("mpv") or "/opt/homebrew/bin/mpv")
KOKO_HOME = os.path.expanduser("~/.kokoro")

# Purpose-written, public, harmless. Sentences of different shapes so word
# durations differ. Long enough to page in a 16-row terminal.
DOC = """# Harbour notes

The quiet harbour opens at seven. Bring a warm coat and a flask of tea.

1. Walk past the blue boats.
2. Wait by the lighthouse steps.

""" + "".join(
    f"Paragraph {i}. The gulls circle slowly above the grey stone pier.\n\n" for i in range(1, 21)
) + "The ferry leaves when the bell rings twice.\n"


# ---------------------------------------------------------------- wrappers

def watcher(pid):
    """Kill `pid` when this process dies, even by SIGKILL."""
    r, w = os.pipe()
    if os.fork() == 0:
        os.close(w)
        try:
            os.read(r, 1)
        finally:
            try:
                os.kill(pid, signal.SIGKILL)
            except OSError:
                pass
            os._exit(0)
    os.close(r)
    return w  # keep open for our lifetime


def koko_wrap(argv):
    ev, mode = os.environ["KR_EVID"], os.environ.get("KR_MODE", "normal")
    with open(os.path.join(ev, "koko-args.log"), "a") as log:
        log.write(json.dumps(argv) + "\n")
    out = None
    for i, a in enumerate(argv):
        if a == "-o" and i + 1 < len(argv):
            out = argv[i + 1]
    p = subprocess.Popen([REAL_KOKO] + argv)
    keep = watcher(p.pid)
    status = p.wait()
    if status == 0 and out and os.path.exists(out):
        n = len([f for f in os.listdir(ev) if f.startswith("koko-") and f.endswith(".wav")])
        tsv = os.path.splitext(out)[0] + ".tsv"
        shutil.copy(out, os.path.join(ev, f"koko-{n:03d}.wav"))
        if os.path.exists(tsv):
            shutil.copy(tsv, os.path.join(ev, f"koko-{n:03d}.tsv"))
        if mode == "silence":
            b = bytearray(open(out, "rb").read())
            b[44:] = bytes(len(b) - 44)
            open(out, "wb").write(b)
        elif mode == "uniform" and os.path.exists(tsv):
            rows = open(tsv).read().splitlines()
            body = [r.split("\t") for r in rows[1:]]
            end = float(body[-1][2]) if body else 0.0
            step = end / max(1, len(body))
            new = [rows[0]] + [f"{w}\t{k*step:.3f}\t{(k+1)*step:.3f}" for k, (w, _, _) in enumerate(body)]
            open(tsv, "w").write("\n".join(new) + "\n")
    os.close(keep)
    sys.exit(status)


def mpv_wrap(argv):
    """mpv's control channel is its stdin (`--input-ipc-client=fd://0`), one
    end of the reader's socket pair. Relay it through a fresh pair so every
    command and reply is logged; closing either side ends mpv as before."""
    ev, mode = os.environ["KR_EVID"], os.environ.get("KR_MODE", "normal")
    args = [a for a in argv if not a.startswith("--ao=")] + ["--ao=null"]
    if mode == "fast":
        args.append("--speed=1.6")
    log = open(os.path.join(ev, f"mpv-{os.getpid()}.log"), "a", buffering=1)
    log.write("args " + json.dumps(argv) + "\n")
    try:
        outer = socket.socket(fileno=os.dup(0))
    except OSError:
        log.write("stdin is not a socket: exec without relay\n")
        os.execv(REAL_MPV, [REAL_MPV] + args)
    mine, theirs = socket.socketpair()
    p = subprocess.Popen([REAL_MPV] + args, stdin=theirs, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    theirs.close()
    devnull = os.open(os.devnull, os.O_RDONLY)
    os.dup2(devnull, 0)
    pending = {outer: b"", mine: b""}
    loaded, t0 = 0, time.monotonic()
    while p.poll() is None:
        ready, _, _ = select.select([outer, mine], [], [], 0.5)
        done = False
        for s in ready:
            try:
                data = s.recv(65536)
            except OSError:
                data = b""
            if not data:
                done = True
                break
            try:
                (mine if s is outer else outer).sendall(data)
            except OSError:
                done = True
                break
            pending[s] += data
            while b"\n" in pending[s]:
                line, pending[s] = pending[s].split(b"\n", 1)
                tag = ">" if s is outer else "<"
                log.write(f"{time.monotonic() - t0:.3f} {tag} {line.decode('utf-8', 'replace')}\n")
                if s is outer:
                    try:
                        cmd = json.loads(line).get("command", [])
                    except ValueError:
                        cmd = []
                    if cmd and cmd[0] == "loadfile" and len(cmd) > 1 and os.path.exists(cmd[1]):
                        shutil.copy(cmd[1], os.path.join(ev, f"loaded-{os.getpid()}-{loaded:03d}.wav"))
                        loaded += 1
        if done:
            break
    mine.close()
    try:
        p.wait(timeout=2)
    except subprocess.TimeoutExpired:
        p.kill()
        p.wait()
    log.write(f"mpv exit {p.returncode}\n")


# ---------------------------------------------------------------- terminal

class Screen:
    """Cursor addressing, erase, SGR inverse, alternate screen and modes."""

    def __init__(self, rows, cols):
        self.dec = codecs.getincrementaldecoder("utf-8")("replace")
        self.buf = ""
        self.modes = {}
        self.resize(rows, cols)

    def resize(self, rows, cols):
        self.rows, self.cols = rows, cols
        self.grid = [[(" ", False) for _ in range(cols)] for _ in range(rows)]
        self.r = self.c = 0
        self.inv = False

    def put(self, ch):
        if self.c >= self.cols:
            return
        if 0 <= self.r < self.rows:
            self.grid[self.r][self.c] = (ch, self.inv)
        self.c += 1

    def feed(self, data):
        s = self.buf + self.dec.decode(data)
        self.buf = ""
        i = 0
        while i < len(s):
            ch = s[i]
            if ch == "\x1b":
                m = re.match(r"\x1b\[([?<]?)([0-9;]*)([@-~])", s[i:])
                if not m:
                    if len(s) - i < 32 and re.match(r"\x1b(\[[?<]?[0-9;]*)?$", s[i:]):
                        self.buf = s[i:]
                        return
                    i += 1 if len(s) - i < 2 else 2
                    continue
                self.csi(m.group(1), m.group(2), m.group(3))
                i += m.end()
                continue
            if ch == "\r":
                self.c = 0
            elif ch == "\n":
                self.r = min(self.rows - 1, self.r + 1)
            elif ch >= " ":
                self.put(ch)
            i += 1

    def csi(self, priv, params, final):
        nums = [int(x) if x else 0 for x in params.split(";")] if params else []
        if priv == "?" and final in "hl":
            for n in nums:
                self.modes[n] = final == "h"
            return
        if final in "Hf":
            self.r = max(1, nums[0] if nums else 1) - 1
            self.c = max(1, nums[1] if len(nums) > 1 else 1) - 1
        elif final == "J":
            if (nums or [0])[0] == 2:
                self.grid = [[(" ", False) for _ in range(self.cols)] for _ in range(self.rows)]
        elif final == "K":
            n = (nums or [0])[0]
            row = self.grid[self.r] if 0 <= self.r < self.rows else None
            if row is not None:
                rng = range(self.c, self.cols) if n == 0 else range(0, self.cols)
                for k in rng:
                    row[k] = (" ", False)
        elif final == "m":
            for n in nums or [0]:
                if n == 0 or n == 27:
                    self.inv = False if n in (0, 27) else self.inv
                if n == 7:
                    self.inv = True
        elif final == "G":
            self.c = max(1, nums[0] if nums else 1) - 1
        elif final == "C":
            self.c += max(1, nums[0] if nums else 1)

    def text(self):
        return ["".join(ch for ch, _ in row).rstrip() for row in self.grid]

    def inverse(self):
        out = []
        for row in self.grid:
            run = "".join(ch if inv else "\0" for ch, inv in row)
            out += [w for w in run.split("\0") if w.strip()]
        return [w.strip() for w in out]


class Pty:
    def __init__(self, argv, env, rows=16, cols=80):
        self.rows, self.cols = rows, cols
        self.screen = Screen(rows, cols)
        self.raw = bytearray()
        pid, fd = os.forkpty()
        if pid == 0:
            fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
            os.execve(argv[0], argv, env)
        self.pid, self.fd = pid, fd
        fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
        self.attrs_before = termios.tcgetattr(fd)
        self.status = None
        self.started = time.monotonic()

    def pump(self, seconds=0.05):
        end = time.monotonic() + seconds
        while True:
            left = end - time.monotonic()
            r, _, _ = select.select([self.fd], [], [], max(0, left))
            if r:
                try:
                    data = os.read(self.fd, 65536)
                except OSError:
                    data = b""
                if not data:
                    return False
                self.raw += data
                self.screen.feed(data)
            elif left <= 0:
                return True

    def send(self, keys):
        os.write(self.fd, keys.encode() if isinstance(keys, str) else keys)

    def resize(self, rows, cols):
        self.rows, self.cols = rows, cols
        fcntl.ioctl(self.fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
        self.screen.resize(rows, cols)

    def alive(self):
        if self.status is None:
            pid, st = os.waitpid(self.pid, os.WNOHANG)
            if pid:
                self.status = os.waitstatus_to_exitcode(st)
        return self.status is None

    def finish(self, timeout):
        end = time.monotonic() + timeout
        while self.alive() and time.monotonic() < end:
            self.pump(0.05)
        if self.alive():
            return None
        self.pump(0.1)
        return self.status


# ---------------------------------------------------------------- evidence

class Trace:
    def __init__(self, path):
        self.path = path

    def lines(self):
        try:
            return open(self.path).read().splitlines()
        except OSError:
            return []

    def frames(self):
        out = []
        for line in self.lines():
            if line.startswith("frame "):
                kv = dict(x.split("=", 1) for x in line.split()[1:] if "=" in x)
                out.append(kv)
        return out

    def last(self):
        f = self.frames()
        return f[-1] if f else {}

    def cmds(self):
        return [l for l in self.lines() if l.startswith("cmd ")]


def wav_samples(path):
    """Return (rate, samples as floats) for PCM16 or float32 mono/stereo WAV."""
    b = open(path, "rb").read()
    if b[:4] != b"RIFF" or b[8:12] != b"WAVE":
        raise ValueError(f"{path}: not WAV")
    i, fmt, data = 12, None, None
    while i + 8 <= len(b):
        cid, size = b[i:i + 4], struct.unpack("<I", b[i + 4:i + 8])[0]
        body = b[i + 8:i + 8 + size]
        if cid == b"fmt ":
            fmt = struct.unpack("<HHIIHH", body[:16])
            ext = body
        elif cid == b"data":
            data = b[i + 8:] if size in (0, 0xFFFFFFFF) else body
            break
        i += 8 + size + (size & 1)
    if not fmt or data is None:
        raise ValueError(f"{path}: no fmt/data")
    tag, ch, rate, _, _, bits = fmt
    if tag == 0xFFFE:  # WAVE_FORMAT_EXTENSIBLE: the real tag opens the subformat GUID
        tag = struct.unpack("<H", ext[24:26])[0]
    if tag == 3 and bits == 32:
        n = len(data) // 4
        xs = struct.unpack(f"<{n}f", data[:n * 4])
    elif tag == 1 and bits == 16:
        n = len(data) // 2
        xs = [v / 32768 for v in struct.unpack(f"<{n}h", data[:n * 2])]
    else:
        raise ValueError(f"{path}: format {tag}/{bits}")
    return rate * 1.0, xs[::ch] if ch > 1 else xs


def audible(xs):
    if not xs:
        return 0.0, 0.0
    rms = math.sqrt(sum(x * x for x in xs) / len(xs))
    loud = sum(1 for x in xs if abs(x) > 0.01) / len(xs)
    return rms, loud


def koko_sentences(ev):
    """Ordered (duration_ms, [(word, start_ms, end_ms)]) actually produced."""
    out = []
    k = 0
    while os.path.exists(os.path.join(ev, f"koko-{k:03d}.wav")):
        rate, xs = wav_samples(os.path.join(ev, f"koko-{k:03d}.wav"))
        rows = open(os.path.join(ev, f"koko-{k:03d}.tsv")).read().splitlines()[1:]
        words = []
        for r in rows:
            w, a, b = r.rsplit("\t", 2)
            words.append((w.strip(), round(float(a) * 1000), round(float(b) * 1000)))
        out.append((len(xs) * 1000 / rate, words))
        k += 1
    return out


def expected_word(sentences, sentence, pos):
    """Word koko placed at pos (ms) within the given sentence, by real TSV."""
    base = sum(d for d, _ in sentences[:sentence])
    rel = pos - base
    best = None
    for w, a, b in sentences[sentence][1]:
        if w and any(c.isalnum() for c in w) and a <= rel < b:
            best = (w, a, b)
    return best, rel


class Checks:
    def __init__(self, name):
        self.name, self.results = name, []

    def ok(self, cond, what, detail=""):
        self.results.append((bool(cond), what, detail))
        print(f"  {'PASS' if cond else 'FAIL'} {what}{(' · ' + detail) if detail else ''}", flush=True)
        return bool(cond)

    def passed(self):
        return all(r[0] for r in self.results)


# ---------------------------------------------------------------- harness

class Run:
    def __init__(self, tag, mode="normal", rows=16, cols=80, extra=(), command="read", player="mpv", default_save=False):
        self.root = tempfile.mkdtemp(prefix=f"kr-native-{tag}-")
        self.ev = os.path.join(self.root, "evidence")
        os.mkdir(self.ev)
        self.doc = os.path.join(self.root, "harbour.md")
        open(self.doc, "w").write(DOC)
        self.session = os.path.join(self.root, "session")
        self.trace_path = os.path.join(self.root, "trace.txt")
        bin_dir = os.path.join(self.root, "bin")
        os.mkdir(bin_dir)
        for name in ("koko", "mpv"):
            p = os.path.join(bin_dir, f"{name}-wrap")
            open(p, "w").write(f"#!/bin/sh\nexec {sys.executable} -IB {SELF} {name}-wrap \"$@\"\n")
            os.chmod(p, 0o755)
        self.koko, self.mpv = os.path.join(bin_dir, "koko-wrap"), os.path.join(bin_dir, "mpv-wrap")
        env = {"PATH": "/usr/bin:/bin", "HOME": os.environ["HOME"], "TERM": "xterm-256color",
               "KR_EVID": self.ev, "KR_MODE": mode, "LANG": "en_US.UTF-8",
               "KR_REAL_KOKO": REAL_KOKO, "KR_REAL_MPV": REAL_MPV}
        if command == "read":
            argv = [EXE, "read", self.doc, "--engine", "koko", "--koko-cmd", self.koko,
                    "--koko-home", KOKO_HOME, "--voice", "af_heart", "--speed", "1.0",
                    "--player", player, "--mpv-cmd", self.mpv,
                    "--session", self.session, "--trace", self.trace_path, *extra]
        else:
            argv = [EXE, *extra, "--trace", self.trace_path]
        if default_save:
            del argv[argv.index("--session"):argv.index("--session")+2]
            env["XDG_STATE_HOME"] = os.path.join(self.root, "state")
        self.argv = argv
        self.pty = Pty(argv, env, rows, cols)
        self.trace = Trace(self.trace_path)
        self.samples, self._seen = [], 0

    def sample(self):
        frames = self.trace.frames()
        if len(frames) != self._seen:
            self._seen = len(frames)
            self.samples.append((time.monotonic(), frames[-1]))

    def rate(self):
        """Played ms per wall ms over the longest stretch within one sentence."""
        best = None
        run = []
        for t, f in self.samples:
            key = (f.get("sentence"), f.get("paused"), f.get("rendition"))
            if run and (key != run[0][2] or int(f.get("pos", 0)) < run[-1][1]):
                run = []
            if f.get("paused") == "0" and f.get("sentence", "-") != "-":
                run.append((t, int(f.get("pos", 0)), key))
                if len(run) > 1 and (best is None or run[-1][0] - run[0][0] > best[0]):
                    best = (run[-1][0] - run[0][0], (run[-1][1] - run[0][1]) / ((run[-1][0] - run[0][0]) * 1000))
        return best

    def wait(self, what, test, timeout):
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            self.pty.pump(0.05)
            self.sample()
            try:
                if test():
                    return True
            except (KeyError, ValueError, IndexError):
                pass
            if not self.pty.alive():
                self.pty.pump(0.1)
                return bool(test())
        return False

    def leftovers(self):
        mark = f"kr-{self.pty.pid}-"
        ps = subprocess.run(["ps", "-axo", "pid=,pgid=,command="], capture_output=True, text=True).stdout
        out = []
        for line in ps.splitlines():
            pid, pgid, cmd = line.strip().split(None, 2)
            if int(pid) == os.getpid():
                continue
            if int(pgid) == self.pty.pid or mark in cmd or self.root in cmd:
                out.append(line.strip())
        return out


def cleanup(c, run, want):
    status = run.pty.finish(8)
    c.ok(status == want, "exit status", f"want {want}, got {status}")
    if status is None:
        os.kill(run.pty.pid, signal.SIGKILL)
        return
    try:
        after = termios.tcgetattr(run.pty.fd)
        mask = lambda a: [a[0], a[1], a[2], a[3] & ~termios.PENDIN] + a[4:6]
        c.ok(mask(after) == mask(run.pty.attrs_before), "terminal settings restored (PENDIN masked)")
    except termios.error as e:
        c.ok(True, "terminal settings", f"pty closed after exit ({e}); restoration seen in modes only")
    m = run.pty.screen.modes
    c.ok(m.get(1049) is False, "alternate screen left")
    c.ok(m.get(25, True) is True, "cursor visible")
    c.ok(not m.get(1000) and not m.get(1006), "mouse reports off")
    end = time.monotonic() + 3
    left = run.leftovers()
    while left and time.monotonic() < end:
        time.sleep(0.1)
        left = run.leftovers()
    c.ok(not left, "no owned child left", "; ".join(left)[:300])


def timing_checks(c, run, sentences, label=""):
    """Every playing frame's word must be koko's word at that position."""
    frames = [f for f in run.trace.frames() if f.get("paused") == "0" and f.get("word", "-") != "-"
              and f.get("view") == "spoken" and f.get("sentence", "-") != "-"]
    bad, checked, boundary = [], 0, 0
    for f in frames:
        s, pos = int(f["sentence"]), int(f["pos"])
        if s >= len(sentences):
            continue
        hit, rel = expected_word(sentences, s, pos)
        if hit is None:
            continue
        checked += 1
        w = f["word"].strip(".,;:!?")
        if w.lower() != hit[0].strip(".,;:!?").lower():
            # allow 1 frame of latency at a boundary (±40 ms)
            near = [x for x in sentences[s][1] if abs(rel - x[1]) <= 40 or abs(rel - x[2]) <= 40]
            if any(w.lower() == x[0].lower() for x in near):
                boundary += 1
                continue
            bad.append(f"s{s} pos {pos} rel {rel:.0f}: shown {w!r}, koko {hit}")
    c.ok(checked >= 8 and not bad, f"{label}highlight follows koko's word times",
         f"{checked} frames checked, {boundary} at a boundary, {len(bad)} wrong: {bad[:3]}")
    return checked, bad


def nonuniform(c, sentences):
    spans = [b - a for _, ws in sentences[:3] for w, a, b in ws if any(ch.isalnum() for ch in w)]
    c.ok(spans and max(spans) - min(spans) >= 150, "koko's own word durations are nonuniform",
         f"min {min(spans) if spans else '-'} ms, max {max(spans) if spans else '-'} ms")
    # a uniform spread over the same sentence would disagree somewhere
    s0d, s0 = sentences[0]
    words = [w for w in s0 if any(ch.isalnum() for ch in w[0])]
    step = s0[-1][2] / max(1, len(s0))
    disagree = sum(1 for k, (w, a, b) in enumerate(s0) if abs(a - k * step) > 60)
    c.ok(disagree > 0, "uniform spread would mispredict koko's boundaries", f"{disagree} of {len(s0)} starts differ >60 ms")


def audio_checks(c, run, label=""):
    loaded = sorted(f for f in os.listdir(run.ev) if f.startswith("loaded-"))
    c.ok(loaded, f"{label}mpv was given audio files", f"{len(loaded)} loaded")
    worst = None
    for f in loaded:
        rate, xs = wav_samples(os.path.join(run.ev, f))
        rms, loud = audible(xs)
        worst = min(worst or (9, 9), (rms, loud))
    c.ok(worst is not None and worst[0] > 0.005 and worst[1] > 0.02,
         f"{label}every loaded file decodes to non-silent samples", f"lowest rms/loud {worst}")
    # and mpv itself decodes the first one to non-silent PCM
    if loaded:
        out = os.path.join(run.ev, "mpv-decoded.wav")
        subprocess.run([REAL_MPV, "--no-config", "--no-video", "--no-terminal", "--ao=pcm",
                        f"--ao-pcm-file={out}", os.path.join(run.ev, loaded[0])],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=30)
        try:
            rate, xs = wav_samples(out)
            rms, loud = audible(xs)
            c.ok(rms > 0.005 and loud > 0.02, f"{label}real mpv decodes it to non-silent PCM", f"rms {rms:.4f} loud {loud:.2f}")
        except (OSError, ValueError) as e:
            c.ok(False, f"{label}real mpv decodes it to non-silent PCM", str(e))


def mpv_log(run):
    lines = []
    for f in sorted(os.listdir(run.ev)):
        if f.startswith("mpv-") and f.endswith(".log"):
            lines += open(os.path.join(run.ev, f)).read().splitlines()
    return lines


def seeks(run):
    return [l for l in mpv_log(run) if " > " in l and '"seek"' in l]


def wheel(run, down=True, row=5, col=10):
    run.pty.send(f"\x1b[<{65 if down else 64};{col};{row}M")


def playing_frames_after(run, n):
    return [f for f in run.trace.frames()[n:] if f.get("paused") == "0"]


# ---------------------------------------------------------------- journeys

def journey():
    c = Checks("journey")
    print("journey: real koko + mpv --ao=null, 80x16", flush=True)
    run = Run("journey")
    tr = run.trace
    c.ok(run.wait("first word", lambda: tr.last().get("word", "-") != "-" and tr.last().get("paused") == "0", 60),
         "playback starts on the first synthesised sentence", str(tr.last())[:200])
    first_view = tr.last().get("view")
    if first_view != "spoken":
        run.pty.send("t")
        run.wait("spoken", lambda: tr.last().get("view") == "spoken", 5)
    c.ok(tr.last().get("view") == "spoken", "t reaches the spoken view", f"opened in {first_view}")
    c.ok(any("mpv" in l or "MPV" in l for l in tr.lines()) or mpv_log(run), "player is MPV (wrapper engaged)")
    c.ok(run.wait("second sentence", lambda: tr.last().get("sentence") == "1" and tr.last().get("paused") == "0", 40),
         "second sentence plays", str(tr.last())[:160])
    run.wait("a little of it", lambda: False, 0.8)
    span = run.rate()
    c.ok(span and span[0] >= 0.8 and 0.85 <= span[1] <= 1.15, "played position advances at real time within a sentence",
         f"span {span[0]:.2f}s rate {span[1]:.2f}" if span else "no stretch")
    inv = run.pty.screen.inverse()
    word = tr.last().get("word", "")
    c.ok(word and any(word.strip(".,") in w for w in inv), "screen inverts the traced word", f"trace {word!r} screen {inv[:3]}")

    # t both ways while playing: no seek, no position jump
    n_seek = len(seeks(run))
    run.pty.send("t")
    c.ok(run.wait("original", lambda: tr.last().get("view") == "original", 5), "t shows the original")
    ln = [l for l in tr.cmds() if "ToggleView" in l]
    m = re.search(r"before=(\d+) after=(\d+)", ln[-1]) if ln else None
    c.ok(m and 0 <= int(m.group(2)) - int(m.group(1)) <= 250, "toggle to original while playing: no jump, playback continues",
         ln[-1] if ln else "no cmd")
    blk = tr.last().get("blocks")
    c.ok(blk not in (None, "-"), "original marks the source block of the current sentence", f"blocks={blk}")
    run.pty.send("t")
    c.ok(run.wait("spoken", lambda: tr.last().get("view") == "spoken", 5), "t returns to spoken")
    ln = [l for l in tr.cmds() if "ToggleView" in l]
    m = re.search(r"before=(\d+) after=(\d+)", ln[-1]) if ln else None
    c.ok(m and 0 <= int(m.group(2)) - int(m.group(1)) <= 250, "toggle back while playing: no jump, playback continues",
         ln[-1] if ln else "no cmd")
    c.ok(len(seeks(run)) == n_seek, "toggling sent no seek to mpv", f"{len(seeks(run)) - n_seek} new seeks")

    # wheel + paging while listening, on the original (full document)
    run.pty.send("t")
    run.wait("original", lambda: tr.last().get("view") == "original", 5)
    top0 = tr.last().get("top")
    pos0 = int(tr.last().get("pos", 0))
    wheel(run, True)
    wheel(run, True)
    c.ok(run.wait("wheel", lambda: tr.last().get("top") != top0, 3), "mouse wheel scrolls the original",
         f"top {top0} -> {tr.last().get('top')}")
    c.ok(tr.last().get("follow") == "0", "scrolling detaches from the voice")
    n_cmds = len([l for l in tr.cmds() if "LineDown" in l or "Wheel" in l or "Scroll" in l])
    run.wait("both notches", lambda: False, 0.5)  # let the second notch land before paging
    top1 = tr.last().get("top")
    run.pty.send("\x1b[6~")  # PgDn
    c.ok(run.wait("page", lambda: tr.last().get("top") != top1, 3), "PgDn pages", f"top {top1} -> {tr.last().get('top')}")
    top2 = tr.last().get("top")
    run.wait("listen", lambda: False, 1.2)
    f = tr.last()
    c.ok(f.get("top") == top2 and int(f.get("pos", 0)) > pos0 and f.get("paused") == "0",
         "viewport stays put while playback continues", f"top {f.get('top')} pos {pos0}->{f.get('pos')}")
    c.ok(len(seeks(run)) == n_seek, "scrolling and paging sent no seek")
    run.pty.send("f")
    c.ok(run.wait("follow", lambda: tr.last().get("follow") == "1", 3), "f follows the voice again",
         f"top {tr.last().get('top')}")
    run.pty.send("t")
    run.wait("spoken", lambda: tr.last().get("view") == "spoken", 5)

    # pause, frozen position, scrub, resume
    run.pty.send(" ")
    c.ok(run.wait("paused", lambda: tr.last().get("paused") == "1", 3), "space pauses")
    p0 = int(tr.last().get("pos", 0))
    run.wait("hold", lambda: False, 1.2)
    p1 = int(tr.last().get("pos", 0))
    c.ok(abs(p1 - p0) <= 30, "paused position is frozen", f"{p0} -> {p1}")
    inv = run.pty.screen.inverse()
    word = tr.last().get("word", "")
    c.ok(word and any(word.strip(".,") in w for w in inv), "paused screen still inverts the traced word", f"{word!r} {inv[:3]}")
    word_p = tr.last().get("word")
    for want in ("original", "spoken"):
        run.pty.send("t")
        run.wait(want, lambda: tr.last().get("view") == want, 5)
        ln = [l for l in tr.cmds() if "ToggleView" in l][-1]
        m = re.search(r"before=(\d+) after=(\d+)", ln)
        c.ok(m and m.group(1) == m.group(2) == str(p1) if m else False, f"paused toggle to {want} keeps the exact position", ln)
    c.ok(tr.last().get("word") == word_p, "paused toggle both ways returns to the same word", f"{word_p} -> {tr.last().get('word')}")
    run.pty.send("[")
    c.ok(run.wait("scrub", lambda: int(tr.last().get("pos", 0)) < p1 - 1000, 5), "[ scrubs back",
         f"{p1} -> {tr.last().get('pos')}")
    c.ok(len(seeks(run)) > n_seek, "scrub reached mpv as a seek", seeks(run)[-1][:120] if seeks(run) else "")
    after = int(tr.last().get("pos", 0))
    c.ok(abs(after - max(0, p1 - 5000)) <= 60, "scrub lands five seconds back", f"want {max(0, p1 - 5000)} got {after}")
    run.pty.send(" ")
    c.ok(run.wait("resumed", lambda: tr.last().get("paused") == "0" and int(tr.last().get("pos", 0)) > after + 300, 5),
         "space resumes from there")

    # save, quit
    run.pty.send("w")
    c.ok(run.wait("saved", lambda: any(l.startswith("save saved") for l in tr.lines()), 10), "w saves",
         [l for l in tr.lines() if l.startswith("save")][-1:] and [l for l in tr.lines() if l.startswith("save")][-1])
    run.pty.send("q")
    cleanup(c, run, 0)

    # independent comparisons against what koko produced
    sentences = koko_sentences(run.ev)
    c.ok(len(sentences) >= 2, "koko produced timestamped audio for at least two sentences", f"{len(sentences)}")
    if sentences:
        nonuniform(c, sentences)
        timing_checks(c, run, sentences)
    audio_checks(c, run)
    saved_checks(c, run, sentences)

    # reopen: no koko on PATH, real mpv plays saved audio
    print("reopen: saved session, koko unavailable", flush=True)
    ev0 = run.ev
    re_run = Run("reopen", command="open", extra=["open", run.session, "--player", "mpv", "--mpv-cmd", run.mpv,
                                                     "--koko-cmd", "/nonexistent/koko"])
    rt = re_run.trace
    c.ok(re_run.wait("reopened", lambda: rt.last().get("generated", "0") != "0", 15), "reopen restores generated audio",
         str(rt.last())[:160])
    run_pos = rt.last().get("pos")
    re_run.pty.send(" ")
    c.ok(re_run.wait("plays", lambda: rt.last().get("paused") == "0", 5), "reopened session plays")
    re_run.wait("listen", lambda: False, 1.5)
    c.ok(int(rt.last().get("pos", 0)) > int(run_pos or 0) + 500, "position advances from the saved point",
         f"{run_pos} -> {rt.last().get('pos')}")
    c.ok(not [l for l in open(os.path.join(re_run.ev, "koko-args.log")).read().splitlines()]
         if os.path.exists(os.path.join(re_run.ev, "koko-args.log")) else True, "reopen called koko zero times")
    re_run.pty.send("q")
    cleanup(c, re_run, 0)
    audio_checks(c, re_run, "reopen: ")
    print(f"evidence: {run.root} {re_run.root}")
    return c


def saved_checks(c, run, sentences):
    path = os.path.join(run.session, "session.json")
    if not c.ok(os.path.exists(path), "session.json written"):
        return
    raw = open(path).read()
    c.ok(DOC.split("\n")[2] in open(os.path.join(run.session, "source.bin"), encoding="utf-8").read()
         if os.path.exists(os.path.join(run.session, "source.bin")) else False, "saved source holds the original")
    try:
        j = json.loads(raw)
    except ValueError as e:
        c.ok(False, "session.json parses", str(e))
        return
    # Saved word times, absolute ms, against koko's TSV plus each sentence's offset.
    saved, want, base = [], [], 0.0
    for k, sent in enumerate(j.get("renditions", [{}])[0].get("sentences", [])[:len(sentences)]):
        saved += [(w[2], w[3]) for w in (sent.get("timing") or {}).get("words", [])]
        want += [(round(base + a), round(base + b)) for w, a, b in sentences[k][1] if any(ch.isalnum() for ch in w)]
        base += sentences[k][0]
    n = min(len(saved), len(want))
    off = [(x, y) for x, y in zip(saved[:n], want[:n]) if abs(x[0] - y[0]) > 2 or abs(x[1] - y[1]) > 2]
    c.ok(n >= 6 and not off, "saved word times equal koko's TSV with sentence offsets",
         f"{n} words compared, {len(off)} differ {off[:3]}")
    wavs = [f for f in os.listdir(run.session) if f.endswith(".wav")]
    ok = False
    for f in wavs:
        rate, xs = wav_samples(os.path.join(run.session, f))
        rms, loud = audible(xs)
        ok = ok or (rms > 0.005 and loud > 0.02)
    c.ok(wavs and ok, "saved audio is non-silent", f"{wavs}")


def early():
    c = Checks("early")
    print("early: q during synthesis", flush=True)
    run = Run("early")
    run.wait("first frame", lambda: run.trace.frames(), 20)
    c.ok(run.trace.last().get("generated", "0") == "0", "quit happens before any audio exists",
         f"generated={run.trace.last().get('generated')}")
    run.wait("koko started", lambda: os.path.exists(os.path.join(run.ev, "koko-args.log")), 10)
    t = time.monotonic()
    run.pty.send("q")
    cleanup(c, run, 0)
    c.ok(time.monotonic() - t < 3, "quit returns promptly during synthesis", f"{time.monotonic() - t:.2f}s")
    return c


def paused():
    c = Checks("paused")
    print("paused: q while paused", flush=True)
    run = Run("paused")
    tr = run.trace
    run.wait("playing", lambda: tr.last().get("paused") == "0" and tr.last().get("word", "-") != "-", 60)
    run.pty.send(" ")
    c.ok(run.wait("paused", lambda: tr.last().get("paused") == "1", 3), "paused before quitting")
    t = time.monotonic()
    run.pty.send("q")
    cleanup(c, run, 0)
    c.ok(time.monotonic() - t < 3, "quit returns promptly while paused", f"{time.monotonic() - t:.2f}s")
    return c


def rejection(mode, player="mpv"):
    """The same assertions must fail on silent audio, uniform times or a fast clock."""
    c = Checks(mode)
    print(f"rejection {mode}: the assertions below are EXPECTED to fail", flush=True)
    run = Run(mode, mode={"silent": "silence"}.get(mode, mode), player=player)
    tr = run.trace
    run.wait("playing", lambda: tr.last().get("paused") == "0" and tr.last().get("word", "-") != "-", 60)
    if tr.last().get("view") != "spoken":
        run.pty.send("t")
    run.wait("listen", lambda: tr.last().get("sentence") == "1", 40)
    run.wait("listen", lambda: False, 1.5)
    run.pty.send("q")
    status = run.pty.finish(8)
    sentences = koko_sentences(run.ev)
    inner = Checks(f"{mode}-inner")
    if mode == "silent":
        audio_checks(inner, run)
    elif mode == "uniform":
        timing_checks(inner, run, sentences)
    elif mode == "fast":
        span = run.rate()
        inner.ok(span and span[0] >= 0.8 and 0.85 <= span[1] <= 1.15, "played position advances at real time within a sentence",
                 f"span {span[0]:.2f}s rate {span[1]:.2f}" if span else "no stretch")
    c.ok(not inner.passed(), f"rejection: {mode} is detected by the same assertions",
         f"inner failures {[w for ok, w, _ in inner.results if not ok]}")
    c.ok(status == 0, "rejection run exited normally", f"{status}")
    return c


PASTE = "# Harbour notes\n\nThe quiet harbour opens at seven. Bring a warm coat.\n"
REPLY = ['<s i', 'd="1">Harbour notes.</s><s id="2">The quiet harbour opens at seven. ',
         'Bring a warm coat.</', 's>']


def bare_case(label, extra):
    """Bare invocation: substituted paste and rewrite commands on PATH, real
    Kokoro and MPV behind the recording wrappers. No key is sent until quit."""
    c = Checks(f"bare{label}")
    print(f"bare{label}: kks-reader {' '.join(extra)} with substituted pbpaste and claude", flush=True)
    root = tempfile.mkdtemp(prefix="kr-native-bare-")
    ev = os.path.join(root, "evidence")
    bind = os.path.join(root, "bin")
    os.mkdir(ev)
    os.mkdir(bind)
    reply = os.path.join(root, "reply.jsonl")
    with open(reply, "w") as f:
        for d in REPLY:
            f.write(json.dumps({"type": "stream_event", "event": {"type": "content_block_delta", "index": 0,
                                "delta": {"type": "text_delta", "text": d}}}) + "\n")
        f.write(json.dumps({"type": "result", "subtype": "success"}) + "\n")
    paste = os.path.join(root, "paste.txt")
    open(paste, "w").write(PASTE)
    scripts = {
        "pbpaste": f'#!/bin/sh\necho x >> "{ev}/pbpaste-calls"\ncat "{paste}"\n',
        "claude": f'#!/bin/sh\nn=$(ls "{ev}" | grep -c "^claude-args-")\n'
                  f'printf "%s\\n" "$@" > "{ev}/claude-args-$n"\ncat > "{ev}/claude-stdin-$n"\ncat "{reply}"\n',
        "koko": f"#!/bin/sh\nexec {sys.executable} -IB {SELF} koko-wrap \"$@\"\n",
        "mpv": f"#!/bin/sh\nexec {sys.executable} -IB {SELF} mpv-wrap \"$@\"\n",
    }
    for name, body in scripts.items():
        path = os.path.join(bind, name)
        open(path, "w").write(body)
        os.chmod(path, 0o755)
    env = {"PATH": f"{bind}:/usr/bin:/bin", "HOME": os.environ["HOME"], "TERM": "xterm-256color",
           "KR_EVID": ev, "LANG": "en_US.UTF-8", "KR_REAL_KOKO": REAL_KOKO, "KR_REAL_MPV": REAL_MPV}
    pty = Pty([EXE, *extra], env, 16, 80)
    run = type("R", (), {})()
    run.pty, run.root, run.ev = pty, root, ev
    run.leftovers = lambda: Run.leftovers(run)

    def unpaused():
        return any('"pause"' in l and "false" in l and " > " in l for l in mpv_log(run))

    def loaded():
        return any('"loadfile"' in l for l in mpv_log(run))
    end = time.monotonic() + 60
    while time.monotonic() < end and not (loaded() and unpaused()) and pty.alive():
        pty.pump(0.1)
    pty.pump(1.5)
    c.ok(loaded() and unpaused(), "speech reaches MPV and plays with no key pressed",
         f"loadfile={loaded()} unpause={unpaused()}")
    raw = bytes(pty.raw)
    cut = raw.find(b"\x1b[?1049h")
    before = raw[:cut if cut >= 0 else len(raw)]
    visible = re.sub(rb"\x1b\[[0-9;?<]*[@-~]", b"", before).strip()
    c.ok(cut >= 0 and not visible, "no startup chat before the reader opens", repr(visible[:120]))
    c.ok(not re.search(rb"\[y/N\]|Send it\?", raw), "no confirmation question anywhere")
    calls = open(os.path.join(ev, "pbpaste-calls")).read().count("x") if os.path.exists(os.path.join(ev, "pbpaste-calls")) else 0
    c.ok(calls == 1, "exactly one paste", f"{calls}")
    claude = sorted(f for f in os.listdir(ev) if f.startswith("claude-args-"))
    direct = "direct" in extra
    if direct:
        c.ok(not claude, "direct makes no rewrite call", f"{len(claude)} calls")
    else:
        c.ok(len(claude) == 1, "exactly one rewrite call", f"{len(claude)}")
        if claude:
            args = open(os.path.join(ev, claude[0])).read()
            stdin = open(os.path.join(ev, "claude-stdin-0")).read()
            c.ok("haiku" in args, "rewrite uses Haiku", args.replace("\n", " ")[:120])
            c.ok("Harbour" in stdin, "pasted text reaches the rewrite")
            want = {"": "full", "summary": "summary", "key-points": "key"}[next((m for m in ("summary", "key-points") if m in extra), "")]
            c.ok(want in stdin.lower(), f"rewrite receives the {want} instruction", stdin.splitlines()[0][:100])
    kargs = open(os.path.join(ev, "koko-args.log")).read() if os.path.exists(os.path.join(ev, "koko-args.log")) else ""
    c.ok("timestamped" in kargs and "--timestamps" in kargs, "speech uses timestamped Kokoro", f"{kargs.count(chr(10))} koko calls")
    spoken = " ".join(json.loads(l)[-1] for l in kargs.splitlines())
    if direct:
        c.ok("quiet harbour" in spoken, "direct speaks the pasted original", spoken[:100])
    else:
        c.ok("quiet harbour" in spoken and "<" not in spoken, "Kokoro receives the rewritten sentences without tags", spoken[:100])
    pty.send("q")
    cleanup(c, run, 0)
    print(f"evidence: {root}")
    return c


TABLE = os.path.join(HERE, "acceptance", "table.md")
AGENTS = ["Audio Team", "Review Team", "Studio Reader", "Studio Discovery", "Studio Design",
          "Both Codex design children"]
TRACK = set("━─●·")


def bar_shape(line):
    cells = [i for i, ch in enumerate(line) if ch in TRACK]
    return (cells[0], cells[-1]) if cells else None


def owner_case(cols):
    """Table fixture: clean bar, word in text, aligned table, hit testing."""
    c = Checks(f"owner{cols}")
    global DOC
    DOC = open(TABLE, encoding="utf-8").read()
    print(f"owner{cols}: table fixture, {cols} columns", flush=True)
    run = Run(f"owner{cols}", rows=24, cols=cols)
    tr, sc = run.trace, run.pty.screen
    c.ok(run.wait("word", lambda: tr.last().get("word", "-") != "-" and tr.last().get("paused") == "0", 60),
         "audio starts by itself")
    c.ok(tr.last().get("follow") == "1", "follow is the default")
    shapes, clutter = set(), set()

    def look():
        rows = sc.text()
        bar = rows[-1]
        shapes.add(bar_shape(bar))
        for bad in ("“", "follow", "help", "original", "spoken", "1/1", "full", "Space pause"):
            if any(bad in r for r in rows[-3:]):
                clutter.add(bad)
        body = [r for r in rows[:-1]]
        inv = sc.inverse()
        word = tr.last().get("word", "")
        return word, inv, body
    for _ in range(4):
        run.wait("tick", lambda: False, 0.4)
        look()
    word, inv, body = look()
    c.ok(word and any(word.strip(".,") in w for w in inv) and inv and not any(len(w) > 40 for w in inv),
         "current word inverted in the text (not a block or the table)", f"{word!r} {inv}")
    # table rows: discrete, aligned, no separator
    lines = sc.text()
    flat = "\n".join(lines)
    v0 = tr.last().get("view")
    other = "spoken" if v0 == "original" else "original"
    run.pty.send("t")
    run.wait("view", lambda: tr.last().get("view") == other, 4)
    for _ in range(2):
        run.wait("tick", lambda: False, 0.3)
        look()
    run.pty.send("t")
    run.wait("view", lambda: tr.last().get("view") == v0, 4)
    if v0 != "original":
        run.pty.send("t")
        run.wait("view", lambda: tr.last().get("view") == "original", 4)
    run.pty.send("f")
    run.wait("settle", lambda: False, 0.4)
    lines = sc.text()
    # A long cell may wrap inside its own column; the row starts with the
    # first words of the agent's name and holds no other agent.
    lead = {a: " ".join(a.split()[:2]) for a in AGENTS}
    rows = {a: next((l for l in lines if lead[a] in l), None) for a in AGENTS}
    multi = [l for l in lines if sum(lead[a] in l for a in AGENTS) > 1]
    c.ok("|---" not in flat and "---|" not in flat, "no Markdown separator row shown")
    c.ok(all(rows.values()) and not multi, "each agent on its own row", f"missing {[a for a, l in rows.items() if not l]}, merged {multi[:1]}")
    starts = {l.index("Codex") if "Codex" in l and a.startswith("Studio") else None for a, l in rows.items() if l}
    starts.discard(None)
    c.ok(len(starts) == 1, "model column aligned across rows", f"Codex columns {sorted(starts)}")
    # pause and resume: track fixed
    run.pty.send(" ")
    run.wait("p", lambda: tr.last().get("paused") == "1", 3)
    look()
    run.pty.send(" ")
    run.wait("r", lambda: tr.last().get("paused") == "0", 3)
    look()
    # current word inside a table row
    hit = run.wait("table", lambda: any(a.split()[0] in tr.last().get("word", "") for a in AGENTS + ["Agent", "Model", "Status"]), 45)
    for _ in range(2):
        run.wait("tick", lambda: False, 0.3)
        look()
    w = tr.last().get("word", "")
    rowline = next((l for l in sc.text() if any(x.strip(".,") and x.strip(".,") in l for x in sc.inverse())), "")
    c.ok(hit and any(a in rowline for a in AGENTS + ["Agent"]) and len(sc.inverse()) <= 2,
         "current word highlighted inside its table row", f"word {w!r} inverse {sc.inverse()} row {rowline.strip()[:60]!r}")
    c.ok(len(shapes) == 1, "track position and width fixed across words, pause and views", f"{shapes}")
    c.ok(not clutter, "bottom rows hold no quoted word, follow, help, view or rendition text", f"{sorted(clutter)}")
    # hit testing: click the middle of the track
    bar = sc.text()[-1]
    solid = [i for i, ch in enumerate(bar) if ch in "━─●"]
    shape = (solid[0], solid[-1]) if solid else None
    if shape:
        run.pty.send(" ")  # pause, so the landing point is not moved by playback
        run.wait("p", lambda: tr.last().get("paused") == "1", 3)
        run.wait("settle", lambda: False, 0.3)
        bar = sc.text()[-1]
        solid = [i for i, ch in enumerate(bar) if ch in "━─●"]
        shape = (solid[0], solid[-1])
        gen = int(tr.last().get("generated", 0))
        mid = (shape[0] + shape[1]) // 2
        before = int(tr.last().get("pos", 0))
        run.pty.send(f"\x1b[<0;{mid + 1};{run.pty.rows}M\x1b[<0;{mid + 1};{run.pty.rows}m")
        run.wait("seek", lambda: abs(int(tr.last().get("pos", 0)) - before) > 200, 4)
        pos = int(tr.last().get("pos", 0))
        cell = gen / max(1, shape[1] - shape[0] + 1)
        want = gen * (mid - shape[0]) / max(1, shape[1] - shape[0])
        c.ok(abs(pos - want) <= cell + 300, "click on the track seeks proportionally", f"pos {pos} want ~{want:.0f} cell {cell:.0f} ms")
    raw = bytes(run.pty.raw)
    c.ok(b"|---" not in raw and b"| Agent" not in raw and b"| Audio" not in raw,
         "no raw table pipes in any byte painted, including during toggles", f"{len(raw)} bytes scanned")
    run.pty.send("q")
    cleanup(c, run, 0)
    print(f"evidence: {run.root}")
    return c


PARAPHRASE = [
    ("<s id=\"1\">I checked the queue.</s>", None),
    ("<s id=\"2\">Audio Team is working on the reader.</s>", "unique"),
    ("<s id=\"2\">Several of them have stopped.</s>", "ambiguous"),
    ("<s id=\"2\">Everyone is accounted for.</s>", "none"),
]


def paraphrase():
    """Rewritten full mode over the test table: a paraphrase may mark one
    row only when its words single that row out. A repeated word ("Stopped")
    or no matching word must mark no row, and never every row."""
    c = Checks("paraphrase")
    print("paraphrase: --mode full with a substituted rewrite over the test table", flush=True)
    global DOC
    DOC = open(TABLE, encoding="utf-8").read()
    stub_dir = tempfile.mkdtemp(prefix="kr-native-stub-")
    reply = os.path.join(stub_dir, "reply.jsonl")
    with open(reply, "w") as f:
        whole = "".join(t for t, _ in PARAPHRASE)
        for k in range(0, len(whole), 9):  # cuts land inside tags
            f.write(json.dumps({"type": "stream_event", "event": {"type": "content_block_delta", "index": 0,
                                "delta": {"type": "text_delta", "text": whole[k:k + 9]}}}) + "\n")
        f.write(json.dumps({"type": "result", "subtype": "success"}) + "\n")
    stub = os.path.join(stub_dir, "claude")
    open(stub, "w").write(f'#!/bin/sh\ncat > /dev/null\ncat "{reply}"\n')
    os.chmod(stub, 0o755)
    run = Run("paraphrase", rows=24, cols=80, extra=["--mode", "full", "--rewrite-cmd", stub])
    tr, sc = run.trace, run.pty.screen
    c.ok(run.wait("all", lambda: tr.last().get("word", "-") != "-", 60), "rewritten speech starts")
    run.wait("synth", lambda: len(koko_sentences(run.ev)) >= len(PARAPHRASE), 60)
    run.pty.send(" ")
    run.wait("p", lambda: tr.last().get("paused") == "1", 3)
    run.pty.send("a")  # start again
    run.wait("0", lambda: tr.last().get("sentence") == "0", 3)
    names = AGENTS

    def table_rows_marked():
        marked = []
        for r, row in enumerate(sc.grid[:-1]):
            line = "".join(ch for ch, _ in row)
            if any(inv for ch, inv in row[2:]) and any(" ".join(a.split()[:2]) in line for a in names):
                marked.append(line.strip()[:30])
        return marked
    for k, (_, kind) in enumerate(PARAPHRASE):
        if k:
            run.pty.send("\x1b[C")
            run.wait(f"s{k}", lambda: tr.last().get("sentence") == str(k), 4)
        if tr.last().get("view") != "original":
            run.pty.send("t")
            run.wait("orig", lambda: tr.last().get("view") == "original", 4)
        run.wait("paint", lambda: False, 0.3)
        marked = table_rows_marked()
        pos = tr.last().get("pos")
        if kind == "unique":
            c.ok(len(marked) == 1 and "Audio Team" in marked[0], "unique paraphrase marks only its row", f"{marked}")
        elif kind in ("ambiguous", "none"):
            c.ok(not marked, f"{kind} paraphrase marks no table row", f"{marked}")
        run.pty.send("t")
        run.wait("spoken", lambda: tr.last().get("view") == "spoken", 4)
        run.wait("paint", lambda: False, 0.2)
        inv = sc.inverse()
        c.ok(tr.last().get("pos") == pos and inv and len(inv) <= 2,
             f"sentence {k}: t both ways keeps position, spoken word inverted", f"pos {pos}->{tr.last().get('pos')} {inv}")
    run.pty.send("q")
    cleanup(c, run, 0)
    print(f"evidence: {run.root}")
    return c


def preferences():
    c = Checks("preferences")
    run = Run("preferences", default_save=True)
    tr, screen = run.trace, run.pty.screen
    try:
        c.ok(run.wait("highlight", lambda: screen.inverse() and tr.last().get("word", "-") != "-", 45),
             "first in-text highlight")
        run.pty.send(" ")
        c.ok(run.wait("pause", lambda: tr.last().get("paused") == "1", 3), "paused")
        pos = tr.last().get("pos")
        c.ok(bool(screen.inverse()), "paused word still visible")
        run.pty.send("i")
        c.ok(run.wait("section only", lambda: not screen.inverse(), 3), "word emphasis off")
        c.ok(any("▌" in row for row in screen.text()[:-2]), "section still marked")
        run.pty.send("t")
        c.ok(run.wait("spoken", lambda: tr.last().get("view") == "spoken", 3)
             and not screen.inverse(), "choice follows the view")
        run.pty.send("i")
        c.ok(run.wait("word", lambda: screen.inverse(), 3) and tr.last().get("pos") == pos,
             "word emphasis returns without a seek")
        root = os.path.join(run.root, "state", "kks-reader")
        c.ok(not os.path.exists(root), "no files created before save")
        run.pty.send("w")
        c.ok(run.wait("save", lambda: os.path.isdir(root) and any(
            os.path.isfile(os.path.join(root, d, "session.json")) for d in os.listdir(root)), 4),
            "save without --session")
        if os.path.isdir(root) and os.listdir(root):
            directory = os.path.join(root, os.listdir(root)[0])
            c.ok(os.stat(directory).st_mode & 0o077 == 0, "private session directory")
            c.ok(open(os.path.join(directory, "source.bin"), "rb").read() == DOC.encode(),
                 "original bytes saved")
    finally:
        run.pty.send("q")
        cleanup(c, run, 0)
    return c


MODES = {
    "preferences": preferences,
    "journey": journey,
    "early": early,
    "paused": paused,
    "silent": lambda: rejection("silent"),
    "uniform": lambda: rejection("uniform"),
    "fast": lambda: rejection("fast"),
    "owner80": lambda: owner_case(80),
    "paraphrase": paraphrase,
    "owner60": lambda: owner_case(60),
    "bare": lambda: bare_case("", []),
    "bare-summary": lambda: bare_case("-summary", ["--mode", "summary"]),
    "bare-key-points": lambda: bare_case("-key-points", ["--mode", "key-points"]),
    "bare-direct": lambda: bare_case("-direct", ["--mode", "direct"]),
}


def main():
    if len(sys.argv) > 1 and sys.argv[1] == "koko-wrap":
        return koko_wrap(sys.argv[2:])
    if len(sys.argv) > 1 and sys.argv[1] == "mpv-wrap":
        return mpv_wrap(sys.argv[2:])
    args = sys.argv[1:]
    global EXE
    if "--exe" in args:
        EXE = os.path.abspath(args[args.index("--exe") + 1])
        del args[args.index("--exe"):args.index("--exe") + 2]
    which = args[0] if args else "run"
    names = list(MODES) if which == "run" else [which]
    print(f"exe {EXE}")
    if os.path.exists(EXE):
        import hashlib
        print("sha256", hashlib.sha256(open(EXE, "rb").read()).hexdigest())
    summary = []
    for n in names:
        try:
            c = MODES[n]()
            summary.append((n, c.passed(), sum(1 for r in c.results if not r[0])))
        except Exception as e:  # report harness failures, do not hide them
            print(f"  ERROR {n}: {type(e).__name__}: {e}")
            summary.append((n, False, "harness error"))
    print("\nsummary")
    for n, ok, fails in summary:
        print(f"  {n}: {'PASS' if ok else 'FAIL'} ({fails} failing)")
    return 0 if all(ok for _, ok, _ in summary) else 1


if __name__ == "__main__":
    sys.exit(main())
