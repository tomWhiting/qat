#!/usr/bin/env python3
"""Implementer's checks of the native reader: real koko, real mpv, real PTY.

  python3 -IB tests/native.py scroll     original ready and scrollable before audio, quit while generating
  python3 -IB tests/native.py follow     word highlight against Kokoro's own TSV on mpv's playhead, toggle,
                                         pause, scrub, sentence keys, click, quit while paused
  python3 -IB tests/native.py late       audio that arrives after playback reached the end still plays
  python3 -IB tests/native.py blocked    quit while synthesis never returns
  python3 -IB tests/native.py rewrite    recorded rewrite: block marks only in the original, save and reopen
  python3 -IB tests/native.py bare       no arguments, one clipboard read and no prompt
  python3 -IB tests/native.py long       stream through ten minutes of media at accelerated playback
  python3 -IB tests/native.py refusals   missing model, failing koko, missing mpv, removed demo and stand-ins
  python3 -IB tests/native.py pcm        what mpv played, written by mpv, equals what koko made

Nothing is audible: mpv gets --ao=null (real-time clock, no device) or
--ao=pcm (a file) through KKS_MPV_ARGS. koko is the real program behind a
recording wrapper, which keeps a copy of each WAV and TSV koko wrote. The
real clipboard and the real claude are never run: PATH is empty and the
stand-ins are given by path. Set KR_EXE to test another build.
"""
import array, importlib.util, json, math, os, re, shutil, struct, subprocess, sys, tempfile, time

TESTS = os.path.dirname(os.path.abspath(__file__))
HERE = os.path.dirname(TESTS)
_spec = importlib.util.spec_from_file_location("kks_pty", os.path.join(TESTS, "foreground.py"))
P = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(P)
say, trace, last_frame, status, marked, cleanup = P.say, P.trace, P.last_frame, P.status, P.marked, P.cleanup

EXE = os.environ.get("KR_EXE", os.path.join(HERE, "target", "release", "kks-reader"))
FIX = os.path.join(HERE, "acceptance")
KOKO = shutil.which("koko") or "/usr/local/bin/koko"
MPV = shutil.which("mpv") or "/opt/homebrew/bin/mpv"
KOKO_HOME = os.path.expanduser("~/.kokoro")
WHEEL_DOWN, WHEEL_UP = "\x1b[<65;10;5M", "\x1b[<64;10;5M"

KOKO_WRAP = '''#!{python} -IB
"""Recording wrapper around the real koko. Modes, read from koko-mode:
capture (default) runs koko and copies what it wrote; exec replaces itself
with koko; block never returns; fail exits 1. delay-N sleeps before call N."""
import os, shutil, subprocess, sys, time
ev, real = {ev!r}, {real!r}
n = len([f for f in os.listdir(ev) if f.endswith(".args")])
with open(os.path.join(ev, "koko-%03d.args" % n), "w") as f:
    f.write("\\n".join(sys.argv[1:]) + "\\n")
with open(os.path.join(ev, "koko-%03d.pid" % n), "w") as f:
    f.write(str(os.getpid()))
def read(name, default):
    try:
        return open(os.path.join(ev, name)).read().strip()
    except OSError:
        return default
mode = read("koko-mode", "capture")
time.sleep(float(read("delay-%d" % n, "0")))
if mode == "block":
    time.sleep(600)
if mode == "fail":
    sys.stderr.write("stand-in koko told to fail\\n")
    sys.exit(1)
if mode == "exec":
    os.execv(real, [real] + sys.argv[1:])
done = subprocess.run([real] + sys.argv[1:], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL)
out = sys.argv[sys.argv.index("-o") + 1]
if done.returncode == 0:
    shutil.copy(out, os.path.join(ev, "koko-%03d.wav" % n))
    shutil.copy(out[:-4] + ".tsv", os.path.join(ev, "koko-%03d.tsv" % n))
sys.exit(done.returncode)
'''

PASTE = '''#!{python} -IB
"""Stand-in for pbpaste: counts its runs and prints a fixed harmless text."""
import os, sys
ev = {ev!r}
with open(os.path.join(ev, "paste-runs"), "a") as f:
    f.write("run\\n")
sys.stdout.write(open(os.path.join(ev, "clipboard")).read())
'''

CLAUDE = '''#!{python} -IB
"""Stand-in for claude -p: records arguments and input, replays a recorded reply."""
import os, sys
ev = {ev!r}
with open(os.path.join(ev, "claude-args"), "w") as f:
    f.write("\\n".join(sys.argv[1:]) + "\\n")
with open(os.path.join(ev, "claude-stdin"), "w") as f:
    f.write(sys.stdin.read())
sys.stdout.write(open({reply!r}).read())
print('{{"type":"result","subtype":"success","is_error":false}}')
'''


