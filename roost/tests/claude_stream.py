#!/usr/bin/env python3
"""A private CLI double for repeated turns, split blocks and interrupted streams."""
import json
import os
import signal
import select
import shutil
import subprocess
import time
from pathlib import Path
import sys
import uuid

QUIET={"settings","skills_changed","task","child","turn"}

class Adapter:
    """The real stdio adapter with this file as its CLI. No model or account involved."""
    def __init__(self,binary,cwd=None,**extra):
        # A private home. Saved sessions and local entries are never read from the person's own.
        env=dict(os.environ, ROOST_CLAUDE=str(Path(__file__).resolve()), ROOST_CLAUDE_IDLE_SECS="60",
                 HOME=str(Adapter.home), CLAUDE_CONFIG_DIR=str(Adapter.home/"config"))
        for name in ("ROOST_CLAUDE_WARM","ROOST_CLAUDE_INIT_SECS","ROOST_CLAUDE_BYPASS","ROOST_CLAUDE_SUBAGENT_TEXT",
                     "FIXTURE_LAUNCHES","FIXTURE_SILENT_MODE"):
            env.pop(name,None)
        env.update(extra)
        self.child=subprocess.Popen([binary],stdin=subprocess.PIPE,stdout=subprocess.PIPE,bufsize=0,env=env,cwd=cwd)
        self.skipped=[]
        self.thread=""
        self.hello=self.read()
    def __enter__(self):
        return self
    def __exit__(self,kind,*rest):
        try:
            if kind is None:
                self.child.stdin.close()
                assert self.child.wait(timeout=5)==0
        finally:
            if self.child.poll() is None:
                self.child.kill()
            self.child.wait()
            self.child.stdout.close()
    def read(self,event=None,timeout=4):
        """The next event. Reports that accompany a turn are set aside unless asked for."""
        while True:
            assert select.select([self.child.stdout], [], [], timeout)[0], ("timeout",event)
            obj=json.loads(self.child.stdout.readline())
            if event and obj.get("event")!=event and obj.get("event") in QUIET:
                self.skipped.append(obj)
                continue
            if event:
                assert obj["event"]==event,(event,obj)
            return obj
    def silent(self,seconds=.3):
        assert not select.select([self.child.stdout], [], [], seconds)[0], self.child.stdout.readline()
    def send(self,op,run,slot=1,**values):
        data=(json.dumps(dict(op=op,run=run,slot=slot,**values))+"\n").encode()
        assert self.child.stdin.write(data)==len(data)
    def rpc(self,run,method="get_context_usage",**params):
        self.send("control",run,thread=self.thread,method=method,params=params)
    def result(self,run):
        reply=self.read("control")
        assert reply["run"]==run and "result" in reply,reply
        return reply["result"]
    def refusal(self,run):
        reply=self.read("control")
        assert reply["run"]==run and "error" in reply,reply
        return reply["error"]
    def turn(self,run,text,slot=1,**values):
        """Send a prompt and return its visible reply text and thread."""
        self.send("send",run,slot=slot,text=text,**values)
        texts=[]
        while True:
            event=self.read()
            if event.get("event") in QUIET:
                self.skipped.append(event)
                continue
            assert event["run"]==run,(run,event)
            if event["event"]=="session":
                self.thread=event["thread"]
            if event["event"]=="item" and event["kind"]=="agent":
                texts.append(event["text"])
            if event["event"]=="error":
                return "ERROR "+event["text"]
            if event["event"]=="done":
                return " | ".join(texts)

def launched(log):
    return log.read_text().splitlines() if log.exists() else []

def check_controls(binary):
    with Adapter(binary) as a:
        read,send,rpc=a.read,a.send,a.rpc
        known={"approval","control","models","skills","effort","permissions","stage-effort","stage-permission"}
        caps=a.hello["capabilities"]
        # The host reads only the first sixteen capability words. Preparing
        # a conversation is offered only when warming is enabled.
        assert known <= set(caps[:16]) and len(json.dumps(a.hello))<4096,a.hello
        assert "prepare" not in caps and {"turns","tasks"} <= set(caps[:16])
        send("send","first",text="approve")
        thread=a.thread=read("session")["thread"]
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
        rpc("broken","mcp_status")
        assert "error" in read("control")
        rpc("gone","get_usage")
        assert "error" in read("control")
    print("Claude control routing, approvals, cancellation, refusals and worker exit OK")

