#!/usr/bin/env python3
"""A private CLI double for repeated turns, split blocks and interrupted streams."""
import json
import os
import signal
import select
import subprocess
from pathlib import Path
import sys
import uuid

def check_plugin(binary):
    """Drive the real stdio adapter with private peers. No model or files involved."""
    env=dict(os.environ, ROOST_CLAUDE=str(Path(__file__).resolve()), ROOST_CLAUDE_IDLE_SECS="60")
    with subprocess.Popen([binary],stdin=subprocess.PIPE,stdout=subprocess.PIPE,
                          bufsize=0,env=env) as child:
        def read(event=None,timeout=4):
            assert select.select([child.stdout], [], [], timeout)[0], ("timeout",event)
            obj=json.loads(child.stdout.readline())
            if event:
                assert obj["event"]==event,obj
            return obj
        def send(op,run,slot=1,**values):
            data=(json.dumps(dict(op=op,run=run,slot=slot,**values))+"\n").encode()
            assert child.stdin.write(data)==len(data)
        def rpc(run,method="get_context_usage",**params):
            send("control",run,thread=thread,method=method,params=params)
        try:
            assert {"approval","control"} <= set(read()["capabilities"])
            send("send","first",text="approve")
            thread=read("session")["thread"]
            ask=read("approval")
            assert ask["run"]=="first" and "Read" in ask["text"] and "book" in ask["text"],ask
            send("answer","first",slot=2,id=ask["id"],allow=True)
            send("answer","stale",id=ask["id"],allow=True)
            send("answer","first",id="wrong",allow=True)
            rpc("b","get_task_output",task_id="T-1")
            rpc("a")
            # Deliberately reversed, with an unrelated reply first.
            assert read("control")==dict(run="a",event="control",result={"tokens":123})
            assert read("control")==dict(run="b",event="control",result={"task_id":"T-1"})
            send("answer","first",id=ask["id"],allow=True)
            assert read("item")["text"]=="allow"
            read("done")
            send("send","replace",thread="unrelated",text="wrong conversation")
            assert "mismatch" in read("error")["text"]
            rpc("idle","get_usage")
            reply=read("control")
            assert reply["run"]=="idle" and "fixture" in reply["error"],reply
            send("control","mismatch",thread="wrong",method="get_usage",params={})
            assert "error" in read("control")
            for method in ("can_use_tool","initialize","interrupt","get_task_output"):
                rpc("invalid",method)
                assert "error" in read("control")
            rpc("spoof",subtype="interrupt")
            assert "error" in read("control")
            rpc("too-big","get_task_output",task_id="too-big")
            assert "1 MiB" in read("control")["error"]
            send("send","second",thread=thread,text="reject")
            deny=read("approval")
            assert deny["id"]!=ask["id"]
            send("answer","second",id=ask["id"],allow=True)
            send("answer","second",id=deny["id"],allow=False)
            assert read("item")["text"]=="deny"
            read("done")
            send("send","third",thread=thread,text="cancel")
            withdrawn=read("approval")
            assert read("cancelled")["id"]==withdrawn["id"]
            send("answer","third",id=withdrawn["id"],allow=True)
            assert read("item")["text"]=="cancelled"
            read("done")
            for prompt in ("other","overlarge","interactive"):
                send("send",prompt,thread=thread,text=prompt)
                assert read("item")["text"]=="refused"
                read("done")
            if "--timeout" in args:
                for n in range(4):
                    rpc(f"pending{n}","get_task_output",task_id="no-reply")
                rpc("full")
                assert "Too many" in read("control")["error"]
                expired=[read("control",timeout=13) for _ in range(4)]
                assert all("timed out" in e["error"] for e in expired)
                assert {e["run"] for e in expired}=={f"pending{n}" for n in range(4)}
            rpc("lost","get_usage")
            assert read("control")["error"]=="fixture error"
            rpc("broken","get_settings")
            assert "error" in read("control")
            rpc("gone","get_usage")
            assert "error" in read("control")
            child.stdin.close()
            assert child.wait(timeout=3)==0
            print("Claude control routing, approvals, cancellation, refusals and worker exit OK")
        finally:
            if child.poll() is None:
                child.kill()

args=sys.argv[1:]
if args[:1]==["--check"]:
    check_plugin(args[1])
    sys.exit(0)
def arg(flag):
    return args[args.index(flag)+1] if flag in args else None

assert arg("--output-format")=="stream-json" and "--include-partial-messages" in args
resume=arg("--resume")
session=resume or str(uuid.uuid4())
model=arg("--model")
def send(kind,**values):
    print(json.dumps(dict(type=kind,session_id=session,**values)),flush=True)

