"""Exercise two independent station clients on an isolated exchange."""

import asyncio
import json
import signal
import socket
import sys


# One child with a private duplex gate. A peer close is observable even
# when the last acknowledgement and shutdown arrive in the same turn.
HELPER = r"""
import socket
import sys

if sys.argv[2:] != ["open", "revoked"]:
    raise SystemExit(1)
with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as gate:
    gate.connect("gate")
    gate.sendall(b"E")
    if gate.recv(1) != b"P":
        raise SystemExit(1)
    gate.sendall(b"H")
    if gate.recv(1) != b"R":
        raise SystemExit(1)
    print("attempts 2\nreviews 1\nlink attempt 1 failed\nlink attempt 8 succeeded\nlink review public tail", flush=True)
    gate.sendall(b"D")
"""

HISTORY = dict(result="ok", basis="saved", attempts=2, reviews=1,
               links=["attempt 1 failed", "attempt 8 succeeded", "review public tail"])


async def readers(home, binary, address, catalog, *, serving, client, isolated, expected):
    worker, caller = home / "parallel-worker", home / "parallel-caller"
    worker.mkdir(mode=0o700)
    caller.mkdir(mode=0o700)
    helper = worker / "helper"
    helper.write_text(f"#!{sys.executable} -IB\n" + HELPER)
    helper.chmod(0o700)

    async def public(revision, reply):
        query = dict(action="read", case="membership", revision=revision, role="decision")
        answer = await client(caller, binary, address, query)
        if json.dumps(answer, sort_keys=True) != json.dumps(reply, sort_keys=True):
            raise RuntimeError("misdirected public reply")

    async def pair(disconnect):
        loop = asyncio.get_running_loop()
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as listener:
            listener.setblocking(False)
            listener.bind(str(worker / "gate"))
            listener.listen(1)
            first = await asyncio.create_subprocess_exec(
                binary, "call", "--server", address, stdin=asyncio.subprocess.PIPE,
                stdout=asyncio.subprocess.PIPE, stderr=asyncio.subprocess.PIPE, **isolated(caller))
            try:
                async with asyncio.timeout(10):
                    first.stdin.write(b'{"action":"history","basis":"saved"}')
                    first.stdin.close()
                    gate, _ = await loop.sock_accept(listener)
                    with gate:
                        async def expect(data):
                            if await loop.sock_recv(gate, 1) != data:
                                raise RuntimeError(f"helper failed to acknowledge {data!r}")
                        await expect(b"E")
                        if disconnect:
                            first.kill()
                            out, err = await first.communicate()
                            if first.returncode != -signal.SIGKILL or out or err:
                                raise RuntimeError("first client did not disconnect cleanly")

                        await public(expected["revision"], expected)
                        # A serial worker can answer B after timing out A. Require
                        # a fresh acknowledgement after B, before releasing A.
                        try:
                            await loop.sock_sendall(gate, b"P")
                        except BrokenPipeError as err:
                            raise RuntimeError("history helper ended before public reply") from err
                        await expect(b"H")
                        await loop.sock_sendall(gate, b"R")
                        await expect(b"D")
                        await expect(b"")
                    if not disconnect:
                        out, err = await first.communicate()
                        want = json.dumps(HISTORY, separators=(",", ":")).encode() + b"\n"
                        if first.returncode != 0 or err or out != want:
                            raise RuntimeError("misdirected history reply")
                    await public("0" * 40, dict(result="refused", reason="revision unavailable"))
            finally:
                (worker / "gate").unlink(missing_ok=True)
                if first.returncode is None:
                    first.kill()
                    await first.wait()

    async with serving(worker, binary, "serve", "--server", address, "--catalog", catalog,
                       "--history-reader", helper, "--history-dir", worker):
        await pair(False)
        await pair(True)