def check_startup(binary,work):
    log=work/"launches"
    with Adapter(binary,FIXTURE_LAUNCHES=str(log)) as a:
        # Saved sessions and a cached listing never start Claude.
        a.send("sessions","c-saved",slot=None)
        assert "rows" in a.result("c-saved") and not launched(log)
        a.send("models","c-list",slot=None)
        first=a.result("c-list")
        assert len(launched(log))==1 and first["stage"]=="handshake",first["stage"]
        # A listing is no session: nothing is saved and the project's hooks stay off.
        assert launched(log)[0].split()[1:]==["-","listing","hooks-off"],launched(log)
        assert {"haiku","deep"} <= {m["value"] for m in first["models"]}
        assert "example.invalid" not in json.dumps(first) and first["settings"]["permission"]=="default"
        for op in ("models","skills","catalog"):
            a.send(op,"c-again",thread="")
            assert a.result("c-again")==first
        assert len(launched(log))==1
        a.send("prepare","c-cold",thread="")
        assert "warming is off" in a.refusal("c-cold") and len(launched(log))==1
        # The first prompt starts the conversation's process and follows its handshake.
        state=a.turn("r-first","state")
        assert "starts=1" in state and len(launched(log))==2,state
        assert launched(log)[1].split()[1:]==["-","session","hooks-on"],launched(log)
        # A refused, crashed or interrupted start sends nothing and leaves other slots alone.
        assert a.turn("r-refused","withheld by startup",slot=2,thread="start-fail")== \
            "ERROR Claude startup failed · message not sent · fixture startup refusal"
        assert a.turn("r-crashed","withheld by exit",slot=2,thread="start-exit").startswith("ERROR ")
        a.send("send","r-waiting",slot=3,thread="start-none",text="withheld by interrupt")
        a.send("send","r-slow",slot=4,thread="start-slow",text="state")
        began=time.monotonic()
        assert "starts=1" in a.turn("r-quick","state",thread=a.thread)
        assert time.monotonic()-began<.9, "a slow start delayed another conversation"
        a.send("interrupt","r-waiting",slot=3)
        done=[]
        while len(done)<2:
            event=a.read(timeout=3)
            if event["event"]=="done":
                done.append((event["run"],event.get("status")))
            else:
                assert event["run"]=="r-slow" and event["event"] in QUIET|{"session","item"},event
        assert set(done)=={("r-waiting","interrupted"),("r-slow",None)},done
        # A reply from a replaced process arrives late and changes nothing.
        a.send("send","r-late",slot=5,thread="start-slow",text="withheld by replacement")
        a.send("interrupt","r-late",slot=5)
        assert a.read("done",timeout=3)["status"]=="interrupted"
        fresh=a.turn("r-new","state",slot=5)
        time.sleep(1.2)
        again=a.turn("r-same","state",slot=5,thread=a.thread)
        pid=lambda text: text.split("pid=")[1].split()[0]
        assert pid(fresh)==pid(again) and "starts=1" in again,(fresh,again)
    with Adapter(binary,ROOST_CLAUDE_INIT_SECS="1") as a:
        began=time.monotonic()
        assert a.turn("r-timeout","withheld by deadline",thread="start-none")== \
            "ERROR Claude startup failed · message not sent · timed out"
        assert .9<time.monotonic()-began<3
        assert "starts=1" in a.turn("r-after","state")
    log.unlink()
    with Adapter(binary,ROOST_CLAUDE_WARM="1",FIXTURE_LAUNCHES=str(log)) as a:
        assert "prepare" in a.hello["capabilities"][:16]
        # Browsing with warming enabled is still cold.
        a.send("sessions","c-saved",slot=None)
        assert "rows" in a.result("c-saved") and not launched(log)
        a.send("prepare","c-warm",thread="")
        ready=a.result("c-warm")
        assert ready["settings"]["model"] and len(launched(log))==1
        warm=launched(log)[0].split()[0]
        state=a.turn("r-warm","state")
        # The same process was initialised once and then given the prompt.
        assert f"pid={warm}" in state and "starts=1" in state and len(launched(log))==1,state
        # One unused process may wait. A second request replaces it.
        a.send("prepare","c-two",slot=2,thread="")
        a.result("c-two")
        # A listing alone readies nothing. It is answered from the last handshake.
        a.send("skills","c-three",slot=3,thread="")
        assert a.result("c-three")["stage"]=="handshake" and len(launched(log))==2
        a.send("prepare","c-three",slot=3,thread="")
        a.result("c-three")
        assert len(launched(log))==3
        third=launched(log)[2].split()[0]
        assert f"pid={third}" in a.turn("r-three","state",slot=3) and len(launched(log))==3
        assert f"pid=" in a.turn("r-two","state",slot=2) and len(launched(log))==4
        # A prepared conversation resumes in place. Another choice replaces the unused process.
        a.send("prepare","c-saved",slot=4,thread="saved-one")
        a.result("c-saved")
        assert launched(log)[4].split()[1:]==["saved-one","session","hooks-on"]
        assert f"pid={launched(log)[4].split()[0]}" in a.turn("r-saved","state",slot=4,thread="saved-one")
        a.send("prepare","c-new",slot=5,thread="")
        a.result("c-new")
        other=a.turn("r-other","state",slot=5,thread="saved-two")
        assert launched(log)[6].split()[:2]==[other.split("pid=")[1].split()[0],"saved-two"],launched(log)
    check_held(binary,log)
    print("Claude handshake before the first prompt, failed, slow, interrupted and late starts, warm reuse, held work and cold browsing OK")

def check_held(binary,log):
    """A readied process that reports running work is never given up for another."""
    def alive(pid):
        os.kill(int(pid),0)
    def prepared(a,run,slot,thread):
        a.send("prepare",run,slot=slot,thread=thread)
        while True:
            event=a.read()
            if event["event"]=="control":
                assert event["run"]==run and "result" in event,event
                return
            a.skipped.append(event)
    log.unlink()
    with Adapter(binary,ROOST_CLAUDE_WARM="1",FIXTURE_LAUNCHES=str(log)) as a:
        prepared(a,"c-held",1,"held-work")
        held=launched(log)[0].split()[0]
        assert dict(event="background",thread="held-work",hold=True) in a.skipped,a.skipped
        # Readying others takes the place of an unused process, never of this one.
        prepared(a,"c-two",2,"")
        prepared(a,"c-three",3,"")
        assert len(launched(log))==3
        second=launched(log)[1].split()[0]
        try:
            alive(second)
            raise AssertionError("an unused process outlived its place")
        except ProcessLookupError:
            pass
        alive(held)
        # Nor does a prompt or a request for another conversation in its slot.
        assert a.turn("r-other","withheld by held work",slot=1,thread="")== \
            "ERROR Claude reports background work in this slot · message not sent"
        a.send("prepare","c-swap",slot=1,thread="")
        assert "cannot prepare" in a.refusal("c-swap")
        alive(held)
        assert not any(e==dict(event="background",thread="held-work",hold=False) for e in a.skipped)
        # Its own conversation continues there.
        assert f"pid={held}" in a.turn("r-held","state",slot=1,thread="held-work")
        assert len(launched(log))==3
    log.unlink()
    with Adapter(binary,ROOST_CLAUDE_WARM="1",ROOST_CLAUDE_IDLE_SECS="0",FIXTURE_LAUNCHES=str(log)) as a:
        # An idle interval releases an unused process at once, and leaves this one.
        prepared(a,"c-held",1,"held-work")
        prepared(a,"c-two",2,"")
        time.sleep(1)
        alive(launched(log)[0].split()[0])
        try:
            alive(launched(log)[1].split()[0])
            raise AssertionError("an unused process outlived the idle interval")
        except ProcessLookupError:
            pass

