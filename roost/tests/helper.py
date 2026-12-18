#!/usr/bin/env python3
"""Speech, clipboard and history doubles. Never access audio devices."""
import json
import os
from pathlib import Path
import sys

op = Path(sys.argv[0]).name
if op=="status":
    meta=json.load(sys.stdin)
    assert "text" not in meta and meta["thread"]==os.environ["ROOST_THREAD"]
    if meta["slot"]==1 and "ROOST_HOLD_FIRST" in os.environ:
        import time
        Path("pending").touch()
        while not Path("release").exists(): time.sleep(.005)
    with Path("status.jsonl").open("a") as log: print(json.dumps(meta),file=log)
    print(f'Custom {meta["slot"]} {meta["agent"]} {meta["user"]}\033[2J')
    print("hidden second line")
elif op == "stream":
    assert os.environ["ROOST_STT_STREAM"]=="1"
    sys.stdout.buffer.write("green café\0".encode())
    sys.stdout.buffer.flush()
    assert sys.stdin.readline()=="\n"
    if Path("hold-final").exists():
        import time
        while Path("hold-final").exists(): time.sleep(.005)
    if Path("fail-final").exists():
        print("Final recognition failed",file=sys.stderr)
        sys.exit(1)
    print(Path("final").read_text() if Path("final").exists() else "Green café on Tuesday")
elif op == "stt":
    if os.environ["ROOST_SLOT"]=="2":
        print("No microphone available",file=sys.stderr)
        sys.exit(1)
    assert sys.stdin.readline() == "\n"
    print("Draft résumé\nsecond line")
elif op == "history":
    if os.environ["ROOST_OPERATION"]=="get":
        assert os.environ["ROOST_ITEM"]=="i-1928" and os.environ["ROOST_TURN"]=="t-1928"
    elif os.environ["ROOST_OPERATION"]=="search":
        assert os.environ["ROOST_QUERY"].startswith("entry")
    for i in range(2000):
        print(json.dumps(dict(thread=os.environ["ROOST_THREAD"], turn=f"t-{i}", id=f"i-{i}",
                              kind="agent", text=f"entry {i} — λ")))
elif op in ("tts", "copy"):
    Path(op+".json").write_text(json.dumps(dict(slot=os.environ["ROOST_SLOT"],
        thread=os.environ["ROOST_THREAD"], id=os.environ["ROOST_ITEM"], text=sys.stdin.read())))
else:
    raise ValueError(op)
