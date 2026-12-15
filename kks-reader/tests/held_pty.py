#!/usr/bin/env python3
"""A held place survives views, a resize and two renditions, in a real terminal.

  python3 -IB tests/held_pty.py [--exe PATH] [--fixture-exe PATH] [--keep]

The reader opens a saved session with two renditions: a long direct reading
(A) and a short summary (B). The fixture is made only through the reader's
own commands: `read` then `w`, then `open --add summary --deltas` then `n`
and `w`. Speech is a stand-in `--engine exec` program (a quiet tone,
200 ms a word, with matching word times). The player is the real mpv with
`--ao=null`, so nothing is audible. The text is synthetic and public.

The test, in a foreground PTY of 16 rows, paused at the top of A:
  hold "Marker Rookhaven" on the first body row with j, at 80 columns
  t to the original, resize to 60 columns, t back: still on the first row
  n to B: B's own text is on screen and the held word is not
  n back to A: the held word is again on the first body row, at the same top
  f: the view follows the voice, which is paused on A's first word
  q: exit 0, terminal settings restored, alternate screen left, no process
     left in the reader's group, the reader's private audio removed

Every step waits for the trace to record the command and for the frame
painted after it. Nothing sleeps for a fixed time.

Exit 0: every check passed. Exit 1: the fixture was good and a check
failed. Exit 2: no verdict, because the fixture or harness failed first.
Evidence stays under a temporary directory, printed at the end, unless
everything passed and --keep was not given. Set KR_EXE or --exe to test
another build and KR_MPV to name mpv.
"""
import importlib.util, json, os, shutil, signal, subprocess, sys, tempfile, time

TESTS = os.path.dirname(os.path.abspath(__file__))
HERE = os.path.dirname(TESTS)
_spec = importlib.util.spec_from_file_location("kks_pty", os.path.join(TESTS, "foreground.py"))
P = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(P)

EXE = os.environ.get("KR_EXE", os.path.join(HERE, "target", "release", "kks-reader"))
MPV = os.environ.get("KR_MPV") or shutil.which("mpv") or "/opt/homebrew/bin/mpv"
ROWS = 16
WIDE, NARROW = 80, 60

NAMES = ["Amberwick", "Briarholt", "Cindermoor", "Dunmarrow", "Elmsgate", "Fernhollow", "Glimmerby",
         "Hollowmere", "Ivystone", "Juniperra", "Kestrelby", "Larkspire", "Mossbank", "Nettlefold",
         "Oakhurst", "Pebbleton", "Quillmere", "Rookhaven", "Sablecross", "Thistleby", "Umberdale",
         "Vellwick", "Willowmere", "Yarrowby", "Zephyrholm"]
HELD = "Marker Rookhaven:"
FIRST = "Opening"
# One sentence a paragraph. Each paragraph fills two rows at 80 columns and
# three at 60, so the resize really reflows the held place.
DOC = f"{FIRST} watch: the keeper wakes before dawn and lights the lamp.\n\n" + "".join(
    f"Marker {n}: the keeper notes the tide, the wind and the small boats that pass the harbour wall "
    "before the evening bell.\n\n" for n in NAMES)
# The summary, in the reader's tag contract. Block ids start at 1.
SUMMARY = [("1", "The keeper starts each day by lighting the lamp."),
           ("2 3 4", "Summary beacon: every marker records the tide and the passing boats.")]
B_TEXT = "Summary beacon:"

SPEECH = '''#!{python} -IB
"""Stand-in speech program: a quiet 220 Hz tone, 200 ms a word, word times to match."""
import json, math, os, struct, sys
text = sys.stdin.read()
words = text.split()
rate, step = 8000, 0.2
n = int(len(words) * rate * step)
data = struct.pack("<%df" % n, *[0.05 * math.sin(2 * math.pi * 220 * i / rate) for i in range(n)])
out = sys.argv[1]
with open(out, "wb") as f:
    f.write(b"RIFF" + struct.pack("<I", 36 + len(data)) + b"WAVEfmt "
            + struct.pack("<IHHIIHH", 16, 3, 1, rate, rate * 4, 4, 32)
            + b"data" + struct.pack("<I", len(data)) + data)
with open(os.path.splitext(out)[0] + ".tsv", "w") as f:
    f.write("word\\tstart_sec\\tend_sec\\n"
            + "".join("%s\\t%.3f\\t%.3f\\n" % (w, i * step, (i + 1) * step) for i, w in enumerate(words)))
with open({log!r}, "a") as f:
    f.write(json.dumps({{"text": text, "ms": len(words) * 200}}) + "\\n")
'''


class FixtureError(Exception):
    pass


LIVE = []