def check_discovery(binary,work):
    project=work/"project"
    config=work/"config"
    for path,text in ((project/".agents/skills/local-only/SKILL.md","---\nname: local-skill\n---\n"),
                      (project/".claude/commands/unlisted.md","Do it.\n"),
                      (project/".claude/skills/loaded/SKILL.md","---\nname: review-work\n---\n"),
                      (config/"agents/helper.md","---\nname: \"Helper\"\n---\n"),
                      (config/"agents/explore.md","---\nname: Explore\n---\n")):
        path.parent.mkdir(parents=True,exist_ok=True)
        path.write_text(text)
    with Adapter(binary,cwd=project,CLAUDE_CONFIG_DIR=str(config)) as a:
        a.send("skills","c-first",thread="")
        first=a.result("c-first")
        rows={c["name"]:c for c in first["commands"]}
        # What the handshake states. Skills, terminal-only commands, servers and plugins come with a turn.
        assert first["stage"]=="handshake" and first["version"]=="0.0.0-fixture"
        assert rows["review-work"]==dict(name="review-work",description="Inspect current work",argumentHint="[notes]",source="project")
        assert rows["recap"]["aliases"]==["rc"] and rows["recap"]["source"]=="builtin"
        assert [c["name"] for c in first["commands"]].count("recap")==1
        assert "interactiveOnly" not in rows["color"] and first["servers"]==[] and first["plugins"]==[]
        assert first["agents"][0]==dict(name="Explore",description="Find code",model="inherit")
        # Local entries Claude did not load are named, and never as runnable.
        assert rows["local-skill"]==dict(name="local-skill",kind="skill",source="project",location=".agents",enabled=False,
                                         reason="Found locally but not loaded by Claude Code")
        assert rows["unlisted"]["enabled"] is False and rows["unlisted"]["location"]==".claude"
        helper=[x for x in first["agents"] if x["name"]=="Helper"]
        assert helper==[dict(name="Helper",source="user",location="config",enabled=False,reason=rows["unlisted"]["reason"])]
        assert [x["name"] for x in first["agents"]].count("Explore")==1
        deep=next(m for m in first["models"] if m["value"]=="deep")
        assert deep["supportedEffortLevels"]==["low","medium","high"]
        # Run a command by name, with and without arguments, or through its alias.
        assert "State /review-work notes " in a.turn("r-skill","notes",command="review-work")
        assert any(e["event"]=="skills_changed" and e["run"]=="r-skill" for e in a.skipped)
        assert "State /rc " in a.turn("r-alias","",thread=a.thread,command="rc")
        for name,why in (("missing","no command named /missing"),("local-skill","no command named"),
                         ("color","only in the Claude Code terminal"),("bad name","no command named")):
            answer=a.turn("r-no","withheld command",thread=a.thread,command=name)
            assert answer.startswith("ERROR ") and why in answer and "message not sent" in answer,answer
        a.send("catalog","c-turn",thread=a.thread)
        later=a.result("c-turn")
        rows={c["name"]:c for c in later["commands"]}
        assert later["stage"]=="turn" and rows["review-work"]["kind"]=="skill" and rows["recap"]["kind"]=="command"
        assert rows["color"]["interactiveOnly"] is True and "terminal" in rows["color"]["reason"]
        names=[c["name"] for c in later["commands"]]
        assert names.index("color")>names.index("recap")
        assert later["servers"]==[dict(name="docs",status="connected")]
        assert later["plugins"]==[dict(name="tools",source="tools@fixture")] and "/private" not in json.dumps(later)
        # Two choices share the running model. The one named for it is reported.
        assert later["settings"]["model"]=="sonnet" and later["settings"]["resolved"]=="claude-sonnet"
        # A later change is announced once and served to every conversation.
        a.skipped.clear()
        assert a.turn("r-reload","reload",thread=a.thread)=="Reloaded"
        assert [e["event"] for e in a.skipped].count("skills_changed")==1
        a.skipped.clear()
        assert "State" in a.turn("r-steady","state",thread=a.thread)
        assert not any(e["event"]=="skills_changed" for e in a.skipped)
        # What one conversation's process reported stays with it. Another
        # conversation's ordinary start neither gains the change nor undoes it.
        first=a.thread
        def listed(run,slot,thread):
            a.send("skills",run,slot=slot,thread=thread)
            reply=a.result(run)
            return reply["stage"],"fresh-skill" in {c["name"] for c in reply["commands"]}
        assert listed("c-own",1,first)==("turn",True)
        assert "State" in a.turn("r-two","state",slot=2)
        second=a.thread
        assert listed("c-two",2,second)==("turn",False)
        assert listed("c-none",3,"")==("handshake",False)
        assert listed("c-own",1,first)==("turn",True)
        assert "State /fresh-skill " in a.turn("r-fresh","",thread=first,command="fresh-skill")
        answer=a.turn("r-absent","withheld command",slot=2,thread=second,command="fresh-skill")
        assert answer.startswith("ERROR ") and "no command named /fresh-skill" in answer,answer
    print("Claude commands, skills, agents, servers and plugins by origin, later changes kept to their conversation, unloaded local entries and commands by name OK")

