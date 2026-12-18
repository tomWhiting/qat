#!/usr/bin/env python3
"""A single take with no microphone. Only the desktop text protocol is accepted."""
import json
import os
import sys
from pathlib import Path

assert sys.argv[1:]==["--desktop-worker"]
assert os.getenv("KKS_VOICE_CHANNELS")=="text" and "KKS_CONSENTED_VOICES" not in os.environ
assert all("ROOST_"+k not in os.environ for k in ("THREAD","TURN","SLOT","ITEM"))
if os.getenv("ROOST_KKS_BACKEND")=="remote":
    assert os.getenv("KKS_DICTATION")=="remote" and os.getenv("KKS_VOICE_TUNNEL_PORT")=="47443"
else:
    assert os.getenv("KKS_DICTATION")=="local" and "KKS_VOICE_TUNNEL_PORT" not in os.environ
def send(kind,text=""):
    print(json.dumps(dict(kind=kind,text=text,original="unsubstituted",level=3)),flush=True)

assert sys.stdin.buffer.read(1)==b"m"
send("model","local")
send("device","Built-in")
send("retry")
send("listening")
send("signal","not speech")
send("additional-status","not speech")
send("level")
send("segment","ignored")
send("draft","green café")
key=sys.stdin.buffer.read(1)
if not key:
    Path("released").touch()
    sys.exit(0)
assert key==b"s"
mode=os.getenv("FIXTURE")
if mode=="error":send("error","listener refused")
elif mode=="large":send("final","x"*131073)
elif mode=="pcm":send("pcm","unwanted")
elif mode=="missing":pass
elif mode=="malformed":print("bad")
else:
    send("final","Green café on Tuesday")
    if mode=="exit":sys.exit(1)
