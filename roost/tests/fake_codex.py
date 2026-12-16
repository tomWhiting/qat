#!/usr/bin/env python3
"""Deterministic stdio peer. No network, filesystem calls or model."""
import json
import sys

assert sys.argv[1:] == ["app-server"]

def emit(**frame):
    print(json.dumps(frame), flush=True)

def notice(method, thread, **values):
    emit(method=method, params=dict(threadId=thread, **values))

def end(thread, status="completed"):
    notice("turn/completed",thread,turn=dict(id="turn-"+thread,status=status))

pending = {}
count = 0
for raw in sys.stdin:
    msg=json.loads(raw)
    method=msg.get("method")
    params=msg.get("params",{})
    ident=msg.get("id")
    thread=params.get("threadId")
    if method=="initialize":
        assert params["clientInfo"]["name"]=="roost"
        emit(id=ident,result={"userAgent":"fake"})
    elif method=="initialized":
        pass
    elif method=="thread/list":
        emit(id=ident,result={"data":[{"id":"saved-7","name":"Saved work"}]})
    elif method=="thread/start":
        thread=f"room-{ident}"
        emit(id=ident,result=dict(thread=dict(id=thread),model="fixture"))
    elif method=="thread/resume":
        assert params["excludeTurns"] and params["initialTurnsPage"]["limit"]==8
        emit(id=ident,result=dict(thread=dict(id=thread,preview="Prior work"),model="fixture",
            initialTurnsPage={"data":[{"items":[{"type":"agentMessage","id":"old","text":"Recovered work"}]}]}))
    elif method in ("turn/start","turn/steer"):
        count+=1
        turn="turn-"+thread
        a=params["input"][0]["text"]
        if method=="turn/start":
            t=dict(id=turn,status="inProgress")
            emit(id=ident,result=dict(turn=t))
            notice("turn/started",thread,turn=t)
        else:
            assert params["expectedTurnId"]==turn
            emit(id=ident,result=dict(turnId=turn))
        item=dict(type="userMessage",id=f"u{count}",content=params["input"])
        for stage in ("item/started","item/completed"):
            notice(stage,thread,turnId=turn,item=item)
        if a=="hold":
            continue
        if a in ("review","question"):
            request="ask-"+thread
            pending[request]=thread
            common=dict(threadId=thread,turnId=turn,itemId="call")
            if a=="review":
                emit(id=request,method="item/commandExecution/requestApproval",
                     params=dict(common,command="echo example",cwd="/example"))
            else:
                emit(id=request,method="item/tool/requestUserInput",params=dict(common,questions=[
                    dict(id="one",question="Which colour?",header="Colour",isSecret=False)]))
            continue
        text="Completed "+a+" 🪶"
        if a=="format":
            notice("item/completed",thread,turnId=turn,item=dict(type="fileChange",id="diff",
                changes=[dict(path="note",diff="@@ -1 +1 @@\n-removed\n+added")]))
            text="## Heading\n```rust\nfn main() {}\n```"
        for part in ("Streaming ", "intermediate"):
            notice("item/agentMessage/delta",thread,turnId=turn,itemId=f"a{count}",delta=part)
        notice("item/completed",thread,turnId=turn,item=dict(id=f"a{count}",type="agentMessage",text=text))
        end(thread)
    elif method=="turn/interrupt":
        assert params["turnId"]=="turn-"+thread
        emit(id=ident,result={})
        end(thread,"interrupted")
    elif method is None:
        thread=pending.pop(ident)
        text=msg["result"].get("decision") or msg["result"]["answers"]["one"]["answers"][0]
        notice("item/completed",thread,item=dict(type="agentMessage",id=f"resolved-{count}",text="Result "+text))
        end(thread)
    else:
        raise ValueError(method)