def check_settings(binary):
    def settings(a,run):
        return next(e for e in reversed(a.skipped) if e["event"]=="settings" and e["run"]==run)
    with Adapter(binary,ROOST_CLAUDE_IDLE_SECS="0") as a:
        # Staged choices are confirmed in order before the prompt is sent.
        state=a.turn("r-staged","state",model="deep",effort="high",permission="plan")
        assert "model=claude-deep effort=high mode=plan starts=1" in state,state
        assert settings(a,"r-staged")==dict(run="r-staged",event="settings",model="deep",resolved="claude-deep",effort="high",permission="plan")
        first=state.split("pid=")[1]
        # The process has gone. Its replacement restores what was chosen.
        while True:
            try: os.kill(int(first),0)
            except ProcessLookupError: break
            time.sleep(.01)
        state=a.turn("r-restored","state",thread=a.thread)
        assert "model=claude-deep effort=high mode=plan starts=1" in state and first not in state,state
        assert settings(a,"r-restored")["effort"]=="high"
    with Adapter(binary,ROOST_CLAUDE_IDLE_SECS="1") as a:
        # A choice made after the process has gone is newer than what was
        # kept for the conversation. The replacement keeps the rest.
        def gone(state):
            pid=int(state.split("pid=")[1])
            while True:
                try: os.kill(pid,0)
                except ProcessLookupError: return
                time.sleep(.01)
        def chosen(setting,value,reply,expected):
            a.send("configure","c-newer",thread=thread,setting=setting,value=value)
            assert a.result("c-newer")==reply
            state=a.turn("r-newer","state",thread=thread)
            assert expected+" starts=1" in state,(setting,state)
            gone(state)
        state=a.turn("r-kept","state",model="deep",effort="high",permission="acceptEdits")
        thread=a.thread
        gone(state)
        chosen("permission","plan",dict(permission="plan"),"model=claude-deep effort=high mode=plan")
        chosen("effort","low",dict(effort="low"),"model=claude-deep effort=low mode=plan")
        chosen("effort","default",dict(effort="medium"),"model=claude-deep effort=medium mode=plan")
        chosen("effort","high",dict(effort="high"),"model=claude-deep effort=high mode=plan")
        # A level chosen for one model is not pressed on another.
        chosen("model","haiku",dict(model="haiku"),"model=claude-haiku effort=None mode=plan")
        state=a.turn("r-staged","state",thread=thread,model="deep",effort="low")
        assert "model=claude-deep effort=low mode=plan starts=1" in state,state
        gone(state)
        state=a.turn("r-switched","state",thread=thread,model="sonnet")
        assert "model=claude-sonnet effort=None mode=plan starts=1" in state,state
        # A choice Claude will not take back is said so. Nothing is sent under
        # another setting until that one is chosen again.
        state=a.turn("r-once","state",slot=2,model="first-only",permission="plan")
        other=a.thread
        assert "model=claude-first effort=None mode=plan" in state,state
        gone(state)
        lost="ERROR Claude model first-only was not restored · Model unavailable after resume · message not sent"
        assert a.turn("r-lost","withheld by loss",slot=2,thread=other)==lost
        assert a.turn("r-still","withheld by loss",slot=2,thread=other)==lost
        state=a.turn("r-found","state",slot=2,thread=other,model="haiku")
        assert "model=claude-haiku effort=None mode=plan starts=1" in state,state
    with Adapter(binary,ROOST_CLAUDE_BYPASS="0") as a:
        state=a.turn("r-plain","state")
        assert "model=claude-sonnet effort=None mode=default starts=1" in state,state
        # A model without levels states that it has none.
        assert settings(a,"r-plain")==dict(run="r-plain",event="settings",model="sonnet",resolved="claude-sonnet",permission="default",effort=None)
        thread=a.thread
        # A refusal withholds the prompt, names the setting and leaves the worker usable.
        for field,value,why in (("model","unavailable","Claude model change failed · message not sent · Model unavailable"),
                                ("effort","high","Claude effort change failed · message not sent · Claude did not apply effort high"),
                                ("permission","bypassPermissions","Permission mode bypassPermissions is unavailable in this Claude session · message not sent"),
                                ("permission","unheard-of","Permission mode unheard-of is unavailable in this Claude session · message not sent")):
            assert a.turn("r-refused","withheld by refusal",thread=thread,**{field:value})=="ERROR "+why
        assert a.turn("r-partial","withheld by refusal",thread=thread,model="deep",effort="max")== \
            "ERROR Claude effort change failed · message not sent · Claude kept effort medium"
        state=a.turn("r-recovered","state",thread=thread)
        assert "model=claude-deep effort=medium mode=default" in state and state.split("pid=")[1]==a.turn("r-same","state",thread=thread).split("pid=")[1]
        # Live changes reply with what Claude confirms.
        def configure(setting,value,run="c-set"):
            a.send("configure",run,thread=thread,setting=setting,value=value)
        configure("effort","low")
        assert a.result("c-set")==dict(effort="low")
        configure("effort","max")
        assert a.refusal("c-set")=="Claude kept effort medium"
        configure("effort","high")
        assert a.result("c-set")==dict(effort="high")
        configure("effort","default")
        assert a.result("c-set")==dict(effort="medium")
        configure("permission","plan")
        assert a.result("c-set")==dict(permission="plan")
        # An acknowledgement naming no mode is confirmed by Claude's own report.
        configure("permission","dontAsk")
        assert a.result("c-set")==dict(permission="dontAsk")
        configure("permission","acceptEdits")
        assert a.result("c-set")==dict(permission="acceptEdits")
        for mode in ("bypassPermissions","unheard-of"):
            configure("permission",mode)
            assert a.refusal("c-set")=="Permission mode unavailable in this Claude session"
        configure("colour","red")
        assert a.refusal("c-set")=="Unknown Claude setting"
        a.send("configure","c-wrong",thread="another",setting="effort",value="low")
        assert a.refusal("c-wrong")=="Claude session mismatch"
        state=a.turn("r-live","state",thread=thread)
        assert "model=claude-deep effort=medium mode=acceptEdits" in state,state
        # A model without effort levels reports none, and can leave a requested mode unapplied.
        state=a.turn("r-haiku","state",thread=thread,model="haiku")
        assert "model=claude-haiku effort=None" in state and settings(a,"r-haiku")["effort"] is None
        configure("permission","auto")
        assert a.result("c-set")==dict(permission="acceptEdits")
        assert a.turn("r-kept","withheld by mode",thread=thread,permission="auto")== \
            "ERROR Claude permission change failed · message not sent · Claude is in acceptEdits mode"
        # A mode change leaves a pending tool request for its own answer.
        a.send("send","r-ask",thread=thread,text="mode approval")
        ask=a.read("approval")
        configure("permission","plan")
        assert a.result("c-set")==dict(permission="plan")
        told=a.read("settings")
        assert (told["run"],told["permission"])==("r-ask","plan")
        a.silent()
        a.send("answer","r-ask",id=ask["id"],allow=True)
        assert a.read("item")["text"]=="allow mode=plan"
        a.read("done")
        # Claude's own refusal is remembered as unavailable, apart from the declared modes.
        a.thread=thread
        a.rpc("c-raw","set_permission_mode",mode="bypassPermissions")
        assert "not launched" in a.refusal("c-raw")
        a.send("models","c-modes",thread=thread)
        listing=a.result("c-modes")
        ids=lambda key: [m["id"] for m in listing[key]]
        assert "bypassPermissions" in ids("modes") and "bypassPermissions" not in ids("permissions")
        assert {"default","plan","acceptEdits"} <= set(ids("permissions")) and listing["settings"]["permission"]=="plan"
        assert ids("unavailable").count("bypassPermissions")==2 and "not launched" in json.dumps(listing["unavailable"])
        if "--timeout" in args:
            a.send("configure","c-slow",slot=2,thread="",setting="effort",value="low")
            assert "No active" in a.refusal("c-slow")
    with Adapter(binary) as a:
        # Make bypass selectable by default without entering it at startup.
        a.send("models","c-before",thread="")
        assert "bypassPermissions" in [m["id"] for m in a.result("c-before")["permissions"]]
        assert "mode=default " in a.turn("r-default","state")
        for mode in ("plan","bypassPermissions","default"):
            a.send("configure","c-switch",thread=a.thread,setting="permission",value=mode)
            assert a.result("c-switch")==dict(permission=mode)
    with Adapter(binary,ROOST_CLAUDE_BYPASS="1",ROOST_CLAUDE_SUBAGENT_TEXT="1") as a:
        state=a.turn("r-open","state",permission="bypassPermissions")
        assert "mode=bypassPermissions forward=true starts=1" in state,state
        a.send("models","c-modes",thread=a.thread)
        assert "bypassPermissions" in [m["id"] for m in a.result("c-modes")["permissions"]]
    if "--timeout" in args:
        with Adapter(binary,FIXTURE_SILENT_MODE="dontAsk") as a:
            a.turn("r-seed","state")
            a.send("configure","c-silent",thread=a.thread,setting="permission",value="dontAsk")
            reply=a.read("control",timeout=13)
            assert reply["error"]=="timed out",reply
    print("Claude confirmed model, effort and permission mode, staged and live changes, refusals, restored choices and a pending approval OK")

