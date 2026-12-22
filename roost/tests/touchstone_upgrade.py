"""Cold start beside a device daemon predating Touchstone, without inference."""
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import threading

sys.path.insert(0, str(Path(__file__).resolve().parent))
from smoke import binary, cli, directory, env


def legacy(listener, reply):
    with listener.accept()[0] as peer:
        peer.settimeout(4)
        peer.sendall(b"\0\0\0\x0eroost-device/1")
        size = int.from_bytes(peer.recv(4, socket.MSG_WAITALL), "big")
        frame = peer.recv(size, socket.MSG_WAITALL)
        assert frame.startswith(b"touchstone\0")
        peer.sendall(len(reply).to_bytes(4, "big") + reply)


def test(ts):
    registry = directory / "registry"
    registry.mkdir(mode=0o700)
    env.update(HOME=str(directory), ROOST_DEVICE_DIR=str(registry), ROOST_TOUCHSTONE=str(ts))
    with socket.socket(socket.AF_UNIX) as listener:
        # Keep the checkout prefix out of the bounded Unix socket address.
        listener.bind(os.path.relpath(registry / "daemon.sock"))
        listener.listen()
        listener.settimeout(6)
        for reply in (b"device runtime limit reached", b"invalid runtime request", b"invalid host address"):
            worker = threading.Thread(target=legacy, args=(listener, reply))
            worker.start()
            try:
                if reply.startswith(b"device"):
                    cli("--provider","touchstone","start",ok=False)
                    assert not list((directory/".roost").glob("*.sock"))
                    continue
                if reply == b"invalid host address":
                    # Another provider owns the primary lane in this project.
                    env["ROOST_DEVICE_DIR"] = ""
                    cli("start")
                    env["ROOST_DEVICE_DIR"] = str(registry)
                snapshot = json.loads(cli("--provider","touchstone","start","--json"))
                assert Path(snapshot["path"]).name == ("touchstone.sock" if reply == b"invalid host address" else "host.sock")
                caps = subprocess.check_output([binary, "--provider", "touchstone", "capabilities"],
                    cwd=directory, env=dict(env, CODEX_TOOL_CALL_ID="another-invocation",
                                            CODEX_SESSION_ID="client", CODEX_THREAD_ID="thread",
                                            CODEX_VERSION="new-client"), timeout=5)
                assert b"managed" in caps
                wrong = subprocess.run([binary, "--provider","touchstone","list"], cwd=directory,
                    env=dict(env, TOUCHSTONE_HOME=str(directory/"other")), capture_output=True,timeout=5)
                assert wrong.returncode and b"identity" in wrong.stderr
                assert "touchstone" in cli("device")
                cli("--provider","touchstone","stop")
                if reply == b"invalid host address":
                    assert "codex" in cli("capabilities")
                    cli("stop")
            finally:
                worker.join()


if __name__=="__main__":
    assert __debug__
    directory.mkdir(mode=0o700)
    try:
        test(Path(sys.argv[1]).resolve(strict=True))
    finally:
        for provider in ("touchstone","codex"):
            subprocess.run([binary,"--provider",provider,"stop"],cwd=directory,env=env,capture_output=True,timeout=5)
        shutil.rmtree(directory)
