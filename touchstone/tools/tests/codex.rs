//! Drive ts --stdio against a local app-server peer. Never start a real provider.
#![cfg(unix)]
use std::{
    fs, io,
    io::{BufRead, BufReader, Write},
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
};

struct Case(PathBuf);

impl Drop for Case {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("clean fixture");
    }
}

impl Case {
    fn new(name: &str) -> io::Result<Self> {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../target")
            .canonicalize()?
            .join(format!("peer-codex-{name}-{}", std::process::id()));
        fs::create_dir(&dir)?;
        let case = Self(dir);
        let peer = case.0.join("provider");
        fs::write(&peer, PEER)?;
        fs::set_permissions(peer, fs::Permissions::from_mode(0o700))?;
        Ok(case)
    }

    fn start(&self, text: &str, thread: &str) -> io::Result<Child> {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ts"));
        if text == "first" {
            command.env_remove("TOUCHSTONE_CODEX");
        } else {
            command.env("TOUCHSTONE_CODEX", self.0.join("provider"));
        }
        let mut client = command
            .arg("--stdio")
            .current_dir(&self.0)
            .env("HOME", &self.0)
            .env("TOUCHSTONE_HOME", self.0.join("home"))
            .env_remove("TOUCHSTONE_AGENT")
            .env_remove("TOUCHSTONE_HISTORY")
            .env(
                "TOUCHSTONE_PROFILE_TOOLS",
                if text == "restricted" { "[]" } else { "" },
            )
            .env("TOUCHSTONE_PROVIDER", "codex")
            .env("TOUCHSTONE_MODEL", "scripted")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        writeln!(
            client.stdin.take().expect("pipe"),
            r#"{{"op":"send","run":"{text}","thread":"{thread}","text":"{text}"}}"#
        )?;
        Ok(client)
    }

    fn send(&self, text: &str, thread: &str) -> io::Result<String> {
        let out = self.start(text, thread)?.wait_with_output()?;
        assert!(out.status.success(), "ts --stdio failed");
        String::from_utf8(out.stdout).map_err(io::Error::other)
    }
}