def check_routing(binary):
    with Adapter(binary) as a:
        # An unrelated completion never ends the prompt's run.
        assert a.turn("r-unrelated","unrelated")=="ACTUAL"
        thread=a.thread
        assert a.turn("r-stale","stale",thread=thread)=="CURRENT"
        assert a.turn("r-echo","echo",thread=thread)=="Echoed"
        # Nor does it withdraw the run's approval.
        a.send("send","r-ask",thread=thread,text="unrelated approval")
        ask=a.read("approval")
        a.silent()
        a.send("answer","r-ask",id=ask["id"],allow=True)
        assert a.read("item")["text"]=="allow"
        assert a.read("done")["run"]=="r-ask"
        # Claude's own turn asks to use a tool while a prompt still waits. The
        # request belongs to that turn. The waiting prompt cannot answer it.
        a.send("send","r-queued",thread=thread,text="queued approval")
        own=a.read("turn")
        assert (lambda e: (e["run"],e["text"]))(a.read("item"))==(own["run"],"Own work")
        assert (lambda e: (e["run"],e["id"],e["name"]))(a.read("tool"))==(own["run"],"own-tool","Read")
        ask=a.read("approval")
        assert ask["run"]==own["run"]!="r-queued",ask
        a.send("answer","r-queued",id=ask["id"],allow=True)
        a.silent()
        a.send("answer",own["run"],id=ask["id"],allow=True)
        assert (lambda e: (e["run"],e["text"]))(a.read("item"))==(own["run"],"Own allow")
        assert a.read("done")==dict(run=own["run"],event="done")
        assert (lambda e: (e["run"],e["text"]))(a.read("item"))==("r-queued","Picked up")
        assert a.read("done")==dict(run="r-queued",event="done")
        # A request no open run can be shown to own is refused, not shown.
        assert a.turn("r-orphan","orphan approval",thread=thread)=="Orphan refused"
        # With both runs open the call names its own, and a stray call nobody's.
        a.send("send","r-both",thread=thread,text="merged approval")
        own=a.read("turn")
        assert a.read("item")["run"]==own["run"]
        assert (lambda e: (e["run"],e["status"]))(a.read("tool"))==("r-both","running")
        ask=a.read("approval")
        assert ask["run"]=="r-both",ask
        a.send("answer",own["run"],id=ask["id"],allow=True)
        a.silent()
        a.send("answer","r-both",id=ask["id"],allow=False)
        assert (lambda e: (e["run"],e["text"]))(a.read("item"))==("r-both","Mine deny stray refused")
        assert [a.read("done")["run"],a.read("done")["run"]]==["r-both",own["run"]]
        # An input Claude takes up within its own turn. What preceded it stays apart.
        a.send("send","r-merged",thread=thread,text="merged")
        own=a.read("turn")
        assert own["thread"]==thread and own["origin"]=="provider" and own["run"]!="r-merged",own
        assert (lambda e: (e["run"],e["text"]))(a.read("item"))==(own["run"],"Before the input")
        assert (lambda e: (e["run"],e["text"]))(a.read("item"))==("r-merged","After the input")
        assert [a.read("done")["run"],a.read("done")["run"]]==["r-merged",own["run"]]
        # An input that waits for Claude's own turn to finish.
        a.send("send","r-pickup",thread=thread,text="pickup")
        own=a.read("turn")
        assert a.read("delta")["run"]==own["run"]
        assert (lambda e: (e["run"],e["text"]))(a.read("item"))==(own["run"],"Own work")
        assert a.read("done")==dict(run=own["run"],event="done")
        assert (lambda e: (e["run"],e["text"]))(a.read("item"))==("r-pickup","Picked up")
        assert a.read("done")==dict(run="r-pickup",event="done")
        # A child's output and status are reported apart from its parent's turn.
        a.skipped.clear()
        a.send("send","r-spawn",thread=thread,text="spawn")
        assert (lambda e: (e["id"],e["name"]))(a.read("tool"))==("agent-call","Agent")
        assert a.read("background")==dict(event="background",thread=thread,hold=True)
        started=a.read("task")
        assert started==dict(event="task",thread=thread,id="child-1",parent="agent-call",agent="Explore",title="look around",
                             kind="local_agent",status="running",text="",depth=1,background=True),started
        child=a.read("child")
        assert child==dict(event="child",thread=thread,task="child-1",parent="agent-call",kind="agent",id="child-frame.0",text="Child finding")
        # A child's call is named for the child and keyed by its own call ID.
        call,done=a.read("child"),a.read("child")
        scope=dict(event="child",thread=thread,task="child-1",parent="agent-call",by="Explore",id="child-tool",kind="tool")
        assert call==dict(scope,name="Grep",status="running",
                          parts=[["fields","pattern: fold\npath: roost"],["raw",'{"pattern": "fold", "path": "roost"}']]),call
        assert done==dict(scope,status="completed",parts=[],output="roost/README.md"),done
        assert (lambda e: (e["run"],e["text"]))(a.read("item"))==("r-spawn","Started a helper")
        assert a.read("done")["run"]=="r-spawn"
        assert a.read("task")["status"]=="completed"
        assert a.read("background")["hold"] is False
        own=a.read("turn")
        assert (lambda e: (e["run"],e["text"]))(a.read("item"))==(own["run"],"Follow-up without a prompt")
        assert a.read("done")["run"]==own["run"]
        a.send("tasks","c-tasks",thread=thread)
        listed=a.result("c-tasks")
        assert listed["dropped"]==0 and [(t["id"],t["status"],t["text"],t["parent"]) for t in listed["tasks"]]== \
            [("child-1","completed","Child finding","agent-call")],listed
        a.send("tasks","c-none",slot=9,thread="")
        assert a.result("c-none")==dict(tasks=[])
        assert a.turn("r-after","echo",thread=thread)=="Echoed"
    print("Claude replies and approvals matched to their run, unrelated completions, merged and deferred inputs, child output and unprompted turns OK")

def check_tools(binary):
    with Adapter(binary) as a:
        a.send("send","r-tools",text="tools")
        events=[]
        while not events or events[-1]["event"] not in ("done","error"):
            event=a.read()
            if event.get("event") not in QUIET and event["event"]!="session":
                events.append(event)
        assert events[-1]["event"]=="done" and all(e["run"]=="r-tools" for e in events),events[-1]
        # A call or result is never a bare transcript item, and no key is made up for it.
        assert all(e["event"]=="tool" or e.get("kind")=="agent" for e in events[:-1]),[e["event"] for e in events]
        tools=[e for e in events if e["event"]=="tool"]
        brief=lambda e: (e["id"],e.get("name"),e["status"])
        # Each call is named in order as Claude begins it, before its arguments exist.
        assert [(brief(e),e["parts"]) for e in tools[:4]]==[((i,n,"running"),[]) for i,n in
            (("call-a","Bash"),("call-b","Bash"),("call-c","Bash"),("call-d","Read"))],tools[:4]
        first,read=tools[4],tools[7]
        assert first["label"]=="Summarise size of uncommitted changes" and first["parts"][0]==["command","git diff --stat | tail -5"]
        assert json.loads(dict(first["parts"])["raw"])==dict(command="git diff --stat | tail -5",description=first["label"])
        assert read["label"]=="roost/README.md · lines 1–20" and read["parts"][0]==["path","roost/README.md"],read
        # Results arrive last call first. Each names its own call and nothing else.
        assert [brief(e) for e in tools[8:12]]==[("call-d",None,"completed"),("call-c",None,"failed"),
                                                 ("call-b",None,"completed"),("call-a",None,"completed")]
        assert tools[11]["output"]==" lorien/docs/design.md  | 14 ++-\n 5 files changed" and "name" not in tools[11]
        assert tools[9]["output"].startswith("Exit code 1")
        assert brief(tools[12])==("call-a","Bash","running")
        # A copy of the first, empty event for a call already answered is passed on as it came.
        assert brief(tools[13])==("call-a","Bash","running") and tools[13]["parts"]==[]
        edit,applied,big,done,mcp,save,saved,cat,printed,stray=tools[14:24]
        assert brief(edit)==("call-e","Edit","proposed") and edit["parts"][:2]==[
            ["path","src/lib.rs"],["diff","-let a = 1;\n+let a = 2;\n+let b = 3;\n"]],edit
        # The applied patch replaces the proposal. What else Claude reported stays for inspection.
        assert brief(applied)==("call-e",None,"completed") and applied["parts"]==[
            ["diff","@@ -7,1 +7,2 @@\n-let a = 1;\n+let a = 2;\n+let b = 3;\n"],
            ["raw-detail","filePath: src/lib.rs\noriginalFile: "+"x"*256+"… (900 bytes)\nuserModified: false"]],applied
        assert applied["output"]=="The file src/lib.rs has been updated."
        # A large result is cut to the display allowance, never dropped or split mid-character.
        assert brief(done)==("call-f",None,"completed") and len(done["output"])==33*1024 and done["output"].startswith("1\n2\n")
        assert brief(mcp)==("call-g","docs / search","running") and mcp["parts"][0]==[
            "fields","query: fold\nfilters.kind[0]: guide\nfilters.limit: 3"],mcp
        # An MCP tool's path, content and description are arguments like any other, not an edit.
        assert brief(save)==("call-h","notes / save","running") and "label" not in save and [k for k,_ in save["parts"]]==["fields","raw"],save
        assert save["parts"][0][1]=="path: notes/a.md\ncontent: # Title\ndescription: Save a note"
        # Its JSON answer is listed by name. The answer as returned and what Claude said beside it
        # are each kept for inspection.
        assert brief(saved)==("call-h",None,"completed") and saved["notes"]==[["result","fields"]],saved
        assert saved["output"]=="saved: true\nid: 7\ntags[0]: a" and saved["parts"]==[
            ["raw-result",'{"saved": true, "id": 7, "tags": ["a"]}'],["raw-detail","server: notes\ndurationMs: 12"]],saved
        # The same kind of text printed by a command is left exactly as printed.
        assert brief(cat)==("call-i","Bash","running") and brief(printed)==("call-i",None,"completed")
        assert printed["output"]=='{"a": 1}' and "notes" not in printed,printed
        assert printed["parts"]==[["raw-detail",'stdout: {"a": 1}\nstderr: \ninterrupted: false']],printed
        assert brief(stray)==("call-zzz",None,"completed") and stray["output"]=="stray"
        assert len(tools)==24 and big["parts"][0]==["command","seq 1 20000"]
    print("Claude tool calls named at start, keyed by call, with labels, fields, patches, structured results, limits and reversed results OK")