def reap():
    """After a failure: kill whatever is left of a reader this test started."""
    for t in LIVE:
        if t.s.status is None:
            try:
                os.killpg(t.s.pid, signal.SIGKILL)
            except OSError:
                pass
            os.waitpid(t.s.pid, 0)


def need(ok, what, detail=""):
    """A fixture or harness condition. Failing it gives no verdict."""
    print(f"{'ok  ' if ok else 'FAIL'} fixture: {what}{': ' + str(detail) if detail != '' else ''}", flush=True)
    if not ok:
        raise FixtureError(what)
    return ok


class Verdict:
    def __init__(self):
        self.failed = []

    def check(self, ok, what, detail=""):
        print(f"{'PASS' if ok else 'FAIL'} {what}{' · ' + str(detail) if detail != '' else ''}", flush=True)
        if not ok:
            self.failed.append(what)
        return bool(ok)


class Term:
    """The reader in a foreground PTY (foreground.Session) with its trace."""

    def __init__(self, argv, cols, trace):
        self.trace = trace
        self.s = P.Session(argv, ROWS, cols)
        LIVE.append(self)

    def records(self):
        try:
            return P.trace(self.trace)
        except OSError:
            return []

    def frame(self):
        frames = [f for k, f, _ in self.records() if k == "frame"]
        return frames[-1] if frames else {}

    def until(self, test, timeout=15):
        """The first true value of test, or None at the deadline or exit."""
        end = time.monotonic() + timeout
        while True:
            self.s.pump(0.02)
            try:
                found = test()
            except (KeyError, ValueError, IndexError, OSError):
                found = None
            if found:
                return found
            if self.s.status is not None or time.monotonic() > end:
                return None

    def key(self, keys, name, ready=lambda f: True, timeout=15):
        """Send keys. Return the latest frame painted after the trace records
        command `name`, once it and the screen satisfy `ready`."""
        def named(recs):
            return [i for i, (k, _, line) in enumerate(recs) if k == "cmd" and line.split()[1] == name]
        before = len(named(self.records()))
        self.s.send(keys)

        def seen():
            recs = self.records()
            at = named(recs)
            if len(at) <= before:
                return None
            after = [f for k, f, _ in recs[at[before] + 1:] if k == "frame"]
            return after[-1] if after and ready(after[-1]) else None
        found = self.until(seen, timeout)
        # The frame's bytes were written before its trace line: take them all.
        self.s.pump(0.03)
        return found

    def body(self):
        return self.s.screen.lines()[: ROWS - 2]

    def row0(self):
        return self.body()[0].lstrip("▌ ")

    def shows(self, text):
        return any(text in line for line in self.body())

    def group(self):
        """Commands in the reader's process group, while it runs."""
        out = subprocess.run(["ps", "-axo", "pid=,pgid=,command="], capture_output=True, text=True).stdout
        rows = [line.split(None, 2) for line in out.splitlines()]
        return [r[2] for r in rows if len(r) == 3 and r[1] == str(self.s.pid)]


def calls(log):
    try:
        return [json.loads(line) for line in open(log)]
    except OSError:
        return []


def save(t, session, what):
    """Press w until session.json holds only complete renditions."""
    end = time.monotonic() + 15
    while time.monotonic() < end:
        need(t.key("w", "Save"), f"{what}: w handled")
        said = [line for k, _, line in t.records() if k == "save"]
        need(said and said[-1].startswith("save saved to"), f"{what}: saved", said[-1:] if said else "")
        j = json.load(open(os.path.join(session, "session.json")))
        if all(r.get("state") == "complete" for r in j["renditions"]):
            return j
        t.until(lambda: False, 0.2)  # the reply's end is still on its way
    raise FixtureError(f"{what}: renditions never complete")


def quit_fixture(t, what):
    t.s.send("q")
    r = t.s.finish()
    need(r["exit_status"] == 0 and r["termios_restored"] and r["processes_left_in_group"] == [],
         f"{what}: quit cleanly", {k: r[k] for k in ("exit_status", "termios_restored", "processes_left_in_group")})