#[test]
fn reply_reaches_client_while_codex_is_paused() -> io::Result<()> {
    let case = Case::new("stream")?;
    let gate = fs::File::create(case.0.join("continue"))?;
    gate.lock()?;
    let mut client = case.start("stream", "")?;
    let mut lines = BufReader::new(client.stdout.take().expect("pipe")).lines();
    let mut next = || lines.next().expect("expected frame");
    assert!(next()?.contains(r#""provider":"touchstone""#));
    let session = next()?;
    let thread = session_id(&session);
    assert_eq!(
        next()?,
        r#"{"run":"stream","event":"delta","id":"commentary-1","kind":"agent","text":"thinking"}"#
    );
    assert_eq!(
        next()?,
        r#"{"run":"stream","event":"delta","id":"answer","kind":"agent","text":"hel"}"#,
        "expected the first reply fragment before releasing Codex"
    );
    gate.unlock()?;
    assert_eq!(
        next()?,
        r#"{"run":"stream","event":"delta","id":"answer","kind":"agent","text":"lo"}"#
    );
    assert!(next()?.contains(r#""event":"settings""#));
    let answer = r#"{"event":"item","run":"stream","id":"answer","kind":"agent","text":"hello!"}"#;
    assert_eq!(next()?, answer);
    assert_eq!(next()?, r#"{"event":"done","run":"stream"}"#);
    assert!(lines.next().is_none());
    assert!(client.wait()?.success());

    // The completed item can differ from the deltas. Replay only the saved text.
    let replay = case.send("stream", thread)?;
    assert!(
        replay.contains(answer) && !replay.contains(r#""event":"delta""#),
        "{replay}"
    );
    let repo = case.0.join("home/sessions").join(thread).join("prime");
    let history = touchstone_history::History::open(&repo)?;
    assert_eq!(history.messages(0)?.lines().count(), 2);
    Ok(())
}

fn session_id(response: &str) -> &str {
    response
        .split_once(r#""thread":""#)
        .expect("thread")
        .1
        .split('"')
        .next()
        .expect("id")
}

#[test]
fn app_server_turns_use_touchstone_tools_and_fail_closed() -> io::Result<()> {
    let case = Case::new("tools")?;
    let home = case.0.join("home");
    fs::create_dir(&home)?;
    let settings = home.join("settings.json");
    fs::write(&settings, r#"{"codex_command":"./provider"}"#)?;
    let response = case.send("first", "")?;
    // An explicit launch override wins over the saved setting.
    fs::write(&settings, r#"{"codex_command":"./missing"}"#)?;
    assert!(response.contains(r#""text":"checked""#), "{response}");
    assert_eq!(response.matches(r#""event":"tool""#).count(), 4);
    assert!(!response.contains("unsafe"));
    assert!(response.contains(r#""event":"done""#));
    assert_eq!(fs::read_to_string(case.0.join("count"))?, "1");
    let thread = session_id(&response);
    fs::write(case.0.join("reject"), "")?;
    let rejected = case.send("never delivered", thread)?;
    assert!(rejected.contains("rejected at initialize"), "{rejected}");
    let interrupted = case.send("disconnect", thread)?;
    assert!(interrupted.contains("closed"), "{interrupted}");
    assert!(interrupted.contains(r#""event":"delta""#));
    assert!(!interrupted.contains(r#""event":"item""#));
    let resumed = case.send("second", thread)?;
    assert!(resumed.contains(r#""text":"resumed""#), "{resumed}");
    let log = Command::new("git")
        .current_dir(case.0.join("home/sessions").join(thread).join("prime"))
        .args(["log", "--format=%B"])
        .output()?;
    let log = String::from_utf8(log.stdout).map_err(io::Error::other)?;
    assert!(log.contains("never delivered") && log.contains("rejected at initialize"));
    assert!(log.contains("Delivery: rejected") && log.contains("Delivery: unknown"));
    for (request, reason) in [
        ("restricted", "cannot guarantee a tool-free profile"),
        ("error", "permission denied"),
        ("interrupt", "interrupted"),
        ("commentary", "without an answer"),
    ] {
        let response = case.send(request, "")?;
        assert!(
            response.contains(r#""event":"error""#) && response.contains(reason),
            "{response}"
        );
        assert!(!response.contains(r#""event":"done""#), "{response}");
    }
    Ok(())
}

const PEER: &str = r"#!/usr/bin/env python3
import json, os, sys
if sys.argv[1:]==['debug','models']:
    print(json.dumps(dict(models=[dict(slug='scripted',tool_mode='code_mode_only',context_window=100000,apply_patch_tool_type='freeform')])))
    sys.exit()
assert sys.argv[1]=='app-server'
with open(json.loads(sys.argv[3].split('=',1)[1])) as f:
    model=json.load(f)['models'][0]
assert model['tool_mode']=='direct' and 'apply_patch_tool_type' not in model
assert model['context_window']==100000
def read():
    return json.loads(input())
def emit(**args):
    print(json.dumps(args), flush=True)
def expect(method):
    packet=read()
    assert packet['method']==method,packet
    return packet
init=expect('initialize')
assert init['params']['capabilities']['experimentalApi']
if os.path.exists('reject'):
    os.unlink('reject')
    emit(id=init['id'], error={'code':-1,'message':'rejected at initialize'})
    sys.exit()
emit(id=init['id'], result={'userAgent':'fake'})
expect('initialized')
config=expect('config/read')
emit(id=config['id'],result=dict(config=dict(mcp_servers=dict(extra=dict(enabled=True)))))
start=expect('thread/start')
assert start['params']['config']['mcp_servers']['extra']==dict(enabled=False)
p=start['params']
assert p['ephemeral'] and p['model']=='scripted'
assert p['cwd']==os.getcwd()
assert '$TOUCHSTONE_HISTORY' in p['baseInstructions']
assert p['config']['features']['shell_tool'] is False
schemas={t['name']:t['inputSchema'] for t in p['dynamicTools']}
assert sorted(schemas)==['agent','bind','follow','shell']
for name,key in [('shell','brief'),('shell','refs_only'),('bind','brief')]:
    assert schemas[name]['properties'][key]['type']=='boolean'
    assert key not in schemas[name]['required']
emit(id=start['id'], result={'thread':{'id':'th'}})
turn=expect('turn/start')
assert turn['params']['threadId']=='th'
prompt=turn['params']['input'][-1]['text']
if prompt=='error':
    emit(id=turn['id'], error={'code':-1,'message':'permission denied'})
    sys.exit()
emit(id=turn['id'], result={'turn':{'id':'t'}})
if prompt=='stream':
    import fcntl, signal
    here=dict(threadId='th',turnId='t')
    def delta(text, **fields):
        emit(method='item/agentMessage/delta',params={**here,'itemId':'a','delta':text,**fields})
    emit(method='item/started',params=dict(**here,item=dict(type='agentMessage',id='h',phase='unknown')))
    delta('hidden',itemId='h')
    emit(method='item/started',params=dict(**here,item=dict(type='agentMessage',id='c',phase='commentary',text='')))
    delta('thinking',itemId='c')
    answer=dict(type='agentMessage',id='a',phase='final_answer',text='')
    emit(method='item/started',params=dict(**here,item=answer))
    delta('foreign',threadId='other')
    delta('stale',turnId='old')
    delta('wrong item',itemId='c')
    delta(None)
    delta('hel')
    with open('continue') as gate:
        signal.alarm(5)
        fcntl.flock(gate,fcntl.LOCK_SH)
        signal.alarm(0)
    delta('lo')
    emit(method='item/completed',params=dict(**here,item=dict(answer,text='hello!')))
    emit(method='turn/completed',params=dict(threadId='th',turn=dict(id='t',status='completed')))
    sys.exit()
if prompt=='second':
    prior=turn['params']['input'][0]['text']
    assert 'first' in prior and 'checked' in prior and 'second' not in prior
    assert 'never delivered' not in prior and 'disconnect' not in prior and 'unfinished' not in prior, prior
    emit(method='item/completed',params=dict(threadId='th', turnId='t',item={'type':'agentMessage','text':'resumed','phase':None}))
    emit(method='turn/completed',params={'threadId':'th','turn':{'id':'t','status':'completed'}})
    sys.exit()
if prompt=='commentary':
    emit(method='item/completed',params=dict(threadId='th',turnId='t',item={'type':'agentMessage','text':'thinking','phase':'commentary'}))
    emit(method='turn/completed',params={'threadId':'th','turn':{'id':'t','status':'completed'}})
    sys.exit()
if prompt=='disconnect':
    emit(method='item/agentMessage/delta',params=dict(threadId='th',turnId='t',itemId='a',delta='unfinished'))
    sys.exit()
if prompt=='interrupt':
    emit(method='turn/completed',params={'threadId':'th','turn':{'id':'t','status':'interrupted'}})
    sys.exit()
assert prompt=='first'
here={'threadId':'th','turnId':'t'}
emit(method='item/commandExecution/requestApproval',id=18,params=here)
assert read()=={'id':18,'result':{'decision':'decline'}}
def tool(req,thread,call):
    emit(method='item/tool/call',id=req,params=dict(threadId=thread,turnId='t',callId=call,namespace=None,
        tool='shell',arguments={'command':'printf 1 >> count; printf evidence','description':'Count calls','brief':True}))
    result=read()
    assert result['id']==req
    return result['result']
assert not tool('other','other','unsafe')['success']
done=tool('rpc','th','a')
assert done['success']
out=done['contentItems'][0]
assert out['type']=='inputText' and 'evidence' in out['text']
assert not json.loads(out['text'])['actions']
assert not tool(123,'th','a')['success']
emit(method='item/tool/call',id=124,params=dict(**here,callId='b',namespace=None,
    tool='shell',arguments=dict(description='Keep both streams',command='printf only-on-disk; exit 3',refs_only=True)))
kept=read()['result']
assert kept['success']
compact=json.loads(kept['contentItems'][0]['text'])
row=compact['items'][0]
assert compact['status']=='failed' and row['exit']=='exit status: 3'
assert 'text' not in row and row['output']['stdout']['bytes']==12
for phase,text in [('commentary','thinking'),('final_answer','checked')]:
    emit(method='item/completed',params=dict(**here,item={'id':phase,'type':'agentMessage','text':text,'phase':phase}))
emit(method='turn/completed',params={'threadId':'th','turn':{'id':'t','status':'completed'}})
";
