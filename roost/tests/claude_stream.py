#!/usr/bin/env python3
"""A private CLI double for repeated turns, split blocks and interrupted streams."""
import json
import os
import signal
import sys
import uuid

args=sys.argv[1:]
def arg(flag):
    return args[args.index(flag)+1] if flag in args else None

assert arg("--output-format")=="stream-json" and "--include-partial-messages" in args
resume=arg("--resume")
session=resume or str(uuid.uuid4())
def send(kind,**values):
    print(json.dumps(dict(type=kind,session_id=session,**values)),flush=True)

def turn(text):
    send("system",subtype="init",model="fixture")
    if text=="bad":
        print("{",flush=True)
        signal.pause()
    if text=="mismatch":
        print(json.dumps(dict(type="result",session_id=str(uuid.uuid4()),result="wrong slot")),flush=True)
        return
    if text=="exit":
        sys.exit(0)
    if text=="denied":
        send("result",subtype="error_during_execution",is_error=True,errors=["fixture refusal"])
        return
    if text=="control":
        send("control_request",request={"subtype":"can_use_tool"})
        signal.pause()
    if text=="oversize":
        print("x"*(16<<20),flush=True)
        return
    print(json.dumps(dict(type="result",session_id="nested",parent_tool_use_id="nested-call",result="wrong slot")),flush=True)
    message="msg-one"
    send("stream_event",event=dict(type="message_start",message=dict(id=message)))
    for i,part in enumerate(["First block","Last block"]):
        send("stream_event",event=dict(type="content_block_delta",index=i,delta=dict(type="text_delta",text="in flight")))
        if text=="hold":
            signal.pause()
        send("assistant",message=dict(id=message,content=[dict(type="text",text=part)]))
    send("assistant",message=dict(id=message,content=[dict(type="tool_use",id="t1",name="Read",input={"file_path":"book"})]))
    send("user",message=dict(content=[dict(type="tool_result",tool_use_id="t1",content=[dict(type="text",text="Contents of book"),dict(type="image",source="unwanted-binary")])]))
    send("assistant",message=dict(id="msg-two",content=[dict(type="text",text=f"Reply {text} pid={os.getpid()} resumed={bool(resume)}")]))
    send("result",subtype="success",is_error=False,result="duplicate",usage=dict(input_tokens=2,cache_read_input_tokens=3,output_tokens=7))

if arg("--input-format")=="stream-json":
    for line in sys.stdin:
        item=json.loads(line)
        if item["type"]=="control_request" and item["request"]["subtype"]=="interrupt":
            sys.exit(0)
        assert item["type"]=="user" and item["parent_tool_use_id"] is None
        assert item["message"]["role"]=="user"
        turn(item["message"]["content"])
else:
    turn(sys.stdin.read())