def check_plugin(binary):
    binary=Path(binary).resolve(strict=True)
    work=binary.parent.parent/"claude-stream-check"
    shutil.rmtree(work,ignore_errors=True)
    work.mkdir()
    Adapter.home=work/"home"
    (Adapter.home/"config").mkdir(parents=True)
    # Name sections after the binary to run only those.
    sections=dict(controls=lambda: check_controls(binary),startup=lambda: check_startup(binary,work),
                  discovery=lambda: check_discovery(binary,work),settings=lambda: check_settings(binary),
                  routing=lambda: check_routing(binary),tools=lambda: check_tools(binary))
    chosen=[name for name in args[2:] if not name.startswith("--")]
    assert set(chosen) <= set(sections),chosen
    try:
        for name,section in sections.items():
            if not chosen or name in chosen:
                section()
    finally:
        shutil.rmtree(work,ignore_errors=True)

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
# Each process has the defaults of a new CLI. A choice lives only as long as it does.
MODELS=[dict(value="default",resolvedModel="claude-sonnet",displayName="Default",description="Fixture default"),
        dict(value="haiku",resolvedModel="claude-haiku",displayName="Haiku",description="Fast"),
        dict(value="sonnet",resolvedModel="claude-sonnet",displayName="Sonnet",description="Other"),
        dict(value="deep",resolvedModel="claude-deep",displayName="Deep",description="Thinks",
             supportsEffort=True,supportedEffortLevels=["low","medium","high"]),
        dict(value="first-only",resolvedModel="claude-first",displayName="Once",description="Refused after a resume"),
        dict(value="unavailable",displayName="Denied",description="Fixture")]
COMMANDS=[dict(name="review-work",description="Inspect current work (project)",descriptionEnding=" (project)",
               argumentHint="[notes]",source="project"),
          dict(name="recap",description="Summarise the conversation",argumentHint="",builtin=True,aliases=["rc"]),
          dict(name="color",description="Set the prompt colour",argumentHint="",builtin=True),
          dict(name="recap",description="A duplicate row",argumentHint="")]
TERMINAL=["color"]
effort=None        # an explicit level, as opposed to the model default
mode="default"
starts=0
LAUNCH=[]
launches=os.environ.get("FIXTURE_LAUNCHES")
if launches:
    with open(launches,"a") as log:
        quiet="--settings" in args and json.loads(args[args.index("--settings")+1])=={"disableAllHooks":True}
        kind="listing" if "--no-session-persistence" in args else "session"
        log.write(f"{os.getpid()} {resume or '-'} {kind} {'hooks-off' if quiet else 'hooks-on'}\n")
def send(kind,**values):
    print(json.dumps(dict(type=kind,session_id=session,**values)),flush=True)
def resolved():
    return next((m.get("resolvedModel") for m in MODELS if m["value"]==model),None) or "claude-sonnet"
def levels():
    return next((m.get("supportedEffortLevels",[]) for m in MODELS if m.get("resolvedModel")==resolved()),[])
def applied():
    return (effort if effort in levels() else "medium") if levels() else None

def control_item(item):
    global model,effort,mode,starts
    assert item["type"]=="control_request",item
    kind=item["request"]["subtype"]
    if kind=="interrupt":
        sys.exit(0)
    def answer(request,result):
        send("control_response",response=dict(request_id=request["request_id"],subtype="success",response=result))
    def refuse(text):
        send("control_response",response=dict(request_id=item["request_id"],subtype="error",error=text))
    if kind=="initialize":
        starts+=1
        if "forwardSubagentText" in item["request"]:
            LAUNCH.append("forward="+json.dumps(item["request"]["forwardSubagentText"]))
        if resume=="start-none":
            return
        if resume=="start-exit":
            sys.exit(1)
        if resume=="start-fail":
            return refuse("fixture startup refusal")
        if resume=="start-slow":
            time.sleep(1)
        # A real reply names the account. Roost must never pass that on.
        answer(item,dict(commands=COMMANDS,models=MODELS,pid=os.getpid(),claude_code_version="0.0.0-fixture",
                         agents=[dict(name="Explore",description="Find code",model="inherit")],
                         account=dict(email="person@example.invalid"),current_permission_mode=mode))
        if resume=="held-work":
            # A resumed conversation can report work still running before any prompt.
            send("system",subtype="background_tasks_changed",tasks=[
                dict(task_id="kept",description="runner",task_type="local_bash")])
    elif kind=="list_models":
        answer(item,dict(models=MODELS))
    elif kind=="set_model":
        if item["request"]["model"]=="unavailable":
            return refuse("Model unavailable")
        if item["request"]["model"]=="first-only" and resume:
            return refuse("Model unavailable after resume")
        model=item["request"]["model"]
        assert model in ("default","haiku","sonnet","deep","first-only"),model
        answer(item,dict(model=resolved()))
    elif kind=="get_settings":
        answer(item,dict(effective={},applied=dict(model=resolved(),effort=applied())))
    elif kind=="apply_flag_settings":
        # As the CLI does, accept a level this model lacks and then ignore it.
        effort=item["request"]["settings"].get("effortLevel")
        answer(item,{})
    elif kind=="set_permission_mode":
        wanted=item["request"]["mode"]
        if wanted=="bypassPermissions" and "--allow-dangerously-skip-permissions" not in args:
            return refuse("Cannot set permission mode to bypassPermissions because the session was not launched with --dangerously-skip-permissions")
        if wanted not in ("default","acceptEdits","plan","dontAsk","auto","bypassPermissions"):
            return refuse("Cannot set permission mode: must be one of acceptEdits, auto, bypassPermissions, default, dontAsk, plan")
        if wanted=="auto" and not levels():
            # Claude can acknowledge a request and stay where it was.
            return answer(item,dict(mode=mode))
        mode=wanted
        if wanted=="dontAsk":
            answer(item,{})      # an acknowledgement that names no mode
        else:
            answer(item,dict(mode=mode))
        if os.environ.get("FIXTURE_SILENT_MODE")!=wanted:
            send("system",subtype="status",status=None,permissionMode=mode)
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
        refuse("fixture error")
    elif kind=="mcp_status":
        sys.exit(1)
    else:
        raise AssertionError(kind)