def make_fixture(exe, root, env):
    fx = os.path.join(root, "fixture")
    os.mkdir(fx)
    doc, reply, log = (os.path.join(fx, n) for n in ("harbour.md", "summary.jsonl", "speech-calls"))
    open(doc, "w").write(DOC)
    whole = "".join(f'<s refs="{r}">{text}</s>' for r, text in SUMMARY)
    with open(reply, "w") as f:
        for k in range(0, len(whole), 9):
            f.write(json.dumps({"type": "stream_event", "event": {"type": "content_block_delta", "index": 0,
                                "delta": {"type": "text_delta", "text": whole[k:k + 9]}}}) + "\n")
    speech = os.path.join(fx, "speech")
    open(speech, "w").write(SPEECH.format(python=sys.executable, log=log))
    os.chmod(speech, 0o755)
    session = os.path.join(root, "session")
    parts = ["--engine", "exec", "--speech-cmd", speech, "--player", "mpv", "--mpv-cmd", MPV]
    a_count = 1 + len(NAMES)

    # A: the long direct reading, paused before any audio, saved at 0.
    trace = os.path.join(fx, "trace-a")
    t = Term(env + [exe, "read", doc, *parts, "--session", session, "--trace", trace], WIDE, trace)
    need(t.until(t.frame), "A: first frame")
    need(t.key(" ", "TogglePause", lambda f: f["paused"] == "1"), "A: paused before audio")
    need(t.until(lambda: len(calls(log)) == a_count
                 and t.frame()["generated"] == str(sum(c["ms"] for c in calls(log))), 60),
         "A: every sentence spoken", f"{len(calls(log))} of {a_count}, {t.frame().get('generated')} ms")
    if t.frame()["view"] != "spoken":
        need(t.key("t", "ToggleView", lambda f: f["view"] == "spoken"), "A: spoken view")
    need(t.key("a", "Restart", lambda f: f["pos"] == "0" and f["paused"] == "1"), "A: at 0, paused")
    j = save(t, session, "A")
    need(len(j["renditions"]) == 1 and len(j["renditions"][0]["sentences"]) == a_count,
         "A: one rendition of every paragraph", [len(r["sentences"]) for r in j["renditions"]])
    quit_fixture(t, "A")

    # B: the short summary from a recorded reply, then back to A and saved.
    trace = os.path.join(fx, "trace-b")
    t = Term(env + [exe, "open", session, "--add", "summary", "--deltas", reply, *parts, "--trace", trace],
             WIDE, trace)
    need(t.until(lambda: t.frame()["rendition"] == "2"), "B: added as the second rendition")
    need(t.until(lambda: len(calls(log)) == a_count + len(SUMMARY)
                 and t.frame()["generated"] == str(sum(c["ms"] for c in calls(log)[a_count:])), 30),
         "B: every summary sentence spoken", len(calls(log)) - a_count)
    need(t.key("n", "NextRendition", lambda f: f["rendition"] == "1" and f["paused"] == "1"
               and f["pos"] == "0" and f["view"] == "spoken"), "A active again, paused at 0, spoken view")
    j = save(t, session, "A and B")
    quit_fixture(t, "B")
    shape = {"renditions": [(r["mode"], len(r["sentences"]), r["audio"]) for r in j["renditions"]],
             "active": j["active"], "view": j["view"], "positions": j["positions"]}
    need(shape == {"renditions": [("direct", a_count, "audio-1.wav"), ("summary", len(SUMMARY), "audio-2.wav")],
                   "active": 0, "view": "spoken", "positions": [0, 0]},
         "session holds long A and short B, A active, spoken, both at 0", shape)
    return session


