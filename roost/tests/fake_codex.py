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

levels={"fixture":["low","medium","high"],"fixture-fast":["low","medium"]}
defaults={"fixture":"medium","fixture-fast":"low"}
settings={}
def opened(thread,model,policy):
    assert "sandbox" not in params and "permissions" not in params
    settings[thread]=dict(model=model,effort=defaults[model],approvalPolicy=policy,
                          sandboxPolicy={"type":"readOnly","networkAccess":False},
                          activePermissionProfile={"id":"fixture-profile"})
    return dict(model=model,reasoningEffort=defaults[model],approvalPolicy=policy,
                sandbox=settings[thread]["sandboxPolicy"],activePermissionProfile={"id":"fixture-profile"})

pending = {}
saved = {}
skill_revision=0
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
        rows=[dict(id="saved-7",name="Saved work",preview="Recovered planning",updatedAt=1735689600,cwd=params.get("cwd","/first"),source="cli")]
        more="older-1"
        if "cwd" not in params:
            rows.append(dict(id="other-8",name="Other work",cwd="/other/project",source="vscode"))
        if params.get("cursor")=="older-1" or params.get("searchTerm")=="Rare":
            rows=[dict(id="rare-9",name="Rare title",cwd="/earlier")]
            more=None
        emit(id=ident,result={"data":rows,"nextCursor":more})
    elif method=="skills/list":
        cwd,=params["cwds"]
        assert params["forceReload"]
        # Invalidate a catalog between request and reply, as the app server
        # can do when a workspace skill is first installed.
        if not skill_revision:
            skill_revision+=1
            emit(method="skills/changed",params={})
            emit(id=ident,result={"data":[dict(cwd=cwd,skills=[dict(name="obsolete",enabled=True,path="/old")])]})
            continue
        emit(id=ident,result={"data":[{"cwd":cwd,"skills":[
            dict(name="review-work",description="Inspect current work",enabled=True,path="/fake/review-work/SKILL.md"),
            dict(name="disabled-skill",description="Disabled",enabled=False,path="/fake/disabled/SKILL.md")
        ],"errors":[]}]})
    elif method=="model/list":
        assert params["includeHidden"] is False
        emit(id=ident,result={"data":[
            *[dict(id=id,model=id,displayName=label,defaultReasoningEffort=defaults[id],
                   supportedReasoningEfforts=[dict(reasoningEffort=e) for e in levels[id]])
                for id,label in [("fixture","Fixture"),("fixture-fast","Fast fixture")]],
            dict(id="hidden",model="hidden",displayName="Hidden",hidden=True)
        ],"nextCursor":None})
    elif method=="configRequirements/read":
        emit(id=ident,result={"requirements":{"allowedApprovalPolicies":["untrusted","on-request","never"]}})
    elif method=="thread/settings/update":
        assert set(params)-{"threadId"} in ({"approvalPolicy"},{"effort"})
        if params.get("approvalPolicy")=="never":
            emit(id=ident,error={"code":-32602,"message":"fixture policy refusal"})
            continue
        if "effort" in params:
            assert params["effort"] in levels[settings[thread]["model"]]
            settings[thread]["effort"]=params["effort"]
            notice("thread/settings/updated",thread,threadSettings=settings[thread])
        else:
            assert params["approvalPolicy"] in ("untrusted","on-request")
            settings[thread]["approvalPolicy"]=params["approvalPolicy"]
        emit(id=ident,result={})
        if "approvalPolicy" in params:
            notice("thread/settings/updated",thread,threadSettings=settings[thread])
    elif method=="thread/start":
        thread=f"room-{ident}"
        policy=params.get("approvalPolicy","on-request")
        if policy=="never":  # Simulate a server constrained despite the catalogue.
            policy="on-request"
        emit(id=ident,result=dict(thread=dict(id=thread,cwd=params["cwd"]),
             **opened(thread,params.get("model","fixture"),policy)))
    elif method=="thread/resume":
        assert params["excludeTurns"] and params["initialTurnsPage"]["limit"]==8
        emit(id=ident,result=dict(thread=dict(id=thread,preview="Prior work"),**opened(thread,"fixture","on-request"),
            initialTurnsPage={"data":[{"startedAt":1735689600,"items":[{"type":"agentMessage","id":"old","text":"Recovered work"}]}]}))
    elif method=="thread/turns/list":
        # The provider's own history holds every item whole, whatever a view kept.
        assert params["itemsView"]=="full"
        emit(id=ident,result=dict(data=[dict(id="turn-"+thread,status="completed",items=saved.get(thread,[]))],nextCursor=None))
    elif method in ("turn/start","turn/steer"):
        count+=1
        turn="turn-"+thread
        a=params["input"][0]["text"]
        if method=="turn/start":
            assert not set(params).intersection({"permissions","sandboxPolicy","approvalPolicy"})
            state=settings[thread]
            for field in ("model","effort"):
                if field in params:
                    state[field]=params[field]
            assert state["effort"] in levels[state["model"]],state
            notice("thread/settings/updated",thread,threadSettings=state)
            t=dict(id=turn,status="inProgress")
            emit(id=ident,result=dict(turn=t))
            notice("turn/started",thread,turn=t)
        else:
            assert params["expectedTurnId"]==turn
            emit(id=ident,result=dict(turnId=turn))
        item=dict(type="userMessage",id=f"u{count}",content=params["input"])
        for stage in ("item/started","item/completed"):
            notice(stage,thread,turnId=turn,item=item)
        if a=="fail":
            notice("turn/completed",thread,turn=dict(id=turn,status="failed",error={"message":"Fixture failure"}))
            continue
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
        if len(params["input"])>1:
            assert a.startswith("$review-work")
            assert params["input"][1]==dict(type="skill",name="review-work",path="/fake/review-work/SKILL.md")
            text+=" · skill received"
        if params.get("model") or settings[thread]["model"]!="fixture":
            text+=" · model "+settings[thread]["model"]
        if a=="read-settings":
            text+=" · effective "+json.dumps(settings[thread],sort_keys=True)
        if a=="flood":
            for i in range(16):
                notice("item/completed",thread,turnId=turn,item=dict(type="commandExecution",id=f"bulk-{i}",
                    command=f"batch {i}",status="completed",aggregatedOutput="z"*30000))
            text=f"After flood [{count}]"
        if a=="deep":
            notice("item/completed",thread,turnId=turn,item=dict(type="commandExecution",id="trace",
                command="show trace",status="completed",
                aggregatedOutput="\n".join(f"trace row {i:03d}" for i in range(240))))
            text="End of trace"
        if a=="tools":
            # Four commands started in order and finished last first, a patch
            # proposed, revised and applied, an MCP call, and one never finished.
            # Stale copies of earlier events follow what they would undo.
            shells=[("sh-a","git diff --stat | tail -5"," lorien/docs/design.md  | 14 ++-\n 5 files changed"),
                    ("sh-b","git log --oneline | head -3","9ddcf1a Apply Roost menu choices on Enter"),
                    ("sh-c","git status --short | wc -l","wc: stdin: read: Bad file descriptor"),
                    ("sh-d","cat roost/README.md","# Roost")]
            reads=[dict(type="read",command="cat roost/README.md",name="README.md",path="roost/README.md")]
            shell=lambda i,c,**more: dict(type="commandExecution",id=i,command=c,cwd="/project",
                                          commandActions=reads if i=="sh-d" else [],**more)
            def completed(item):
                saved.setdefault(thread,[]).append(item)
                notice("item/completed",thread,turnId=turn,item=item)
            for ident,command,_ in shells:
                notice("item/started",thread,turnId=turn,item=shell(ident,command,status="inProgress"))
            notice("item/commandExecution/outputDelta",thread,turnId=turn,itemId="sh-b",delta="9ddcf1a Apply ")
            for ident,command,output in reversed(shells):
                failed=ident=="sh-c"
                completed(shell(ident,command,aggregatedOutput=output,durationMs=12,processId="412",
                       status="failed" if failed else "completed",exitCode=2 if failed else 0))
            notice("item/started",thread,turnId=turn,item=shell("sh-a","",status="inProgress"))
            notice("item/commandExecution/outputDelta",thread,turnId=turn,itemId="sh-b",delta="late copy")
            first=dict(path="src/lib.rs",kind=dict(type="update",move_path=None),diff="@@ -7,1 +7,1 @@\n-let a = 1;\n+let a = 2;")
            change=dict(first,diff="@@ -7,1 +7,2 @@\n-let a = 1;\n+let a = 2;\n+let b = 3;")
            notice("item/started",thread,turnId=turn,item=dict(type="fileChange",id="patch",status="inProgress",changes=[first]))
            notice("item/fileChange/patchUpdated",thread,turnId=turn,itemId="patch",changes=[change])
            completed(dict(type="fileChange",id="patch",status="completed",changes=[change]))
            notice("item/fileChange/patchUpdated",thread,turnId=turn,itemId="patch",changes=[first])
            call=dict(type="mcpToolCall",id="mcp",server="docs",tool="search",readOnlyHint=True,arguments=dict(query="fold",filters=dict(kind=["guide"])))
            notice("item/started",thread,turnId=turn,item=dict(call,status="inProgress"))
            hits=dict(hits=[dict(title="Fold",score=3)])
            completed(dict(call,status="completed",durationMs=40,
                   result=dict(content=[dict(type="text",text=json.dumps(dict(hits,cached=True)))],structuredContent=hits,_meta=dict(took=4))))
            completed(shell("sh-big","seq 1 20000",status="completed",exitCode=0,
                   aggregatedOutput="\n".join(str(n) for n in range(1,20001))))
            notice("item/started",thread,turnId=turn,item=shell("sh-lost","sleep 600",status="inProgress"))
            text="All done"
        if a=="tables":
            notice("item/completed",thread,turnId=turn,item=dict(type="mcpToolCall",id="lookup",
                 server="catalogue",tool="list",status="completed",
                 result={"content":[{"type":"text","text":"| Fruit | Count |\n| --- | ---: |\n| Plum | 21 |"}]}))
            text="Done with catalogue"
        if a=="blocks":
            text=("| Stage | Count |\n| --- | ---: |\n| **Build** | 21 |\n\n"
                  "\x60\x60\x60rust\nfn check() { let valid = true; }\n\x60\x60\x60\n"
                  "\x60\x60\x60mermaid\nflowchart TD\nA{Pass?} -->|yes| B[Ship]\n"
                  "A -->|no| C[Revise]\n\x60\x60\x60\nFinished")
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