def permission(text,key=None):
    assert "--permission-prompt-tool=stdio" in args
    # The CLI can reuse IDs across turns. Roost must not reuse its own token.
    request_id='req"1'
    request=dict(subtype="can_use_tool",tool_name="Read",tool_use_id="tool1",input={"file_path":"book"})
    if text=="other":
        request=dict(subtype="hook_callback",callback_id="hook1",input={})
    if text=="interactive":
        request["requires_user_interaction"]=True
    if text=="overlarge":
        request["input"]["file_path"]="a"*32768
    send("control_request",request_id=request_id,request=request)
    if text=="approve":
        send("control_request",request_id=request_id,request=request)  # duplicate
    if text=="unrelated approval":
        # Another turn completing must leave this request open.
        send("result",subtype="success",is_error=False,result="BACKGROUND",
             origin=dict(kind="task-notification",producer="session-task"))
    if text=="cancel":
        send("control_cancel_request",request_id=request_id)
        send("result",subtype="success",result="cancelled")
        return
    for raw in sys.stdin:
        item=json.loads(raw)
        if item["type"]=="control_request":
            control_item(item)
            continue
        assert item["type"]=="control_response",item
        body=item["response"]
        assert body["request_id"]==request_id,body
        if text in ("other","overlarge","interactive"):
            assert body["subtype"]=="error",body
            send("result",subtype="success",result="refused")
            return
        assert body["subtype"]=="success",body
        decision=body["response"]
        assert decision["toolUseID"]=="tool1" and "updatedPermissions" not in decision,decision
        if text in ("approve","unrelated approval","mode approval"):
            assert decision["behavior"]=="allow" and "updatedInput" not in decision,decision
        else:
            assert decision["behavior"]=="deny" and decision["message"],decision
        send("result",subtype="success",result=decision["behavior"]+f" mode={mode}" if text=="mode approval" else decision["behavior"])
        return

def say(text,ident,**echo):
    send("assistant",message=dict(id=ident,content=[dict(type="text",text=text)]),**echo)

def ask(tool,ident=None,**echo):
    """Call a tool, ask to use it and return the decision, or `refused` when nobody may be asked."""
    if ident:
        send("assistant",message=dict(id=ident,content=[dict(type="tool_use",id=tool,name="Read",input={"file_path":"book"})]),**echo)
    request_id="req-"+tool
    send("control_request",request_id=request_id,
         request=dict(subtype="can_use_tool",tool_name="Read",tool_use_id=tool,input={"file_path":"book"}))
    for raw in sys.stdin:
        item=json.loads(raw)
        if item["type"]=="control_request":
            control_item(item)
            continue
        assert item["type"]=="control_response" and item["response"]["request_id"]==request_id,item
        body=item["response"]
        return body["response"]["behavior"] if body["subtype"]=="success" else "refused"

def tools():
    """Four parallel read-only calls answered last first, then an edit, a large result, a call
    left unanswered, an MCP call answered with JSON, a command printing JSON and a result for
    a call never made."""
    use=lambda ident,call,name,inputs: send("assistant",message=dict(id=ident,content=[dict(type="tool_use",id=call,name=name,input=inputs)]))
    result=lambda call,content,**extra: send("user",message=dict(content=[dict(type="tool_result",tool_use_id=call,content=content,**extra)]))
    calls=[("call-a","Bash",dict(command="git diff --stat | tail -5",description="Summarise size of uncommitted changes")),
           ("call-b","Bash",dict(command="git log --oneline | head -3",description="Show recent commits")),
           ("call-c","Bash",dict(command="git status --short | wc -l",description="Count changed files")),
           ("call-d","Read",dict(file_path="roost/README.md",offset=1,limit=20))]
    outputs={"call-a":" lorien/docs/design.md  | 14 ++-\n 5 files changed","call-b":"9ddcf1a Apply Roost menu choices on Enter",
             "call-c":"Exit code 1\nwc: stdin: read: Bad file descriptor","call-d":"     1→# Roost\n     2→"}
    send("stream_event",event=dict(type="message_start",message=dict(id="msg-tools")))
    for index,(call,name,_) in enumerate(calls):
        send("stream_event",event=dict(type="content_block_start",index=index,content_block=dict(type="tool_use",id=call,name=name,input={})))
    for call,name,inputs in calls:
        use("msg-tools",call,name,inputs)
    for call in ("call-d","call-c","call-b","call-a"):
        result(call,outputs[call],is_error=call=="call-c")
    # Repeated copies of a finished call, whole and empty, must not reopen it or take anything away.
    use("msg-tools",*calls[0])
    send("stream_event",event=dict(type="content_block_start",index=0,content_block=dict(type="tool_use",id="call-a",name="Bash",input={})))
    say("Four checks done","msg-said")
    use("msg-edit","call-e","Edit",dict(file_path="src/lib.rs",old_string="let a = 1;",new_string="let a = 2;\nlet b = 3;"))
    send("user",tool_use_result=dict(filePath="src/lib.rs",originalFile="x"*900,userModified=False,structuredPatch=[
            dict(oldStart=7,oldLines=1,newStart=7,newLines=2,lines=["-let a = 1;","+let a = 2;","+let b = 3;"])]),
         message=dict(content=[dict(type="tool_result",tool_use_id="call-e",content="The file src/lib.rs has been updated.")]))
    use("msg-big","call-f","Bash",dict(command="seq 1 20000"))
    result("call-f","\n".join(str(n) for n in range(1,20001)))
    use("msg-mcp","call-g","mcp__docs__search",dict(query="fold",filters=dict(kind=["guide"],limit=3)))
    use("msg-save","call-h","mcp__notes__save",dict(path="notes/a.md",content="# Title",description="Save a note"))
    send("user",tool_use_result=dict(server="notes",durationMs=12),
         message=dict(content=[dict(type="tool_result",tool_use_id="call-h",content=[
             dict(type="text",text=json.dumps(dict(saved=True,id=7,tags=["a"])))])]))
    use("msg-cat","call-i","Bash",dict(command="cat a.json"))
    send("user",tool_use_result=dict(stdout='{"a": 1}',stderr="",interrupted=False),
         message=dict(content=[dict(type="tool_result",tool_use_id="call-i",content='{"a": 1}')]))
    result("call-zzz","stray")
    say("All done","msg-end")
    send("result",subtype="success",is_error=False,result="done")

