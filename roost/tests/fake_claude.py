#!/usr/bin/env python3
import json
import sys
import uuid
import signal

assert sys.argv[1:6] == ["--print","--verbose","--output-format","stream-json","--include-partial-messages"]
session = sys.argv[7] if sys.argv[6:7]==["--resume"] else str(uuid.uuid4())
text = sys.stdin.read()
def send(t,**fields):
    print(json.dumps(dict(type=t, **fields)), flush=True)

send("system",session_id=session)
send("stream_event",event=dict(type="message_start", message=dict(id="msg")))
send("stream_event",event=dict(type="content_block_delta", delta=dict(type="text_delta",text="interim")))
if text=="hold":
    signal.pause()
send("assistant",message=dict(id="msg",content=[dict(type="text",text="Reply to "+text)]))
send("result",result="Reply to "+text,usage=dict(input_tokens=5,cache_read_input_tokens=10,output_tokens=4))