class Run:
    def __init__(self, args, mpv_args="--ao=null", rows=30, cols=100, mode="capture", delays=None,
                 koko=None, mpv=MPV, start=True):
        self.tmp = tempfile.mkdtemp(prefix="kks-native-")
        self.ev = os.path.join(self.tmp, "ev")
        os.mkdir(self.ev)
        self.trace = os.path.join(self.tmp, "trace")
        self.session = os.path.join(self.tmp, "session")
        self.koko = self.script("koko-wrap", KOKO_WRAP, real=KOKO)
        open(os.path.join(self.ev, "koko-mode"), "w").write(mode)
        for n, seconds in (delays or {}).items():
            open(os.path.join(self.ev, f"delay-{n}"), "w").write(str(seconds))
        self.argv = (["/usr/bin/env", f"KKS_MPV_ARGS={mpv_args}", EXE] + args
                     + ["--koko-cmd", koko or self.koko, "--koko-home", KOKO_HOME, "--mpv-cmd", mpv,
                        "--trace", self.trace, "--session", self.session])
        self.size = rows, cols
        if start:
            self.start([])

    def start(self, more):
        self.s = P.Session(self.argv + more, *self.size)

    def script(self, name, body, **values):
        path = os.path.join(self.tmp, name)
        open(path, "w").write(body.format(python=sys.executable, ev=self.ev, **values))
        os.chmod(path, 0o755)
        return path

    def frames(self):
        return [f for k, f, _ in trace(self.trace) if k == "frame"]

    def frame(self):
        return self.frames()[-1]

    def cmds(self, name):
        return [f for k, f, l in trace(self.trace) if k == "cmd" and l.split()[1].startswith(name)]

    def key(self, keys, name, count=None):
        """Send keys and wait until the trace shows the command handled."""
        want = (count or 1) + len(self.cmds(name))
        self.s.send(keys)
        self.s.wait(f"{name} handled", lambda: len(self.cmds(name)) >= want)
        self.s.pump(0.05)
        return self.cmds(name)[-1]

    def all_spoken(self, count, timeout=90):
        """koko has written `count` sentences and the reader holds all of them."""
        def held():
            if len([f for f in os.listdir(self.ev) if f.endswith(".tsv")]) != count:
                return False
            return int(self.frame()["generated"]) == self.spoken()[-1]["end"]
        self.s.wait(f"all {count} sentences spoken", held, timeout=timeout)
        self.s.pump(0.3)

    def calls(self):
        return sorted(f for f in os.listdir(self.ev) if f.endswith(".args"))

    def spoken(self):
        """Each sentence koko was given, with its audio length and word rows,
        from koko's own files. Start times add up the audio that came before."""
        out, start, k = [], 0, 0
        while os.path.exists(os.path.join(self.ev, f"koko-{k:03d}.wav")):
            rate, samples = float_wav(os.path.join(self.ev, f"koko-{k:03d}.wav"))
            ms = (len(samples) * 1000 + rate // 2) // rate
            rows = []
            for row in open(os.path.join(self.ev, f"koko-{k:03d}.tsv"), encoding="utf-8").read().splitlines()[1:]:
                word, a, b = row.rsplit("\t", 2)
                rows.append((word.strip(), round(float(a) * 1000), round(float(b) * 1000)))
            text = open(os.path.join(self.ev, f"koko-{k:03d}.args"), encoding="utf-8").read().splitlines()[-1]
            out.append({"text": text, "start": start, "end": start + ms, "rows": rows, "samples": samples, "rate": rate})
            start += ms
            k += 1
        return out

    def quit(self, what, want_exit=0, timeout=4):
        began = time.time()
        self.s.send("q")
        result = self.s.finish(timeout)
        took = time.time() - began
        say(took < timeout, f"{what}: the reader was gone {took:.2f} s after q")
        cleanup(result, what, want_exit)
        closed = [l for k, _, l in trace(self.trace) if k == "closed"]
        say(closed and "worker_joined=1" in closed[-1], f"{what}: renderer closed the player, cancelled jobs and joined its worker", closed)
        pids = [open(os.path.join(self.ev, f)).read() for f in os.listdir(self.ev) if f.endswith(".pid")]
        alive = [p for p in pids if subprocess.run(["ps", "-p", p], capture_output=True).returncode == 0]
        say(alive == [], f"{what}: none of the {len(pids)} koko processes started is alive", alive)
        left = subprocess.run(["ps", "-axo", "pid=,command="], capture_output=True, text=True).stdout
        mine = [l.strip()[:120] for l in left.splitlines() if self.tmp in l]
        say(mine == [], f"{what}: no process still names this run's files", mine)
        return result

    def done(self):
        shutil.rmtree(self.tmp, ignore_errors=True)


# source.md read directly: nine sentences, eight with something to say.
SENTENCES = 8


def float_wav(path):
    data = open(path, "rb").read()
    assert data[:4] == b"RIFF" and data[20:24] == bytes([3, 0, 1, 0]), "koko wrote mono float"
    samples = array.array("f")
    samples.frombytes(data[44:])
    return struct.unpack("<I", data[24:28])[0], samples


def expected_word(spoken, pos):
    """The word Kokoro's TSV says is being said at pos: the last row with
    letters or digits that has started. Punctuation rows keep the word before."""
    for s in spoken:
        if s["start"] <= pos < s["end"] or (s is spoken[-1] and pos == s["end"]):
            said = [w for w, a, _ in s["rows"] if a <= pos - s["start"] and any(c.isalnum() for c in w)]
            return said[-1] if said else "-"
    return None


def in_punctuation(spoken, pos):
    for s in spoken:
        for w, a, b in s["rows"]:
            if not any(c.isalnum() for c in w) and s["start"] + a < pos < s["start"] + b and a > 0:
                return w
    return None


def scroll():
    print("scroll: long.md, real koko (first call held 4 s) and mpv --ao=null, 100x30")
    r = Run(["read", os.path.join(FIX, "long.md")], mode="exec", delays={0: 4})
    s = r.s
    s.wait("the original on screen", lambda: "# A short retry guide" in s.screen.line(0))
    first = r.frames()[0]
    say((first["view"], first["generated"], first["top"]) == ("original", "0", "0"), "first frame is the original, top row 0, before any audio", first)
    say("1000" in s.screen.modes and "1006" in s.screen.modes, "SGR mouse reporting requested", sorted(s.screen.modes))
    moves = [(WHEEL_DOWN, "WheelDown", 3), (WHEEL_DOWN, "WheelDown", 6), (WHEEL_UP, "WheelUp", 3), ("j", "LineDown", 4),
             ("k", "LineUp", 3), ("\x1b[B", "LineDown", 4), ("\x1b[A", "LineUp", 3), ("\x1b[6~", "PageDown", 30),
             ("\x1b[5~", "PageUp", 3), ("G", "Bottom", None), ("g", "Top", 0)]
    for keys, name, top in moves:
        r.key(keys, name)
        f = r.frame()
        if top is not None:
            say((f["top"], f["follow"]) == (str(top), "0"), f"{name} put the top at row {top}, detached", (f["top"], f["follow"], "generated=" + f["generated"]))
    say(r.frame()["generated"] == "0", "all of that happened before the first audio existed", r.frame()["generated"])
    say("Paragraph" not in s.screen.line(0) and "retry guide" in s.screen.line(0), "back at the top of the original")
    r.key(WHEEL_DOWN + WHEEL_DOWN, "WheelDown", 2)
    say(r.frame()["top"] == "6", "two wheel notches in one write moved six rows and nothing else", r.frame()["top"])
    s.wait("first audio", lambda: int(r.frame()["generated"]) > 0, timeout=20)
    s.wait("playhead moving", lambda: int(r.frame()["pos"]) > 300)
    f = r.frame()
    say((f["top"], f["follow"]) == ("6", "0"), "the voice started and the detached view stayed put", (f["top"], f["follow"], f["pos"]))
    r.key("f", "Follow")
    s.wait("following the voice", lambda: r.frame()["follow"] == "1" and s.screen.inverse() != "")
    say(True, "f returned to the voice", (r.frame()["word"], s.screen.inverse()))
    say(len(r.calls()) < 20 and r.frame()["paused"] == "0", "quitting while Kokoro is still generating (long.md needs over 40 calls) and mpv is playing", len(r.calls()))
    r.quit("quit while generating")
    r.done()
    print("SCROLL PASSED")


def follow():
    print("follow: source.md, real koko through the capturing wrapper, mpv --ao=null, 100x30")
    r = Run(["read", os.path.join(FIX, "source.md")])
    s = r.s
    s.wait("the original on screen", lambda: "# A short retry guide" in s.screen.line(0))
    r.all_spoken(SENTENCES)
    spoken = r.spoken()
    total = spoken[-1]["end"]
    say(int(r.frame()["generated"]) == total, f"audio the reader holds equals the {len(spoken)} files koko wrote, in ms", (r.frame()["generated"], total))
    say([x["text"] for x in spoken][:3] == ["  A short retry guide", "Keep this page open.", "I’ll explain why."], "koko was given whole sentences, marks blanked", [x["text"] for x in spoken])
    say(not any("```" in x["text"] for x in spoken), "the code fences were not sent to koko")
    r.key("a", "Restart")
    # Sample frames at arbitrary moments: f is harmless while following.
    seen, punct, inverse = [], [], []
    end = time.time() + 9
    while time.time() < end:
        s.send("f")
        s.pump(0.07)
        f = r.frame()
        want = expected_word(spoken, int(f["pos"]))
        seen.append((int(f["pos"]), f["word"], want))
        mark = in_punctuation(spoken, int(f["pos"]))
        if mark and f["paused"] == "0":
            punct.append((int(f["pos"]), mark, f["word"], s.screen.inverse()))
    wrong = [x for x in seen if x[1] != x[2]]
    words = sorted({x[1] for x in seen})
    say(len(seen) > 40 and not wrong, f"{len(seen)} sampled frames: the word shown is the one Kokoro's TSV times at mpv's position", wrong[:5] or words)
    say(len(words) >= 12, "the highlight moved through many words", len(words))
    say(len(punct) >= 3 and all(p[2] != "-" for p in punct), "frames inside a punctuation row keep the word before it", punct[:4])
    say(all(p[3] != "" for p in punct), "and a word is inverted on screen at those moments", [p[3] for p in punct[:4]])
    # The original view inverts the whole token the word belongs to.
    r.key(" ", "TogglePause")
    r.key("a", "Restart")
    open_at = next(x for x in spoken if x["text"].startswith("Keep this"))
    row = next(i for i, l in enumerate(s.screen.lines()) if "Keep this page open." in l)
    col = s.screen.line(row).index("open.") + 2
    click = r.key(f"\x1b[<0;{col};{row + 1}M", "Click")
    want = open_at["start"] + next(a for w, a, _ in open_at["rows"] if w == "open")
    say(abs(int(click["after"]) - want) <= 2, "clicking “open.” in the original seeks to the TSV start of “open”", (click["after"], want))
    s.wait("open. inverted", lambda: s.screen.inverse() == "open.")
    say(r.frame()["word"] == "open", "the word is “open”, the inverted token is “open.”", (r.frame()["word"], s.screen.inverse()))
    say(marked(s) == ["▌ Keep this page open. I’ll explain why."], "its block is the only one marked", marked(s))
    # Pause holds mpv's position.
    held = r.frame()["pos"]
    s.pump(0.8)
    r.key("f", "Follow")
    say(r.frame()["pos"] == held and r.frame()["paused"] == "1", "paused: mpv's position did not move in 0.8 s", (held, r.frame()["pos"]))
    # Toggle to the spoken text and back while playing.
    r.key(" ", "TogglePause")
    s.wait("playing again", lambda: int(r.frame()["pos"]) > int(held) + 150)
    t = r.key("t", "ToggleView")
    moved = int(t["after"]) - int(t["before"])
    say(0 <= moved <= 40, "t did not seek or pause: ms between the two readings around it", moved)
    s.wait("spoken view with a word inverted", lambda: r.frame()["view"] == "spoken" and s.screen.inverse() != "")
    say(r.frame()["view"] == "spoken" and r.frame()["paused"] == "0", "spoken view, still playing", (r.frame()["word"], s.screen.inverse()))
    r.key("j", "LineDown")
    spoken_top = r.frame()["top"]
    r.key("t", "ToggleView")
    say(r.frame()["follow"] == "1", "the original still follows after the spoken view was scrolled", r.frame()["follow"])
    r.key("jj", "LineDown", 2)
    original_top = r.frame()["top"]
    r.key("t", "ToggleView")
    say((r.frame()["top"], r.frame()["follow"]) == (spoken_top, "0"), "spoken view kept its own place", (r.frame()["top"], spoken_top))
    r.key("t", "ToggleView")
    say((r.frame()["top"], r.frame()["follow"]) == (original_top, "0"), "original view kept its own place", (r.frame()["top"], original_top))
    r.key("f", "Follow")
    # Sentence keys and scrubbing land on real boundaries.
    r.key(" ", "TogglePause")
    r.key("a", "Restart")
    nxt = r.key("l", "NextSentence")
    say(abs(int(nxt["after"]) - spoken[1]["start"]) <= 2, "l lands on the second sentence's first sample", (nxt["after"], spoken[1]["start"]))
    r.key("lll", "NextSentence", 3)
    at = int(r.frame()["pos"])
    back = r.key("[", "ScrubBack")
    say(abs(int(back["after"]) - max(0, at - 5000)) <= 2, "[ moves mpv back five seconds", (at, back["after"]))
    r.key("]]]]]]]]", "ScrubForward", 8)
    say(total - 2 <= int(r.frame()["pos"]) <= total, "] stops at the end of the audio that exists", (r.frame()["pos"], total))
    r.quit("quit while paused")
    r.done()
    print("FOLLOW PASSED")


def late():
    print("late: source.md, koko's third call held 9 s so playback reaches the end of the audio first")
    r = Run(["read", os.path.join(FIX, "source.md")], delays={2: 9})
    s = r.s
    s.wait("two sentences spoken", lambda: len([f for f in os.listdir(r.ev) if f.endswith(".tsv")]) == 2, timeout=30)
    s.pump(0.2)
    spoken = r.spoken()
    edge = spoken[1]["end"]
    s.wait("playhead at the end of the audio", lambda: int(r.frame()["pos"]) == edge and r.frame()["generated"] == str(edge), timeout=15)
    s.pump(1.0)
    f = r.frame()
    say((int(f["pos"]), f["paused"], f["generated"]) == (edge, "0", str(edge)), "waiting at the end, not paused, nothing more generated", f)
    before = len(r.frames())
    s.wait("later audio arrives", lambda: int(r.frame()["generated"]) > edge, timeout=20)
    s.wait("and plays without a key", lambda: int(r.frame()["pos"]) > edge + 300, timeout=10)
    keys = [l for k, _, l in trace(r.trace) if k == "cmd"]
    say(keys == [], "no key was sent: the late audio played by itself", (r.frame()["pos"], edge, len(r.frames()) - before))
    want = expected_word(r.spoken(), int(r.frame()["pos"]))
    say(r.frame()["word"] == want, "and its word highlight follows the new audio", (r.frame()["word"], want))
    r.all_spoken(SENTENCES)
    r.quit("quit after late audio")
    r.done()
    print("LATE PASSED")


def blocked():
    print("blocked: synthesis that never returns, then q")
    r = Run(["read", os.path.join(FIX, "source.md")], mode="block")
    s = r.s
    s.wait("the original on screen", lambda: "# A short retry guide" in s.screen.line(0))
    s.wait("koko started", lambda: len(r.calls()) == 1)
    s.pump(0.5)
    pid = open(os.path.join(r.ev, "koko-000.pid")).read()
    say(subprocess.run(["ps", "-p", pid], capture_output=True).returncode == 0, "the blocked synthesis is running", pid)
    r.key("jj", "LineDown", 2)
    say(r.frame()["top"] == "2" and r.frame()["generated"] == "0", "the original scrolls while nothing has been spoken", r.frame()["top"])
    r.key(" ", "TogglePause")
    say(r.frame()["paused"] == "1", "paused before any audio")
    r.quit("quit while synthesis is blocked and paused", timeout=3)
    say(subprocess.run(["ps", "-p", pid], capture_output=True).returncode != 0, "the blocked synthesis was killed and reaped", pid)
    r.done()
    print("BLOCKED PASSED")


def rewrite():
    print("rewrite: recorded full reply (no model call), real koko and mpv, then save and reopen")
    r = Run(["read", os.path.join(FIX, "source.md"), "--mode", "full", "--deltas", os.path.join(FIX, "full.jsonl")])
    s = r.s
    s.wait("the original on screen", lambda: "# A short retry guide" in s.screen.line(0))
    r.all_spoken(7)
    spoken = r.spoken()
    say(len(spoken) == 7 and spoken[3]["text"] == "Set max retries to three before starting.", "koko spoke the seven rewritten sentences", [x["text"] for x in spoken])
    r.key(" ", "TogglePause")
    three = spoken[3]["start"] + next(a for w, a, _ in spoken[3]["rows"] if w == "three")
    r.key("a", "Restart")
    r.key("lll", "NextSentence", 3)
    r.key("t", "ToggleView")
    row = next(i for i, l in enumerate(s.screen.lines()) if " three " in l)
    click = r.key(f"\x1b[<0;{s.screen.line(row).index(' three ') + 2};{row + 1}M", "Click")
    say(abs(int(click["after"]) - three) <= 2, "clicking “three” in the spoken text seeks to Kokoro's time for it", (click["after"], three))
    s.wait("three inverted", lambda: s.screen.inverse() == "three")
    r.key("t", "ToggleView")
    s.wait("original", lambda: r.frame()["view"] == "original")
    s.pump(0.2)
    say(marked(s) == ["▌ 1. Set `MAX_RETRIES = 3` before starting."], "the original marks the block the sentence came from", marked(s))
    say(s.screen.inverse() == "", "and inverts no word: a rewrite has block identities only", s.screen.inverse())
    say(r.frame()["blocks"] == "3" and r.frame()["word"] == "three", "trace: block 3, word three", (r.frame()["blocks"], r.frame()["word"]))
    r.key("w", "Save")
    s.wait("saved", lambda: any(k == "save" and "saved to" in l for k, _, l in trace(r.trace)))
    at = r.frame()["pos"]
    r.quit("quit after saving")
    calls = len(r.calls())
    o = Run(["open", r.session], koko="/nonexistent/koko")
    s2 = o.s
    s2.wait("reopened", lambda: "A short retry guide" in "\n".join(s2.screen.lines()))
    f = o.frame()
    say((f["pos"], f["paused"], f["view"], f["word"]) == (at, "1", "original", "three"), "reopened paused at the saved place, on “three”", f)
    o.key(" ", "TogglePause")
    s2.wait("the kept audio plays through mpv", lambda: int(o.frame()["pos"]) > int(at) + 400)
    want = expected_word(spoken, int(o.frame()["pos"]))
    say(o.frame()["word"] == want, "word times survived the save", (o.frame()["word"], want))
    say(o.calls() == [] and len(r.calls()) == calls, "reopening ran koko zero times")
    o.quit("quit the reopened session")
    o.done()
    r.done()
    print("REWRITE PASSED")


def bare():
    print("bare: no command, stand-in clipboard and stand-in claude, real koko and mpv")
    for more, mode in (([], "full"), (["--consent", "no"], "direct")):
        r = Run([], start=False)
        open(os.path.join(r.ev, "clipboard"), "w").write(open(os.path.join(FIX, "source.md")).read())
        paste = r.script("paste", PASTE)
        claude = r.script("claude", CLAUDE, reply=os.path.join(FIX, "full.jsonl"))
        r.start(["--clipboard-cmd", paste, "--rewrite-cmd", claude] + more)
        s = r.s
        s.wait("the original on screen", lambda: "# A short retry guide" in s.screen.line(0))
        before = s.raw[: s.raw.index(b"\x1b[?1049h")].decode("utf-8", "replace")
        say(before.strip() == "", "nothing was printed and nothing was asked before the reader opened", repr(before))
        r.all_spoken(7 if mode == "full" else SENTENCES)
        runs = open(os.path.join(r.ev, "paste-runs")).read().count("run")
        say(runs == 1, "the paste command ran once", runs)
        sent = os.path.exists(os.path.join(r.ev, "claude-args"))
        if mode == "full":
            args = open(os.path.join(r.ev, "claude-args")).read().split("\n")
            say(args[:3] == ["-p", "--model", "haiku"], "the rewriting command ran as claude -p --model haiku", args[:3])
            say("Mode: full reading." in open(os.path.join(r.ev, "claude-stdin")).read(), "with the full-reading instruction")
            say(r.spoken()[3]["text"] == "Set max retries to three before starting.", "koko spoke the rewritten sentences")
        else:
            say(not sent, "--consent no: the rewriting command never ran")
            say(r.spoken()[1]["text"] == "Keep this page open.", "--consent no: koko spoke the original sentences")
        r.key("a", "Restart")
        s.wait("playing through mpv", lambda: int(r.frame()["pos"]) > 300 and r.frame()["word"] != "-")
        r.quit(f"quit the {mode} reading")
        r.done()
    print("BARE PASSED")


def table():
    print("table: direct, real koko and mpv --ao=null, 80x24")
    r = Run([], start=False)
    doc = os.path.join(FIX, "table.md")
    r.argv = r.argv[:3] + ["read", doc] + r.argv[3:]
    r.size = 24, 80
    r.start([])
    s = r.s
    s.wait("the original on screen", lambda: "Done." in s.screen.line(0))
    r.all_spoken(13)
    spoken = r.spoken()
    texts = [x["text"] for x in spoken]
    say(not any("---" in t or "|" in t for t in texts), "koko was given no rule row and no pipe", texts[2:5])
    say(texts[2:4] == ["Agent,  Model,  Status.", "Audio Team,  Claude Fable,  Working on the reader."], "one sentence a table row, cells as a list")
    r.key(" ", "TogglePause")
    row = spoken[3]
    at = row["start"] + next(a for w, a, _ in row["rows"] if w == "Fable")
    r.key("a", "Restart")
    r.key("lll", "NextSentence", 3)
    r.key(" ", "TogglePause")
    s.wait("“Fable” being said", lambda: r.frame()["word"] == "Fable")
    f = r.frame()
    say(at <= int(f["pos"]) and expected_word(spoken, int(f["pos"])) == "Fable", "the word in the table row follows Kokoro's time for it", (f["pos"], at))
    s.wait("inverted in the table", lambda: s.screen.inverse() != "")
    say("Fable" in s.screen.inverse() and len(s.screen.inverse()) < 20, "only that cell's word is inverted in the original table", s.screen.inverse())
    r.key("t", "ToggleView")
    s.pump(0.3)
    body = "\n".join(s.screen.lines()[:-1])
    say("|" not in body and "---" not in body, "the spoken view shows no pipes or rule", [l.strip() for l in s.screen.lines() if "Audio" in l])
    r.quit("quit the table reading")
    r.done()
    print("TABLE PASSED")


TONE = '''#!{python} -IB
"""A speech program that is not Kokoro: a 220 Hz tone, a quarter second a word."""
import math, os, struct, sys
ev = {ev!r}
text = sys.stdin.read()
with open(os.path.join(ev, "tone-calls"), "a") as f:
    f.write(text + "\\n")
words = text.split()
rate, n = 8000, len(words) * 2000
data = struct.pack("<%df" % n, *[0.3 * math.sin(2 * math.pi * 220 * i / rate) for i in range(n)])
out = sys.argv[1]
with open(out, "wb") as f:
    f.write(b"RIFF" + struct.pack("<I", 36 + len(data)) + b"WAVEfmt " + struct.pack("<IHHIIHH", 16, 3, 1, rate, rate * 4, 4, 32)
            + b"data" + struct.pack("<I", len(data)) + data)
with open(out[:-4] + ".tsv", "w") as f:
    f.write("word\\tstart_sec\\tend_sec\\n" + "".join("%s\\t%.3f\\t%.3f\\n" % (w, i * 0.25, i * 0.25 + 0.25) for i, w in enumerate(words)))
'''


def exec_engine():
    print("exec: another speech program chosen by environment, no Kokoro model, real mpv --ao=null")
    r = Run(["read", os.path.join(FIX, "source.md")], start=False)
    tone = r.script("tone", TONE)
    # Chosen by environment alone; the model directory does not exist.
    r.argv = ["/usr/bin/env", "KKS_MPV_ARGS=--ao=null", "KKS_SPEECH=exec", f"KKS_SPEECH_CMD={tone}", f"KKS_MPV_CMD={MPV}",
              "KKS_KOKO_HOME=/nonexistent", EXE, "read", os.path.join(FIX, "source.md"), "--trace", r.trace]
    r.start([])
    s = r.s
    s.wait("the original on screen", lambda: "# A short retry guide" in s.screen.line(0))
    s.wait("all sentences spoken", lambda: int(r.frame()["generated"]) == 9500, timeout=30)
    calls = open(os.path.join(r.ev, "tone-calls")).read().splitlines()
    say(calls[1] == "Keep this page open." and r.calls() == [], "the chosen program got each sentence on stdin and koko never ran", calls[:3])
    words = sum(len(c.split()) for c in calls if c)
    say(int(r.frame()["generated"]) == words * 250, "its audio length is what it wrote: 250 ms a word", (r.frame()["generated"], words))
    r.key(" ", "TogglePause")
    r.key("a", "Restart")
    r.key(" ", "TogglePause")
    s.wait("its word times drive the highlight", lambda: r.frame()["word"] == "retry" and 750 <= int(r.frame()["pos"]) < 1000)
    say(True, "at mpv position in [750,1000) the word is its fourth, “retry”", (r.frame()["pos"], r.frame()["word"], s.screen.inverse()))
    r.quit("quit the exec reading")
    r.done()
    print("EXEC PASSED")


def refusals():
    print("refusals: each must fail, and say why")
    doc = os.path.join(FIX, "source.md")
    env = {"PATH": "/nonexistent-bin", "HOME": "/nonexistent"}
    for what, args, needle in [
        ("demo", ["demo"], "there is no demo"),
        ("simulated player", ["read", doc, "--player", "simulated"], "no player adapter named simulated"),
        ("synthetic engine", ["read", doc, "--engine", "synthetic"], "no speech adapter named synthetic"),
        ("recorded word clock", ["read", doc, "--word-clock", os.path.join(FIX, "legacy.json")], "reading synthesises its own audio"),
        ("missing timestamped model", ["read", doc, "--koko-home", "/nonexistent"], "kokoro-v1.0-timestamped.onnx is missing"),
    ]:
        done = subprocess.run([EXE] + args, capture_output=True, text=True, env=env, stdin=subprocess.DEVNULL)
        say(done.returncode == 2 and needle in done.stderr, f"{what}: exit 2 before the terminal is touched", done.stderr.strip()[:150])
    r = Run(["read", doc], mode="fail")
    s = r.s
    s.wait("synthesis failure shown", lambda: any("synthesis failed" in l for l in s.screen.lines()))
    info = next(l for l in s.screen.lines() if "synthesis failed" in l)
    say("synthesis failed: stand-in koko told to fail" in info, "failing koko: the stage and koko's own last words are shown", info)
    say("# A short retry guide" in s.screen.line(0) and r.frame()["generated"] == "0", "no audio was invented and the original is still readable")
    r.key("j", "LineDown")
    result = r.quit("quit after failed synthesis", want_exit=3)
    say("synthesis failed" in result["tail"], "the failure is repeated after the screen is restored", result["tail"][:120])
    r.done()
    r = Run(["read", doc], mpv="/nonexistent/mpv")
    s = r.s
    s.wait("player failure shown", lambda: any("player failed" in l for l in s.screen.lines()), timeout=20)
    info = next(l for l in s.screen.lines() if "player failed" in l)
    say("could not start /nonexistent/mpv" in info, "missing mpv: the player stage is named", info)
    say(r.frame()["pos"] == "0", "the clock claims no progress", r.frame()["pos"])
    r.quit("quit after a missing player", want_exit=3)
    r.done()
    print("REFUSALS PASSED")


def pcm():
    print("pcm: mpv writes what it plays to a file (--ao=pcm), compared with koko's own samples")
    tmp = tempfile.mkdtemp(prefix="kks-native-pcm-")
    out = os.path.join(tmp, "played.wav")
    r = Run(["read", os.path.join(FIX, "source.md")], mpv_args=f"--ao=pcm --ao-pcm-file={out}")
    s = r.s
    s.wait("the original on screen", lambda: "# A short retry guide" in s.screen.line(0))
    r.all_spoken(SENTENCES)
    spoken = r.spoken()
    total = spoken[-1]["end"]
    s.wait("played to the end", lambda: int(r.frame()["pos"]) == total, timeout=60)
    r.quit("quit at the end")
    data = open(out, "rb").read()
    at = data.index(b"data") + 8
    channels, rate, bits = struct.unpack("<H", data[22:24])[0], struct.unpack("<I", data[24:28])[0], struct.unpack("<H", data[34:36])[0]
    played = array.array("h")
    body = data[at:]
    played.frombytes(body[: len(body) // 2 * 2])
    if channels == 2:
        played = played[::2]
    want = array.array("h")
    for x in spoken:
        # The reader's arithmetic: single precision, halves away from zero.
        scaled = array.array("f", (max(-1.0, min(1.0, v)) * 32767.0 for v in x["samples"]))
        want.extend(int(math.copysign(math.floor(abs(v) + 0.5), v)) for v in scaled)
    say((rate, bits) == (spoken[0]["rate"], 16), "mpv played 16-bit audio at koko's sample rate", (rate, bits, channels))
    say(len(played) == len(want), "mpv played exactly as many frames as koko made", (len(played), len(want)))
    differ = next((i for i, (a, b) in enumerate(zip(played, want)) if a != b), None)
    say(differ is None, "every frame mpv played equals koko's sample, sentence after sentence", differ)
    loud = sum(1 for v in want if abs(v) > 1000)
    say(loud > len(want) // 20, "and the audio is not silence", (loud, len(want)))
    r.done()
    shutil.rmtree(tmp, ignore_errors=True)
    print("PCM PASSED")


def long_read():
    """Exercise the production pipeline through the last word without real clipboard text."""
    line = ("Along the quiet side of the harbour we followed a narrow path through the trees, "
            "past the gardens and the old stone bridge, where the early morning light "
            "spread across the water and the first boats came into view")
    paragraphs = [f"On day {i}, {line}, and on the way home {line.lower()}."
                  for i in range(1, 33)] + ["The last boat has arrived."]
    r = Run([], mpv_args="--ao=null --speed=6", start=False)
    source = os.path.join(r.tmp, "document.md")
    reply = os.path.join(r.tmp, "reply.jsonl")
    with open(source, "w") as f:
        f.write("\n\n".join(paragraphs))
    with open(reply, "w") as f:
        for i, sentence in enumerate(paragraphs, 1):
            event = {"type": "content_block_delta", "delta": {
                "type": "text_delta", "text": f'<s id="{i}">{sentence}</s>'}}
            print(json.dumps({"type": "stream_event", "event": event}), file=f)
    rewrite = r.script("rewrite", CLAUDE, reply=reply)
    r.start(["read", source, "--mode", "full", "--rewrite-cmd", rewrite])
    try:
        def reached_tail():
            frame = r.frame()
            return frame["failure"] != "-" or (
                frame["blocks"] == str(len(paragraphs))
                and int(frame["pos"]) > 600000 and frame["word"].strip(".") == "arrived")

        r.s.wait("final word of a long answer", reached_tail, timeout=420)
        final = r.frame()
        say(final["failure"] == "-", "no failed production stage", final)
        say(len(r.calls()) == len(paragraphs), "one synthesis per source section")
        say(any(291000 < int(f["pos"]) < 300000 for f in r.frames()),
            "playback crossed 04:51 without seeking")
        say(final["exact"] == "1", "final word has real Kokoro timing")
    finally:
        r.quit("long")
        r.done()


if __name__ == "__main__":
    print(f"build {EXE}")
    {"scroll": scroll, "follow": follow, "late": late, "blocked": blocked, "rewrite": rewrite, "bare": bare,
     "refusals": refusals, "pcm": pcm, "exec": exec_engine, "table": table, "long": long_read}[sys.argv[1]]()