def correlated(text,key):
    """Frames as a current CLI writes them: inputs are named on what they produce."""
    life=lambda state: send("command_lifecycle",command_uuid=key,state=state)
    mine=dict(user_message_uuids=[key])
    done=lambda text,**extra: send("result",subtype="success",is_error=False,result=text,**extra)
    if text=="unrelated":
        # A same-session completion of other work, then the real one.
        done("BACKGROUND",origin=dict(kind="task-notification",producer="session-task"))
        say("ACTUAL","msg-actual")
        done("ACTUAL")
    elif text=="stale":
        # The completion of an earlier, interrupted input names only that input.
        done("EARLIER",user_message_uuid="earlier-input",user_message_uuids=["earlier-input"])
        say("CURRENT","msg-current",**mine)
        done("CURRENT",user_message_uuid=key)
    elif text=="merged":
        # Claude took this input up inside a turn it had already begun.
        life("queued")
        say("Before the input","msg-own")
        life("started")
        send("system",subtype="status",status="requesting",user_message_uuids=["its-own",key])
        say("After the input","msg-joined",user_message_uuids=["its-own",key])
        life("completed")
        done("merged",user_message_uuids=["its-own",key])
    elif text=="pickup":
        # Claude finishes its own turn first and only then starts this input.
        life("queued")
        send("system",subtype="init",model=resolved(),permissionMode=mode)
        send("stream_event",event=dict(type="message_start",message=dict(id="msg-auto")))
        send("stream_event",event=dict(type="content_block_delta",index=0,delta=dict(type="text_delta",text="Own")))
        say("Own work","msg-auto")
        done("Own work",origin=dict(kind="task-notification"))
        life("started")
        send("system",subtype="status",status="requesting",**mine)
        say("Picked up","msg-mine",**mine)
        done("Picked up",**mine)
        life("completed")
    elif text=="queued approval":
        # Claude's own turn asks to use a tool while this input still waits.
        life("queued")
        say("Own work","msg-own")
        say("Own "+ask("own-tool","msg-own"),"msg-own")
        done("own",origin=dict(kind="task-notification"))
        life("started")
        say("Picked up","msg-mine",**mine)
        done("Picked up",**mine)
    elif text=="orphan approval":
        # A request before anything has said whose work it is.
        life("queued")
        outcome=ask("orphan-tool")
        life("started")
        say("Orphan "+outcome,"msg-mine",**mine)
        done("orphan",**mine)
    elif text=="merged approval":
        # Both runs are open. The call names its input, and a stray one names nobody.
        life("queued")
        say("Before the input","msg-own")
        life("started")
        stray=ask("stray-tool")
        say(f"Mine {ask('mine-tool','msg-joined',**mine)} stray {stray}","msg-joined",**mine)
        done("merged",user_message_uuids=["its-own",key])
    elif text=="echo":
        life("queued"); life("started")
        say("Echoed","msg-echo",**mine)
        done("Echoed",user_message_uuid=key,**mine)
        life("completed")
    else:
        return False
    return True

def turn(text,key=None):
    assert text!="withheld-model-prompt" and not text.startswith("withheld"), "Sent a prompt after a refusal"
    names=[c["name"] for c in COMMANDS]
    send("system",subtype="init",model=resolved(),permissionMode=mode,
         slash_commands=names,skills=["review-work"],agents=["Explore"],terminal_slash_commands=TERMINAL,
         plugins=[dict(name="tools",path="/private/fixture/plugin",source="tools@fixture")],
         mcp_servers=[dict(name="docs",status="connected")])
    if correlated(text,key):
        return
    if text=="background":
        send("system",subtype="background_tasks_changed",tasks=[
            dict(task_id="live",description="runner",task_type="local_bash")])
    if text=="subagent":
        send("system",subtype="task_started",task_id="sub",task_type="local_agent",
             description="review",is_backgrounded=True)
    if text=="ambiguous":
        send("system",subtype="background_tasks_changed",tasks=None)
    if text in ("approve","reject","cancel","other","overlarge","interactive","unrelated approval","mode approval"):
        return permission(text,key)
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
    if text=="state" or text.startswith("/"):
        launch="".join(x+" " for x in LAUNCH)
        say(f"State {text} model={resolved()} effort={applied()} mode={mode} {launch}starts={starts} pid={os.getpid()}","msg-state")
        send("result",subtype="success",is_error=False,result="state")
        return
    if text=="reload":
        COMMANDS.append(dict(name="fresh-skill",description="Added later",source="project"))
        send("system",subtype="commands_changed",commands=COMMANDS)
        say("Reloaded","msg-reload")
        send("result",subtype="success",is_error=False,result="reloaded")
        return
    if text=="spawn":
        # A child reports under its starting tool call, and Claude answers
        # the finished task in a turn nobody asked for.
        send("assistant",message=dict(id="msg-spawn",content=[dict(type="tool_use",id="agent-call",name="Agent",input={"prompt":"look"})]))
        send("system",subtype="task_started",task_id="child-1",tool_use_id="agent-call",task_type="local_agent",
             subagent_type="Explore",description="look around",is_backgrounded=True,spawn_depth=1)
        send("assistant",parent_tool_use_id="agent-call",agent_id="child-1",uuid="child-frame",
             message=dict(id="msg-child",content=[dict(type="text",text="Child finding")]))
        send("assistant",parent_tool_use_id="agent-call",agent_id="child-1",uuid="child-call",
             message=dict(id="msg-child-2",content=[dict(type="tool_use",id="child-tool",name="Grep",input=dict(pattern="fold",path="roost"))]))
        send("user",parent_tool_use_id="agent-call",agent_id="child-1",uuid="child-result",
             message=dict(content=[dict(type="tool_result",tool_use_id="child-tool",content="roost/README.md")]))
        say("Started a helper","msg-parent")
        send("result",subtype="success",is_error=False,result="started")
        send("system",subtype="task_updated",task_id="child-1",patch=dict(status="completed"))
        send("system",subtype="task_notification",task_id="child-1",tool_use_id="agent-call",status="completed",summary="Child finding")
        send("system",subtype="background_tasks_changed",tasks=[])
        send("system",subtype="init",model=resolved(),permissionMode=mode)
        say("Follow-up without a prompt","msg-follow")
        send("result",subtype="success",is_error=False,result="follow-up",origin=dict(kind="task-notification"))
        return
    if text=="tools":
        return tools()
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
    seen=set()
    for line in sys.stdin:
        item=json.loads(line)
        if item["type"]=="control_request":
            control_item(item)
            continue
        assert item["type"]=="user" and item["parent_tool_use_id"] is None
        assert item["message"]["role"]=="user"
        # No prompt may precede initialisation, and each carries a fresh ID.
        assert starts==1,starts
        assert item["uuid"] not in seen and len(item["uuid"])==36,item
        seen.add(item["uuid"])
        turn(item["message"]["content"],item["uuid"])
else:
    turn(sys.stdin.read())
