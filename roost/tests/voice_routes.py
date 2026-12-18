"""Drive private copies of Roost with silent, failing and recovering sibling helpers."""
from pathlib import Path
import re
import shutil
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import smoke

# These replace the sibling executables, including in the absence of any
# environment overrides. Neither a service nor an audio device is involved.
HELPER = r'''#!/usr/bin/env python3
from pathlib import Path
import os
import sys

route = os.environ["ROOST_VOICECORE"] if sys.argv[1:] == ["dictate"] else "local"
count = Path(route)
if not count.exists():
    count.touch()
    print(" partial", end="\0", flush=True)
    sys.exit(7)
Path("last-route").write_text(route)
print(" retry", end="\0", flush=True)
assert sys.stdin.readline() == "\n"
print(" recovered")
'''


def run():
    directory = smoke.directory
    smoke.binary = Path(shutil.copy2(smoke.binary, directory / "roost"))
    for name in ("roost-dictate", "roost-voicecore"):
        helper = directory / name
        helper.write_text(HELPER)
        helper.chmod(0o700)
    smoke.cli("ask", "seed")
    try:
        before = smoke.check(1, "Completed seed")
        for flags, route, recovery in [
            ([], "Local mic", b"permissions"),
            (["--voicecore-private"], "Private VoiceCore", b"roost voice check"),
            (["--voicecore-shared"], "Shared VoiceCore", b"roost voice check --shared"),
        ]:
            t = smoke.Terminal(*flags, "attach", "1")
            t.expect(b"1/1")
            t.send(b"kept")
            t.expect(b"kept")
            t.send(b"\x17d")
            frame = t.expect(recovery, plain=True)
            assert f"{route} (exit 7)".encode() in frame, frame
            t.send(b"\x17d")
            t.expect(b"kept partial retry", plain=True)
            t.send(b"\x17d")
            t.expect(b"Dictated into slot 1")
            t.send(b"!")
            frame = re.sub(rb"\x1b\[[0-9;]*m", b"", t.expect(b"kept partial recovered!", plain=True))
            assert frame.count(b"kept") == 1 and b"retry" not in frame, frame
            assert smoke.cli("show", "1") == before
            t.send(b"\x15")
            t.detach()
        t = smoke.Terminal("attach", "1")
        t.expect(b"1/1")
        t.send(b"/voice mic private\r")
        t.expect("local read · private dictation".encode(), plain=True)
        t.send(b"/voice read voicecore\r")
        t.expect("VoiceCore read · private dictation".encode(), plain=True)
        t.send(b"/voice read local\r")
        t.expect("local read · private dictation".encode(), plain=True)
        t.send(b"/voice mic shared\r")
        t.expect(b"may log shared audio", plain=True)
        t.send(b"\x15/voice\r")
        t.expect("✓ VoiceCore dictation · private".encode(), plain=True)
        t.send(b"voicecore shared\r")
        t.expect(b"can log microphone audio", plain=True)
        t.send(b"\x1b")
        t.expect(b"\x1b[20;4H")
        t.send(b"/voice status\r")
        t.expect("local read · private dictation".encode(), plain=True)
        t.send(b":voicecore dictation shared\r")
        t.expect(b"can log microphone audio", plain=True)
        t.send(b"\x19")
        t.expect("local read · SHARED dictation".encode(), plain=True)
        t.send(b"\x17d")
        t.expect(b"retry", plain=True)
        t.send(b"\x17d")
        t.expect(b"Dictated into slot 1")
        assert (directory / "last-route").read_text() == "shared"
        assert smoke.cli("show", "1") == before
        t.send(b"\x15")
        t.detach()
        smoke.env.update(ROOST_STT="", ROOST_TTS="")
        t = smoke.Terminal("--voicecore-private", "attach", "1")
        t.expect(b"1/1")
        t.send(b"\x17cvoice mode\r")
        frame = t.expect("✓ dictation off".encode(), plain=True)
        assert b"speech off" in frame and b"VoiceCore dictation" not in frame, frame
        t.send(b"\x1b")
        t.expect(b"\x1b[20;4H")
        t.send(b"\x17d")
        t.expect(b"Dictation disabled")
        t.detach()
        print("Independent routes, overrides, shared confirmation and retries with unsent draft OK")
    finally:
        smoke.cli("stop", "--force")


if __name__ == "__main__":
    smoke.directory.mkdir(mode=0o700)
    try:
        run()
    finally:
        shutil.rmtree(smoke.directory)
