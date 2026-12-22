"""Exercise the installed helper over real WebSockets with generated PCM.
No model, microphone, speakers, account, extra modules or services required.
"""
import base64
import hashlib
import json
import math
import sys
from pathlib import Path
import shutil
import struct
import subprocess
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

sys.path.insert(0,str(Path(__file__).resolve().parent))
from smoke import Terminal, binary, cli, check, env, directory

class Peer(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def frame(self):
        head = self.rfile.read(2)
        if not head:
            return None
        op, size = head
        if op & 15 == 8:
            return None
        assert op & 128 and size & 128
        size &= 127
        if size >= 126:
            size = int.from_bytes(self.rfile.read(2 if size == 126 else 8), "big")
        assert size <= 524288
        mask = self.rfile.read(4)
        data = bytes(x ^ mask[i % 4] for i, x in enumerate(self.rfile.read(size)))
        return json.loads(data) if op & 15 == 1 else data

    def emit(self, value):
        pcm = isinstance(value, bytes)
        body = value if pcm else json.dumps(value).encode()
        if len(body) < 126:
            length = bytes([len(body)])
        elif len(body) <= 65535:
            length = b"\x7e" + struct.pack(">H", len(body))
        else:
            length = b"\x7f" + struct.pack(">Q", len(body))
        self.wfile.write(bytes([130 if pcm else 129]) + length + body)

    def do_GET(self):
        self.connection.settimeout(5)
        self.close_connection = True
        if self.path == "/v1/audio/voices":
            body = b'{"voices":["test_voice","one_more"]}'
            self.send_response(200)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        assert self.path in ("/v1/stream", "/v1/private/stream")
        self.send_response(101)
        key = self.headers["Sec-WebSocket-Key"] + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
        self.send_header("Connection", "Upgrade")
        self.send_header("Upgrade", "websocket")
        self.send_header("Sec-WebSocket-Accept", base64.b64encode(hashlib.sha1(key.encode()).digest()).decode())
        self.end_headers()
        first = self.frame()
        case = self.server.case
        try:
            if first.get("type") == "say":
                self.say(first, case)
            else:
                self.listen(first, case)
        finally:
            self.server.finished.set()

    def say(self, request, case):
        self.server.says.append(request)
        assert request["id"] == 1 and self.path == "/v1/stream"
        assert request["style"] == "test_voice" and request["speed"] == 1.2
        if case == "wait":
            self.server.ready.set()
            assert self.frame() is None
            return
        if case == "refuse":
            self.emit(dict(type="error", id=1, message="do not show arbitrary service text"))
            return
        rate = case if type(case) is int else 24000
        self.emit(dict(type="begin", id=7 if case == "wrong-id" else 1, format="f32le",
                       channels=1, sample_rate=rate))
        if case == "wrong-id":
            return
        # Ten sinusoidal periods every 10 ms. Each block starts at a
        # zero crossing. A lost packet, rate or layout error is detectable.
        count = rate // 10
        block = struct.pack(f"<{count}f", *(math.sin(2*math.pi*i*1000/rate)/8 for i in range(count)))
        if case == "too-long":
            self.emit(block * 160)
            return
        if case == "odd":
            self.emit(b"x")
            return
        if case == "nan":
            self.emit(struct.pack("<f", float("nan")))
            return
        self.emit(block)
        self.emit(dict(type="word", word="blue", id=1, start_ms=0, end_ms=80))
        self.emit(block)
        self.emit(dict(type="spoken", id=1, bytes=0 if case == "truncated" else len(block)*2, ms=200))

    def listen(self, request, case):
        self.server.heard.append((self.path, request))
        assert request["sample_rate"] == 16000 and request["channels"] == 1 and request["format"] == "f32le"
        private = self.path == "/v1/private/stream"
        assert private == (request.get("private") is True)
        status = dict(type="status", model="test")
        if private and case != "unconfirmed":
            status["private"] = 1 if case == "numeric" else True
        self.emit(status)
        if case in ("unconfirmed", "numeric"):
            assert self.frame() is None, "audio sent before private acknowledgement"
            return
        while True:
            frame = self.frame()
            if frame == {"type": "finish"}:
                break
            assert type(frame) is bytes and 0 < len(frame) <= 1280 and len(frame) % 4 == 0
            assert len(self.server.audio) % 1280 == 0, "short packet before end"
            self.server.audio.extend(frame)
            if case == "live" and len(self.server.audio) == 1280:
                self.emit(dict(type="partial", text="The blue"))
                assert self.server.ready.wait(8), "draft missing before final"
                self.emit(dict(type="partial", text="The blue boat"))
                assert self.server.more.wait(8), "second revision missing"
        if case == "overflow":
            self.emit(dict(type="final", text="a"*70000))
            self.emit(dict(type="final", text="b"*70000))
            return
        if self.server.audio:
            self.emit(dict(type="partial", text="discard me"))
            self.emit(dict(type="final", text="  The blue boat  "))
            self.emit(dict(type="final", text="is lost." if case == "mismatch" else "arrives at seven."))
        if case != "lost":
            self.emit(dict(type="done"))

class Service(ThreadingHTTPServer):
    def handle_error(self, request, address):
        self.failed = True
        super().handle_error(request,address)

    def reset(self, case):
        self.says, self.heard, self.audio = [], [], bytearray()
        self.case = case
        self.ready, self.finished = threading.Event(), threading.Event()
        self.more = threading.Event()

def run(peer):
    server = "ws://localhost:" + str(peer.server_port)
    env.update(ROOST_MOUTH=server, ROOST_EARS=server, ROOST_VOICE_STYLE="test_voice", ROOST_VOICE_SPEED="1.2")
    alias = directory / "roost"
    alias.symlink_to(binary)
    def voice(*args, good=True):
        p = subprocess.run([alias,"voice",*args], cwd=directory, env=env, capture_output=True, timeout=10)
        assert (p.returncode == 0) == good, (args,p.returncode,p.stdout,p.stderr)
        return (p.stdout if good else p.stderr).decode()

    assert "Ctrl-W" in voice()
    for key, invalid in [("ROOST_MOUTH",server+"/ignored"),("ROOST_VOICE_SPEED","nan")]:
        old = env[key]
        env[key] = invalid
        assert key in voice("verify", good=False)
        env[key] = old
    assert not peer.says and not peer.heard
    # Invalid settings for the unused direction cannot disable playback.
    env["ROOST_EARS"] = server + "/invalid"
    assert voice("voices").splitlines() == ["test_voice","one_more"]
    env["ROOST_EARS"] = server
    assert not (directory / ".roost").exists()
    # A speech-output outage is not a dictation failure. Never capture,
    # synthesize or send any audio to diagnose the recognition route.
    env.update(ROOST_MOUTH=server+"/invalid", ROOST_VOICE_SPEED="nan")
    for mode in ("private", "shared"):
        peer.reset("check")
        assert mode in voice("mic-check", "--"+mode)
        assert not peer.audio and not peer.says and len(peer.heard)==1
        assert peer.heard[0][0]==("/v1/stream" if mode=="shared" else "/v1/private/stream")
    peer.reset("unconfirmed")
    assert "Private handshake failed" in voice("mic-check", "--private", good=False)
    assert not peer.audio and len(peer.heard)==1
    env.update(ROOST_MOUTH=server, ROOST_VOICE_SPEED="1.2")
    for shared in (False, True):
        peer.reset("check")
        assert ("shared" if shared else "private") in voice("check", *(["--shared"] if shared else []))
        assert not peer.audio and len(peer.heard) == 1
        peer.reset("verify")
        result = voice("verify", *(["--shared"] if shared else []))
        assert "The blue boat arrives at seven." in result and "discard" not in result
        assert len(peer.heard)==len(peer.says)==1
        assert peer.heard[0][0] == ("/v1/stream" if shared else "/v1/private/stream")
        assert abs(len(peer.audio)-12800) <= 256 and any(peer.audio), len(peer.audio)
    for rate in (8000,16000,24000,44100,48000,96000):
        peer.reset(rate)
        voice("verify")
        signal = [v for v, in struct.iter_unpack("<f",peer.audio)]
        assert abs(len(signal)-3200)<=64, (rate,len(signal))
        crossings = sum(a<=0<b for a,b in zip(signal,signal[1:]))
        rms = math.sqrt(sum(v*v for v in signal)/len(signal))
        assert abs(crossings-200)<=3 and .085<rms<.092, (rate,crossings,rms)
    for case, reason in [("too-long","Unexpectedly long"),("overflow","exceeds 128 KiB"),
                         ("odd","Invalid VoiceCore audio"),("mismatch","did not match"),("wrong-id","response ID"),("nan","Non-finite"),("truncated","Incomplete"),
                         ("unconfirmed","no audio sent"),("numeric","no audio sent"),("lost","interrupted")]:
        peer.reset(case)
        assert reason in voice("verify",good=False), case
        assert len(peer.heard)<=1
        if case in ("unconfirmed","numeric"):
            assert not peer.audio and peer.heard[0][0] == "/v1/private/stream"
    assert not peer.failed
    print("VoiceCore framing, private acknowledgement, finish, conversion, final text and failures OK")
    # Feed generated PCM through the release helper. Withhold final words
    # until two different partials have actually reached the terminal.
    # The private input route deliberately refuses before microphone access.
    cli("start")
    try:
        cli("ask","synthetic")
        check(1,"Completed synthetic")
        peer.reset("live")
        stub = directory / "verify-mic"
        stub.write_text(f'#!/bin/sh\nexec "{binary.with_name("roost-voicecore")}" verify\n')
        stub.chmod(0o700)
        env["ROOST_STT"] = str(stub)
        try:
            live = Terminal("attach","1")
            live.expect(b"Dictate  Ctrl-W d", plain=True)
            live.send(b"keep ")
            live.expect(b"keep ")
            live.mouse(5,22)
            live.expect(b"keep The blue", plain=True)
            peer.ready.set()
            live.expect(b"keep The blue boat", plain=True)
            assert "boat" not in cli("show","1")
            live.mouse(5,22)
            peer.more.set()
            live.expect(b"keep The blue boat arrives at seven.", plain=True)
            assert "boat" not in cli("show","1")
            live.send(b"\x15")
            live.detach()
        finally:
            peer.ready.set()
            peer.more.set()
            del env["ROOST_STT"]
        env["ROOST_TOP"]="voice slot name"
        term = Terminal("--voicecore-private","attach","1")
        assert b"private mic" in term.expect(b"1/1")
        peer.reset("wait")
        term.send(b"\x17r")
        term.expect(b"Preparing speech")
        assert peer.ready.wait(5)
        assert peer.says[0]["text"]=="Completed synthetic 🪶"
        term.send(b"\x17r")
        assert peer.finished.wait(5)
        peer.reset("refuse")
        term.send(b"\x17r")
        term.expect(b"VoiceCore refused speech")
        peer.reset("unconfirmed")
        term.send(b"\x17d")
        term.expect(b"no audio sent")
        assert peer.finished.wait(5) and len(peer.heard)==1 and not peer.audio
        term.send(b"/voice shared\r")
        term.expect(b"may log shared audio")
        term.send(b" confirm\r")
        assert b"SHARED mic" in term.expect(b"SHARED dictation")
        term.mouse(4,1)
        term.expect("✓ VoiceCore dictation · shared".encode(), plain=True)
        term.send(b"local mic\r")
        term.expect(b"local dictation")
        term.send(b"/voice local\r")
        term.expect(b"Local helpers")
        term.send(b"\x17a")
        term.expect(b"Speak new replies")
        term.send(b"/voice mic private\r")
        term.expect(b"local read \xc2\xb7 private dictation")
        term.send(b"/voice read voicecore\r")
        term.expect(b"auto-read off")
        assert "/voice" not in cli("show","1")
        term.detach()
        # Deliberately fail the private handshake before requesting mic
        # permission. Invalid speech settings cannot obstruct that check.
        env.update(ROOST_MOUTH=server+"/invalid", ROOST_VOICE_SPEED="nan")
        peer.reset("unconfirmed")
        term = Terminal("--voicecore-private","attach","1")
        term.expect(b"1/1")
        term.send(b"\x17d")
        term.expect(b"no audio sent")
        assert peer.finished.wait(5) and len(peer.heard)==1 and not peer.audio
        term.detach()
        env.update(ROOST_MOUTH=server, ROOST_VOICE_SPEED="1.2")
        # Explicit per-direction settings outrank a profile, including
        # an empty path. Never advertise private recognition in this case.
        env.update(ROOST_STT="",ROOST_TTS="")
        term=Terminal("--voicecore-private","attach","1")
        assert b"STT override" in term.expect(b"1/1")
        term.send(b"/voice status\r")
        label=term.expect(b"dictation off")
        assert b"speech off" in label and b"private dictation" not in label
        term.send(b"\x17d")
        term.expect(b"Dictation disabled")
        term.send(b"\x17r")
        term.expect(b"Speech disabled")
        term.detach()
        assert not peer.failed
        print("Read, cancel, refusal before mic, mode changes, symlink and terminal restoration OK")
    finally:
        cli("stop","--force")

if __name__=="__main__":
    assert __debug__
    directory.mkdir(mode=0o700)
    with Service(("127.0.0.1",0),Peer) as peer:
        peer.failed=False
        peer.reset("initial")
        threading.Thread(target=peer.serve_forever,daemon=True).start()
        try:
            run(peer)
        finally:
            peer.shutdown()
    shutil.rmtree(directory)