def run(exe, fixture_exe, root):
    tmp = os.path.join(root, "tmp")
    os.mkdir(tmp)
    # Speech and audio files go to the reader's own temporary directory.
    env = ["/usr/bin/env", "KKS_MPV_ARGS=--ao=null", f"TMPDIR={tmp}"]
    print(f"reader {exe}\nfixture made by {fixture_exe}\nmpv {MPV} --ao=null\n", flush=True)
    session = make_fixture(fixture_exe, root, env)
    need(os.listdir(tmp) == [], "fixture runs left no private audio", os.listdir(tmp))
    v = Verdict()
    trace = os.path.join(root, "trace")
    t = Term(env + [exe, "open", session, "--player", "mpv", "--mpv-cmd", MPV, "--trace", trace], WIDE, trace)

    top = t.until(lambda: t.frame().get("size") == f"{WIDE}x{ROWS}" and t.shows(FIRST) and t.frame())
    need(top, "the session opens", "" if top else t.s.screen.dump())
    v.check(top["view"] == "spoken" and top["rendition"] == "1" and top["paused"] == "1"
            and top["pos"] == "0" and top["top"] == "0" and top["follow"] == "1",
            "opens on A, spoken, paused at 0, at the top", {k: top[k] for k in ("view", "rendition", "paused", "pos", "top", "follow")})
    v.check(not t.shows("Rookhaven"), "the held word starts off screen")
    group = t.group()
    v.check(any("mpv" in c and "--ao=null" in c for c in group), "real mpv runs with null audio in the reader's group",
            [c[:100] for c in group if "mpv" in c])

    # Hold the place: j until the held paragraph opens the first body row.
    held = None
    for _ in range(200):
        f = t.key("j", "LineDown")
        if not f:
            break
        if t.row0().startswith(HELD):
            held = f
            break
    if not v.check(held is not None, f"j holds “{HELD}” on the first body row",
                   "" if held else t.s.screen.dump()):
        return v, t
    top80 = int(held["top"])
    v.check(held["follow"] == "0" and held["paused"] == "1" and top80 > 2 * ROWS,
            "held well below the top, detached, still paused", {"top": top80, "follow": held["follow"]})

    f = t.key("t", "ToggleView", lambda f: f["view"] == "original")
    v.check(bool(f), "t shows the original", f and f["view"])
    t.s.resize(ROWS, NARROW)
    f = t.until(lambda: t.frame()["size"] == f"{NARROW}x{ROWS}" and t.frame()["view"] == "original"
                and t.shows(FIRST) and t.frame())
    v.check(bool(f), f"resized to {NARROW} columns in the original", f and f["size"])
    f = t.key("t", "ToggleView", lambda f: f["view"] == "spoken" and t.row0() != "")
    top60 = int(f["top"]) if f else -1
    v.check(f and f["follow"] == "0" and t.row0().startswith(HELD) and top60 != top80,
            f"t back: “{HELD}” still on the first row, reflowed", {"top": (top80, top60), "row 1": t.row0()})

    f = t.key("n", "NextRendition", lambda f: f["rendition"] == "2" and t.shows(B_TEXT))
    v.check(f and f["view"] == "spoken" and f["paused"] == "1" and not t.shows("Rookhaven"),
            "n shows B's own text, paused", {"rendition": f and f["rendition"], "rows": t.body()[:4]})

    f = t.key("n", "NextRendition", lambda f: f["rendition"] == "1" and t.row0() != "")
    v.check(bool(f), "n returns to A", f and f["rendition"])
    v.check(f and t.row0().startswith(HELD) and f["top"] == str(top60) and f["follow"] == "0",
            f"back on A, “{HELD}” is again on the first body row",
            {"want top": top60, "top": f and f["top"], "follow": f and f["follow"], "row 1": t.row0()})

    f = t.key("f", "Follow", lambda f: f["follow"] == "1" and t.shows(FIRST))
    v.check(f and f["top"] == "0" and f["sentence"] == "0" and f["word"] == FIRST and f["pos"] == "0"
            and f["paused"] == "1" and FIRST in t.s.screen.inverse()
            and any(FIRST in line for line in P.marked(t.s)),
            f"f follows the paused voice on A's first word “{FIRST}”",
            {k: f and f[k] for k in ("top", "sentence", "word", "pos", "paused")} | {"inverse": t.s.screen.inverse()})
    return v, t


def finish(v, t, tmp):
    t.s.send("q")
    try:
        r = t.s.finish()
    except AssertionError as e:
        v.check(False, "q exits", str(e).splitlines()[0])
        return
    print("cleanup:", json.dumps(r, ensure_ascii=False))
    v.check(any(k == "cmd" and line.split()[1] == "Quit" for k, _, line in t.records()), "q handled")
    v.check(r["exit_status"] == 0, "exit status 0", r["exit_status"])
    v.check(r["termios_restored"], "terminal settings restored (PENDIN excluded)", r["termios_raw_differences"])
    v.check(r["left_alternate_screen"] and r["cursor_shown"] and r["mouse_reporting_off"],
            "alternate screen left, cursor shown, mouse reports off")
    v.check(r["ps_exit"] == 0 and r["ps_listed_self"] and r["processes_left_in_group"] == [],
            "no process left in the reader's group", r["processes_left_in_group"])
    closed = [line for k, _, line in t.records() if k == "closed"]
    v.check(closed and "worker_joined=1" in closed[-1], "player closed and worker joined", closed[-1:])
    v.check(os.listdir(tmp) == [], "the reader's private audio removed", os.listdir(tmp))


def main():
    args = sys.argv[1:]
    exe, fixture_exe, keep = EXE, None, "--keep" in args
    if "--exe" in args:
        exe = os.path.abspath(args[args.index("--exe") + 1])
    if "--fixture-exe" in args:
        fixture_exe = os.path.abspath(args[args.index("--fixture-exe") + 1])
    root = tempfile.mkdtemp(prefix="kks-held-")
    try:
        v, t = run(exe, fixture_exe or exe, root)
        finish(v, t, os.path.join(root, "tmp"))
    except FixtureError as e:
        print(f"\nNO VERDICT: the fixture failed ({e}). Evidence in {root}")
        return 2
    finally:
        reap()
    if v.failed:
        print(f"\nFAILED {len(v.failed)}: {v.failed}\nEvidence in {root}")
        return 1
    print("\nHELD PLACE PASSED")
    if keep:
        print(f"Evidence in {root}")
    else:
        shutil.rmtree(root, ignore_errors=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
