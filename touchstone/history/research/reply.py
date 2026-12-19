#!/usr/bin/env python3
"""Measure an offline reply through the release ts --stdio. Run from touchstone.

python3 -IB history/research/reply.py --max-mib 16 target/release/ts
python3 -IB history/research/reply.py --provider claude --max-mib 16 target/release/ts

All timings start at send. The peer waits for the first delta to arrive,
streams the rest, then repeats the reply in a single provider frame.
Report the server and --infer peaks separately, excluding the peer and Git.
Check every streamed, published and recorded byte before applying the budget.
"""
import fcntl
import hashlib
import json
import os
from pathlib import Path
import sys
import time

KIB = 1024
MIB = KIB ** 2
CHUNK = 4096
MAX_LINE = 16 * MIB  # roost/providers/transport.rs


def clock():
    return time.clock_gettime_ns(time.CLOCK_MONOTONIC)


def chunks(size):
    for i in range(size // CHUNK):
        yield (f"Line {i:07d} " + "x" * (CHUNK - 14) + "\n").encode()


def emit(**row):
    print(json.dumps(row), flush=True)


def full(size, **row):
    # A single JSON string on the wire, written without assembling the frame.
    before, after = json.dumps(row).encode().split(b'@@')
    write = sys.stdout.buffer.write
    write(before)
    for chunk in chunks(size):
        write(chunk.replace(b"\n", b"\\n"))
    write(after + b"\n")
    sys.stdout.flush()


def stream(size):
    for i, chunk in enumerate(chunks(size)):
        yield chunk.decode()
        if i == 0:
            # The provider may proceed only after the client sees the first delta.
            with Path("gate").open() as gate:
                fcntl.flock(gate, fcntl.LOCK_SH)
    Path("sent").write_text(str(clock()))


def codex(size):
    def request(method, result):
        packet = json.loads(input())
        assert packet["method"] == method
        if "id" in packet:
            emit(id=packet["id"], result=result)

    request("initialize", {})
    request("initialized", {})
    request("config/read", {"config": {}})
    request("thread/start", {"thread": {"id": "th"}})
    request("turn/start", {"turn": {"id": "one"}})
    ids = dict(threadId="th", turnId="one")
    item = dict(type="agentMessage", phase="final_answer", id="answer")
    emit(method="item/started", params=dict(**ids, item=dict(**item, text="")))
    for delta in stream(size):
        emit(method="item/agentMessage/delta", params=dict(**ids, itemId="answer", delta=delta))
    full(size, method="item/completed", params=dict(**ids, item=dict(**item, text="@@")))
    emit(method="turn/completed", params=dict(threadId="th", turn=dict(id="one", status="completed")))


def claude(size):
    def event(kind, **fields):
        emit(type="stream_event", event=dict(type=kind, **fields))

    tools = sys.argv[sys.argv.index("--allowedTools")+1].split(",")
    emit(type="system", subtype="init", tools=tools)
    assert json.loads(input())["type"] == "user"
    event("message_start", message={"id": "m"})
    event("content_block_start", index=0, content_block=dict(type="text", text=""))
    for delta in stream(size):
        event("content_block_delta", index=0, delta=dict(type="text_delta", text=delta))
    event("content_block_stop", index=0)
    full(size, type="assistant", message=dict(id="m", content=[dict(type="text", text="@@")]))
    full(size, type="result", subtype="success", is_error=False, result="@@")


if sys.argv[1:2] == ["debug"]:
    emit(models=[dict(slug="fixture")])
    sys.exit()
if sys.argv[1:2] in (["app-server"], ["--print"]):
    Path("infer").write_text(str(os.getppid()))
    (codex if sys.argv[1] == "app-server" else claude)(int(os.environ["SIZE"]))
    sys.stdin.read()
    sys.exit()

import argparse
import ctypes
import platform
import signal
import struct
import subprocess
import tempfile


def peak(pid):
    # Darwin rusage_info_v4, matching roost/research/conversation.py.
    if sys.platform == "darwin":
        lib = ctypes.CDLL(None, use_errno=True)
        buf = ctypes.create_string_buffer(512)
        if lib.proc_pid_rusage(pid, 4, buf):
            raise OSError(ctypes.get_errno(), "proc_pid_rusage")
        return struct.unpack_from("16x29Q", buf)[28] // KIB
    for line in Path(f"/proc/{pid}/status").read_text().splitlines():
        if line.startswith("VmHWM:"):
            return int(line.split()[1])
    raise ValueError("peak RSS unavailable")


def verify(reader, size):
    for chunk in chunks(size):
        assert reader.read(CHUNK) == chunk
    assert reader.read(1) == b""


def events(pipe):
    # An old Claude adapter repeats the whole reply as one preview.
    while line := pipe.readline(64 * KIB):
        if line.endswith(b"\n"):
            yield json.loads(line), len(line)
        else:
            assert b'"id":"commentary-' in line[:128], line[:128]
            count = len(line)
            while not line.endswith(b"\n"):
                line = pipe.readline(64 * KIB)
                assert line
                count += len(line)
            yield dict(event="oversize-preview"), count


def run(ts, work, size, provider):
    peer = work/"peer"
    peer.write_bytes(Path(__file__).read_bytes())
    peer.chmod(0o700)
    env = dict(PATH="/usr/bin:/bin", HOME=str(work), TOUCHSTONE_HOME=str(work/"home"),
               TOUCHSTONE_PROVIDER=provider, TOUCHSTONE_CODEX=str(peer),
               TOUCHSTONE_CLAUDE=str(peer), SIZE=str(size))
    with subprocess.Popen([ts, "--stdio"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          env=env, cwd=work) as child, (work/"gate").open("w") as gate:
        fcntl.flock(gate, fcntl.LOCK_EX)
        signal.signal(signal.SIGALRM, lambda *_: child.kill())
        signal.alarm(180)
        incoming = events(child.stdout)
        greeting, largest = next(incoming)
        assert greeting["provider"] == "touchstone"
        start = clock()
        child.stdin.write(b'{"op":"send","run":"one","text":"Reply"}\n')
        child.stdin.flush()
        first = item = session = None
        pending = iter(chunks(size))
        correction = None
        for event, length in incoming:
            largest = max(largest, length)
            kind = event["event"]
            if kind == "session":
                session = event["thread"]
            elif kind == "delta":
                if first is None:
                    first = clock()
                    fcntl.flock(gate, fcntl.LOCK_UN)
                if correction is None:
                    assert event["text"].encode() == next(pending)
                else:
                    correction.update(event["text"].encode())
            elif kind == "item" and event["id"].startswith("commentary-"):
                if event["text"]:
                    # Claude corrects the preview with a replacement and deltas.
                    correction = hashlib.sha256(event["text"].encode())
            elif kind == "item" and event["id"] == "answer":
                assert item is None
                item = clock()
                assert (event["start"], event["end"]) == (0, size) and "text" not in event
                path = Path(event["file"])
            elif kind == "error":
                raise AssertionError(event)
            elif kind == "done":
                done = clock()
                break
        else:
            raise AssertionError("missing completion")
        assert next(pending, None) is None
        if correction is not None:
            expected = hashlib.sha256()
            for part in chunks(size):
                expected.update(part)
            assert correction.digest() == expected.digest()
        sent = int((work/"sent").read_text())
        assert start < first < sent < item < done, (start, first, sent, item, done)
        def ms(t):
            return round((t-start)/1e6, 2)
        results = dict(provider=provider, MiB=size//MIB, max_line_bytes=largest,
                       first_ms=ms(first), full_frame_start_ms=ms(sent),
                       item_ms=ms(item), done_ms=ms(done), server_peak_KiB=peak(child.pid),
                       infer_peak_KiB=peak(int((work/"infer").read_text())))
        child.stdin.close()
        assert child.stdout.read() == b""
        assert child.wait(timeout=10) == 0
        signal.alarm(0)
    repo = work/"home"/"sessions"/session/"prime"
    name = path.relative_to(repo)
    with path.open("rb") as stream:
        verify(stream, size)
    with subprocess.Popen(["git", "show", f"HEAD:{name}"], cwd=repo, env=env,
                          stdout=subprocess.PIPE) as git:
        verify(git.stdout, size)
        assert git.wait(timeout=10) == 0
    print(results, flush=True)
    return max(results["server_peak_KiB"], results["infer_peak_KiB"]), largest


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--provider", choices=("codex", "claude"), default="codex")
    parser.add_argument("sizes", type=int, nargs="*", default=[1, 60])
    parser.add_argument("--max-mib", type=int, help="fail if either process exceeds this peak")
    args = parser.parse_intermixed_args()
    if min(args.sizes) < 1:
        parser.error("reply sizes must be positive MiB")
    binary = args.binary.resolve(strict=True)
    print(platform.platform(), binary, hashlib.sha256(binary.read_bytes()).hexdigest(), flush=True)
    for size in args.sizes:
        with tempfile.TemporaryDirectory(dir=Path(__file__).resolve().parents[2]/"target") as project:
            measured, length = run(binary, Path(project), size * MIB, args.provider)
        failures = []
        if length > MAX_LINE:
            failures.append(f"bridge line {length} bytes exceeds {MAX_LINE} bytes")
        if args.max_mib is not None and measured > args.max_mib * KIB:
            failures.append(f"peak {measured} KiB exceeds {args.max_mib} MiB")
        if failures:
            sys.exit("\n".join(failures))