def control_item(item):
    global model
    assert item["type"]=="control_request",item
    kind=item["request"]["subtype"]
    if kind=="interrupt":
        sys.exit(0)
    def answer(request,result):
        send("control_response",response=dict(request_id=request["request_id"],subtype="success",response=result))
    if kind=="list_models":
        answer(item,dict(models=[dict(value="haiku",displayName="Haiku",description="Fast"),
                                 dict(value="sonnet",displayName="Sonnet",description="Other"),
                                 dict(value="unavailable",displayName="Denied",description="Fixture")]))
    elif kind=="set_model":
        if item["request"]["model"]=="unavailable":
            send("control_response",response=dict(request_id=item["request_id"],subtype="error",error="Model unavailable"))
            return
        model=item["request"]["model"]
        assert model in ("haiku","sonnet"),model
        answer(item,{})
    elif kind=="get_task_output":
        task=item["request"]["task_id"]
        if task=="no-reply":
            return
        if task=="too-big":
            return answer(item,{"data":"x"*(1<<20)})
        assert task=="T-1"
        another=json.loads(sys.stdin.readline())
        assert another["request"]==dict(subtype="get_context_usage"),another
        answer(dict(request_id="unrelated"),{})
        answer(another,dict(tokens=123))
        answer(item,dict(task_id="T-1"))
    elif kind=="get_context_usage":
        answer(item,dict(tokens=123))
    elif kind=="get_usage":
        send("control_response",response=dict(request_id=item["request_id"],subtype="error",error="fixture error"))
    elif kind=="get_settings":
        sys.exit(1)
    else:
        raise AssertionError(kind)

def permission(text):
    assert "--permission-prompt-tool=stdio" in args
    # The CLI can reuse IDs across turns. Roost must not reuse its own token.
    key='req"1'
    request=dict(subtype="can_use_tool",tool_name="Read",tool_use_id="tool1",input={"file_path":"book"})
    if text=="other":
        request=dict(subtype="hook_callback",callback_id="hook1",input={})
    if text=="interactive":
        request["requires_user_interaction"]=True
    if text=="overlarge":
        request["input"]["file_path"]="a"*32768
    send("control_request",request_id=key,request=request)
    if text=="approve":
        send("control_request",request_id=key,request=request)  # duplicate
    if text=="cancel":
        send("control_cancel_request",request_id=key)
        send("result",subtype="success",result="cancelled")
        return
    for raw in sys.stdin:
        item=json.loads(raw)
        if item["type"]=="control_request":
            control_item(item)
            continue
        assert item["type"]=="control_response",item
        body=item["response"]
        assert body["request_id"]==key,body
        if text in ("other","overlarge","interactive"):
            assert body["subtype"]=="error",body
            send("result",subtype="success",result="refused")
            return
        assert body["subtype"]=="success",body
        decision=body["response"]
        assert decision["toolUseID"]=="tool1" and "updatedPermissions" not in decision,decision
        if text=="approve":
            assert decision["behavior"]=="allow" and "updatedInput" not in decision,decision
        else:
            assert decision["behavior"]=="deny" and decision["message"],decision
        send("result",subtype="success",result=decision["behavior"])
        return

def turn(text):
    assert text!="withheld-model-prompt", "Sent a prompt after model refusal"
    send("system",subtype="init",model=model or "fixture")
    if text=="background":
        send("system",subtype="background_tasks_changed",tasks=[
            dict(task_id="live",description="runner",task_type="local_bash")])
    if text=="subagent":
        send("system",subtype="task_started",task_id="sub",task_type="local_agent",
             description="review",is_backgrounded=True)
    if text=="ambiguous":
        send("system",subtype="background_tasks_changed",tasks=None)
    if text in ("approve","reject","cancel","other","overlarge","interactive"):
        return permission(text)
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
    reply=f"Reply {text} pid={os.getpid()} resumed={bool(resume)}"
    if model:
        reply+=f" model={model}"
    send("assistant",message=dict(id="msg-two",content=[dict(type="text",text=reply)]))
    send("result",subtype="success",is_error=False,result="duplicate",usage=dict(input_tokens=2,cache_read_input_tokens=3,output_tokens=7))
    if text in ("background","subagent","ambiguous"):
        # A stale notification and a nested empty snapshot cannot clear the hold.
        send("system",subtype="task_notification",task_id="old",status="completed")
        send("system",subtype="background_tasks_changed",parent_tool_use_id="inner",tasks=[])
    if text=="finish background":
        send("system",subtype="background_tasks_changed",tasks=[])

if arg("--input-format")=="stream-json":
    for line in sys.stdin:
        item=json.loads(line)
        if item["type"]=="control_request":
            control_item(item)
            continue
        assert item["type"]=="user" and item["parent_tool_use_id"] is None
        assert item["message"]["role"]=="user"
        turn(item["message"]["content"])
else:
    turn(sys.stdin.read())
