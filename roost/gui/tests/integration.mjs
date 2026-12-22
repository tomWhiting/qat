import {embeds,pressure} from './embed.mjs'
import {browser} from './browser.mjs'
import {spawn,execFileSync} from 'node:child_process'
import {mkdtempSync,rmSync,mkdirSync,writeFileSync,appendFileSync,renameSync} from 'node:fs'
import {fileURLToPath,pathToFileURL} from 'node:url'
import {createInterface} from 'node:readline'
import {once} from 'node:events'
import assert from 'node:assert/strict'

const dir=fileURLToPath(new URL('../../target/',import.meta.url))
const exe=dir+'release/roost'
const cwd=mkdtempSync(dir+'gui-test-')
const env=Object.fromEntries(Object.entries(process.env).filter(([k])=>!k.startsWith('ROOST_')))
Object.assign(env,{ROOST_CODEX:fileURLToPath(new URL('../../tests/fake_codex.py',import.meta.url)),TMPDIR:dir})
env.ROOST_DEVICE_DIR=cwd+'/registry'
mkdirSync(env.ROOST_DEVICE_DIR,{mode:0o700})
env.ROOST_CLAUDE=fileURLToPath(new URL('../../tests/claude_stream.py',import.meta.url))
env.CLAUDE_CONFIG_DIR=cwd+'/.claude'
const cli=(...args)=>execFileSync(exe,args,{env,cwd,encoding:'utf8',timeout:10000}).trim()
const check=(n,marker)=>{
  const end=performance.now()+5000
  while(!cli('show',String(n)).includes(marker)) assert.ok(performance.now()<end,marker)
}
async function checkIsolated(link) {
  const {origin,hash}=new URL(link)
  for(const op of ['route','device','switch']){
    const res=await fetch(origin+'/room',{method:'POST',headers:{origin,authorization:'Bearer '+hash.split('.')[1]},
      body:JSON.stringify({n:1,op,body:op==='route'?'codex':''})})
    assert.equal(res.status,403)
  }
}
let bridge,b,ok=false
try {
  cli('start')
  assert.equal(cli('ask','blocks'),'1')
  check(1,'Finished')
  cli('name','1','Astra')
  assert.equal(cli('ask','tables'),'2')
  check(2,'Done with catalogue')
  cli('name','2','Catalogue')
  bridge=spawn(exe,['gui','1','--url'],{cwd,env,stdio:['ignore','pipe','inherit']})
  const rl=createInterface({input:bridge.stdout})
  const [address]=await once(rl,'line',{signal:AbortSignal.timeout(10000)})
  const uri=new URL(address)
  assert.equal((await fetch(uri.origin+'/room',{method:'POST',headers:{origin:uri.origin}})).status,403)
  const bearer='Bearer '+uri.hash.split('.')[1]
  assert.equal((await fetch(uri.origin+'/room',{method:'POST',headers:{origin:'https://invalid.example',authorization:bearer}})).status,403)
  assert.equal((await fetch(uri.origin+'/room',{method:'POST',headers:{origin:uri.origin,authorization:bearer},body:JSON.stringify({op:'stop',n:1})})).status,400)
  for(const payload of [{op:'route',body:'other'},{op:'route',body:'claude',cwd:'/user-input'},{op:'device',context:'wrong'}]) {
    const res=await fetch(uri.origin+'/room',{method:'POST',headers:{origin:uri.origin,authorization:bearer},body:JSON.stringify({n:1,...payload})})
    assert.equal(res.status,400)
  }
  if(process.argv.includes('--webkit')) {
    const native=execFileSync(dir+'release/roost-webkit-test',[dir+'release/roost-gui/embed.html','live'],
      {env,input:address+'\n',encoding:'utf8',timeout:22000})
    console.log(native.trim())
  }
  b=await browser(cwd+'/chrome')
  const {evaluate:js,wait}=b
  await b.size(1232,850)
  await b.load(address)
  await wait('document.querySelector("#messages")?.shadowRoot?.querySelector("table")')
  await js('window.root=document.getElementById("messages").shadowRoot;window.q=s=>document.querySelector(s);true')
  await wait('root.querySelector("pre .s1")')
  assert.equal(await js('root.querySelector("td").textContent'),'Build')
  await b.shot(dir+'gui-wide.png')
  await b.call('Emulation.setEmulatedMedia',{features:[{name:'prefers-color-scheme',value:'light'}]})
  await b.shot(dir+'gui-light.png')
  await b.call('Emulation.setEmulatedMedia',{features:[]})
  console.log('Bounded host adapter, real session, Wasm syntax and tables OK')
  await js('q("#draft").value="unsent"; q("#draft").dispatchEvent(new Event("input")); q("#rooms").children[1].click()')
  await wait('root.querySelector("details")')
  assert.equal(await js('q("#draft").value'),'')
  await js('root.querySelector("summary").click()')
  await wait('root.querySelector("details table")')
  await js('q("#rooms").children[0].click()')
  await wait('root.querySelector("table")&&q("#draft").value==="unsent"')
  await js('q("#draft").select()')
  await b.call('Input.insertText',{text:'café 🪶 <img src=x onerror=bad()> & **meaning**'})
  await js('q("#send").click()')
  await wait('root.querySelectorAll("article").length===4&&root.textContent.includes("Completed café")')
  assert.equal(await js('root.querySelectorAll("img").length'),0)
  assert.ok(cli('show','1').includes('café 🪶 <img'))
  console.log('Independent drafts, folded tools, Unicode, literal HTML and send OK')
  await js(`{
    const t=root.querySelector('td strong').firstChild
    getSelection().setBaseAndExtent(t,0,t,5)
    root.querySelector('article:nth-child(2) .link').click()
  }`)
  await wait('!q("#pending").hidden && q("#pending").textContent.includes("Build")')
  await js('q("#rooms").children[1].click()')
  await wait('root.querySelector("details")')
  await js('root.querySelector("article:last-child .link").click()')
  await wait('q(".endpoint")')
  await js('q(".endpoint").click()')
  await wait('root.querySelector("td")&&getSelection().toString()==="Build"')
  await b.shot(dir+'gui-links.png')
  await js('q("#close").click()')
  // Keep a real text selection through mouse-down, drag and drop.
  await js('q("#scroll").scrollTop=0')
  const points=await js(`(()=>{
    const pos=s=>{const r=root.querySelector(s).getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]}
    const t=root.querySelector('td strong').firstChild
    getSelection().setBaseAndExtent(t,1,t,4)
    return [pos('article:nth-child(2) .link'),pos('article:first-child .name')]
  })()`)
  const mouse=(type,[x,y],buttons=1)=>b.call('Input.dispatchMouseEvent',{type,x,y,buttons,button:'left',clickCount:type==='mouseMoved'?0:1})
  await mouse('mouseMoved',points[0],0)
  await mouse('mousePressed',points[0])
  for(let i=1;i<=8;i++)await mouse('mouseMoved',points[0].map((x,j)=>x+(points[1][j]-x)*i/8))
  await mouse('mouseMoved',points[1])
  await wait('root.querySelector("article:first-child.over")')
  await mouse('mouseReleased',points[1],0)
  await wait('q("#total").textContent==="2"')
  assert.ok(await js('q("#list").textContent.includes("uil")'))
  await js('q(".relation").value="clarifies";q(".relation").dispatchEvent(new Event("input"))')
  const exported=await js('(()=>{let data;window.webkit={messageHandlers:{saveLinks:{postMessage:s=>data=JSON.parse(s)}}};q("#save").click();delete window.webkit;return data})()')
  assert.equal(exported[0].label,"clarifies")
  assert.equal(exported[1].from.quote,"uil")
  assert.equal(exported[1].to.source.field,"author")
  assert.ok(!JSON.stringify(exported).includes("Finished"))
  await js('q("#close").click()')
  console.log("Pointer drag carries the selected substring OK")
  // A conversation is a valid endpoint. Linking it cannot send a prompt.
  await js('q("#roomLink").click();root.querySelector("article:first-child .name").click()')
  await wait('q("#total").textContent==="3"')
  assert.ok(await js('q("#list").lastElementChild.textContent.includes("Astra")'))
  await js('q("#close").click()')
  // Use the public drag type on a host-owned destination outside the mount.
  await js(`(()=>{
    const d=new DataTransfer()
    root.querySelector('article:last-child .link').dispatchEvent(new DragEvent('dragstart',{dataTransfer:d}))
    q('#rooms').children[1].dispatchEvent(new DragEvent('drop',{dataTransfer:d}))
  })()`)
  await wait('q("#total").textContent==="4"')
  assert.ok(await js('q("#list").lastElementChild.textContent.includes("Catalogue")'))
  await js('q("#close").click()')
  assert.equal(await js('root.querySelectorAll("article").length'),4)
  await embeds(js)
  await b.size(390,760)
  await wait('q("#scroll").clientWidth===390')
  assert.equal(await js('document.documentElement.scrollWidth'),390)
  await b.shot(dir+'gui-mobile.png')
  console.log('Selection to source, cross-room link, return to passage and narrow layout OK')
  await js('q("#expand").click();q("#new").click()')
  await wait('q("#status").textContent.includes("#3") && !q("#empty").hidden')
  await js('q("#draft").focus()')
  await b.call('Input.insertText',{text:'hold'})
  await js('q("#send").click()')
  await wait('!q("#stop").hidden')
  await wait('q("#draft").value===""')
  await js('q("#draft").focus()')
  await b.call('Input.insertText',{text:'queued from the GUI'})
  await js('q("#queue").click()')
  await wait('q("#status").textContent.includes("1 queued")&&!q("#stop").disabled')
  await js('q("#stop").click()')
  await wait('root.textContent.includes("Interrupted")')
  assert.deepEqual(b.exceptions,[])
  console.log('Create, queue, interrupt and clean event handling OK')
  await js('q("#expand").click();q("#rooms").children[0].click()')
  await wait('root.querySelector("td")')
  cli('send','1','flood')
  await wait('root.textContent.includes("After flood")&&!q("#earlier").hidden')
  assert.ok(await js('root.querySelectorAll("article").length<12&&!root.querySelector("td")'))
  await js('q("#connections").click();q(".endpoint").click()')
  await wait('q("#notice").textContent.includes("no longer in the live view")')
  console.log('Eviction and refusal to retarget a missing reference OK')
  await js('q("#close").click();q("#draft").focus()')
  await b.call('Input.insertText',{text:'still unsent'})
  for(let n=4;n<=60;n++) assert.equal(cli('ask','hold'),String(n))
  await wait('q("#rooms").childElementCount===60 && q("#rooms").lastElementChild.dataset.state==="working"')
  await js('q("#rooms").lastElementChild.click()')
  await wait('q("#status").textContent.includes("#60")&&root.textContent.includes("hold")')
  assert.equal(await js('q("#draft").value'),'')
  await js('q("#rooms").firstElementChild.click()')
  await wait('root.textContent.includes("After flood")&&q("#draft").value==="still unsent"')
  console.log('60-slot roster, working slot 60 and return to draft OK')
  await js('q("#resume").click()')
  await wait('q(".session")?.textContent.includes("Saved work")')
  assert.equal(await js('q("#provider").textContent'),'Codex')
  assert.equal(await js('q("#saved").scrollWidth===q("#saved").clientWidth'),true)
  await js('q("#live").click()')
  assert.equal(await js('q("#choices").childElementCount'),60)
  await js('q("#term").value="unsent draft"; q("#term").dispatchEvent(new Event("input"))')
  assert.equal(await js('q("#choices").childElementCount'),1)
  await js('q("#term").dispatchEvent(new KeyboardEvent("keydown",{key:"ArrowDown",bubbles:true}))')
  assert.equal(await js('document.activeElement.textContent.includes("Live #1")'),true)
  await js('q("#history").click()')
  assert.equal(await js('q("#term").value'),'')
  await js('q("#allProjects").click()')
  await wait('q("#choices").textContent.includes("/other/project")')
  await js('q("#term").value="vscode project";q("#term").dispatchEvent(new Event("input"))')
  assert.equal(await js('q("#choices").childElementCount'),1)
  await js('q("#term").value="Rare";q("#lookup").requestSubmit()')
  await wait('q(".session")?.textContent.includes("rare-9")')
  await js('q("#recent").click()')
  await wait('!q("#older").disabled')
  await js('q("#older").click()')
  await wait('q(".session")?.textContent.includes("Rare title")')
  await js('q("#newer").click()')
  await wait('q("#choices").textContent.includes("/other/project")')
  assert.equal(await js('q("#newer").disabled'),true)
  await js('q("#older").click()')
  await wait('q(".session")?.textContent.includes("Rare title")')
  await js('q(".session").click()')
  await wait('root.textContent.includes("Recovered work")')
  await js('q("#resume").click()')
  await wait('q("#choices").childElementCount===1')
  await js('q("#older").click()')
  await wait('q(".session")?.textContent.includes("Live #61")')
  await js('q(".session").click();q("#rooms").firstElementChild.click()')
  await wait('q("#rooms").childElementCount===61&&q("#draft").value==="still unsent"&&root.textContent.includes("After flood")')
  await js('q("#resume").click()')
  await wait('q("#choices").childElementCount===1')
  await js('q("#term").value="aaaaaaaa-bbbb-cccc-dddd-111111111111";q("#term").dispatchEvent(new Event("input"))')
  assert.equal(await js('q("#lookup button").textContent'),'Open ID')
  await js('q("#lookup").requestSubmit()')
  await wait('q("#status").textContent.includes("#62")&&root.textContent.includes("Recovered work")')
  await js('q("#rooms").firstElementChild.click()')
  await wait('q("#draft").value==="still unsent"&&root.textContent.includes("After flood")')
  console.log('Saved session scope, provider search, pagination, resume, direct ID, live reuse OK')
  // Slot one exists on both hosts. Drafts and references must follow their
  // original generation, even through a same-number switch.
  await js('q("#roomLink").click(); q("#newClaude").click()')
  await wait('q("#recipient").textContent.includes("Claude Code")&&q("#rooms").childElementCount===1')
  assert.equal(await js('q("#draft").value'),'')
  await js('q("#draft").value="Claude message"; q("#draft").dispatchEvent(new Event("input")); q("#send").click()')
  await wait('root.textContent.includes("Reply Claude message")&&q("#draft").value===""')
  await js('q("#draft").value="Claude draft"; q("#draft").dispatchEvent(new Event("input"));q("#roomLink").click()')
  await wait('q("#total").textContent==="5"')
  await js('q("#list").lastElementChild.querySelector(".endpoint").click()')
  await wait('q("#draft").value==="still unsent"&&root.textContent.includes("After flood")')
  await js('q("#close").click();q("#resume").click();q("#device").click()')
  await wait('q("#choices").textContent.includes("Claude Code")')
  await js('q("#term").value="Claude draft"; q("#term").dispatchEvent(new Event("input"))')
  assert.equal(await js('q("#choices").childElementCount'),1)
  await js('q(".session").click()')
  await wait('q("#draft").value==="Claude draft"&&root.textContent.includes("Reply Claude message")')
  await js('q("#newCodex").click()')
  await wait('q("#recipient").textContent.includes("Codex")&&q("#rooms").childElementCount===63')
  assert.equal(await js('q("#draft").value'),'')
  await js('q("#rooms").firstElementChild.click()')
  await wait('q("#draft").value==="still unsent"&&root.textContent.includes("After flood")')
  assert.ok(!cli('show','1').includes("Claude message"))
  await js('q("#resume").click();q("#device").click()')
  await wait('q("#choices").textContent.includes("Claude Code")')
  await js('q("#term").value="Claude draft";q("#term").dispatchEvent(new Event("input"))')
  cli('--provider','claude','stop','--force')
  cli('--provider','claude','ask','replacement')
  await js('q(".session").click()')
  await wait('q("#saved").open&&q("#result").textContent.includes("Host changed")')
  assert.equal(await js('q("#draft").value'),'still unsent')
  await js('q("#dismiss").click()')
  cli('--provider','claude','stop','--force')
  console.log('Device switching, mixed providers, slot isolation, draft retention and stale destination refusal OK')
  cli('send','1','question')
  await wait('q("#notice").textContent.includes("Answer in the terminal")&&q("#send").disabled')
  cli('stop','--force')
  await wait('!q("#retry").hidden')
  cli('start')
  await js('q("#retry").click()')
  await wait('q("#notice").textContent.includes("Host changed")')
  assert.equal(await js('q("#draft").value'),'still unsent')
  assert.equal(await js('q("#send").disabled'),true)
  console.log('Pending request, disconnected draft and replacement host isolation OK')
  await b.load(pathToFileURL(dir+'release/roost-gui/embed.html').href)
  await wait('window.roost!=null')
  await js('roost.put({key:"a",author:"T",source:{id:"n"},text:"hello"}) && true')
  assert.equal(await js('roost.element("a").querySelector(".body").textContent'),'hello')
  console.log('Standalone offline module bundle OK')
  await b.size(900,720)
  await pressure(b)

  // Switching with a running Claude worker must leave its process and draft intact.
  const work=cwd+'/claude', config=work+'/.claude', project=config+'/projects/'+work.replace(/[^a-zA-Z0-9]/g,'-')
  const id='1cc9deaa-c88d-46a3-b246-0a8bfbbb2222'
  mkdirSync(project,{recursive:true})
  const claudeEnv={...env,HOME:work,CLAUDE_CONFIG_DIR:config,ROOST_PROVIDER:dir+'release/roost-claude',
    ROOST_CLAUDE:fileURLToPath(new URL('../../tests/claude_stream.py',import.meta.url))}
  const claude=(...args)=>execFileSync(exe,args,{cwd:work,env:claudeEnv,encoding:'utf8',timeout:10000}).trim()
  writeFileSync(project+'/'+id+'.jsonl',[
    {type:'user',cwd:work,sessionId:id,message:{role:'user',content:'Planning notes'}},
    {type:'custom-title',sessionId:id,customTitle:'Planning archive'}
  ].map(r=>JSON.stringify(r)).join('\n')+'\n')
  assert.equal(claude('ask','background'),'1')
  const primary=JSON.parse(claude('start','--json'))
  const client=spawn(exe,['gui','1','--url'],{cwd:work,env:claudeEnv,stdio:['ignore','pipe','inherit']})
  try {
    const [link]=await once(createInterface({input:client.stdout}),'line',{signal:AbortSignal.timeout(10000)})
    await b.load(link)
    await wait('document.querySelector("#messages")?.shadowRoot?.textContent.includes("Reply background")')
    await js('window.q=s=>document.querySelector(s); window.root=q("#messages").shadowRoot; true')
    const pid=claude('show','1').match(/pid=([0-9]+)/)[1]
    await js('q("#draft").value="unsent"; q("#draft").dispatchEvent(new Event("input")); q("#resume").click()')
    await wait('q("#provider").textContent==="Claude Code"&&q(".session")?.textContent.includes("Planning archive")')
    assert.ok(await js('q("#sessionHint").textContent.includes("next message")'))
    assert.equal(JSON.parse(claude('list','--json')).slots.length,1)
    await js('q(".session").click()')
    await wait('q("#status").textContent.includes("#2") && !q("#resume").disabled')
    assert.equal(JSON.parse(claude('list','--json')).slots[1].thread,id)
    await js('q("#draft").value="continue";q("#draft").dispatchEvent(new Event("input"));q("#send").click()')
    await wait('root.textContent.includes("Reply continue") && root.textContent.includes("resumed=True")')
    await js('q("#resume").click()')
    await wait('q(".session")?.textContent.includes("Live #2")')
    await js('q("#live").click(); q(".session").click()')
    await wait('q("#draft").value==="unsent" && root.textContent.includes("Reply background")')
    assert.equal(JSON.parse(claude('list','--json')).slots.length,2)
    claude('send','1','finish background')
    await wait('root.textContent.includes("Reply finish background pid='+pid+' resumed=False")')
    console.log('Claude session discovery, deferred resume, slot reuse, worker and draft retention OK')
    assert.equal(claude('--provider','codex','ask','secondary'),'1')
  } finally {
    client.kill()
    claude('stop','--force')
  }
  // The CLI can still reach the secondary host when the old primary path
  // is unusable. A GUI that probes the primary first rejects this launch.
  let fallback
  try {
    writeFileSync(primary.path,'stale',{flag:'wx'})
    // The secondary was started under this fixture HOME, which is part of provider identity.
    fallback=spawn(exe,['gui','1','--url'],{cwd:work,env:{...env,HOME:work},stdio:['ignore','pipe','inherit']})
    const [link]=await once(createInterface({input:fallback.stdout}),'line',{signal:AbortSignal.timeout(10000)})
    await b.load(link)
    await wait('document.querySelector("#messages")?.shadowRoot?.textContent.includes("Completed secondary")')
    assert.equal(JSON.parse(claude('--provider','codex','list','--json')).slots.length,1)
    console.log('GUI follows CLI selection after primary host exit OK')
  } finally {
    fallback?.kill()
    claude('--provider','codex','stop','--force')
  }
  // A different project can have a read-only provider while the first stays writable.
  const local=cwd+'/follow'
  mkdirSync(local+'/sessions',{recursive:true})
  const observer=(...args)=>execFileSync(exe,args,{cwd:local,env:{...env,LYX_HOME:local},encoding:'utf8',timeout:10000}).trim()
  const record=local+'/fixture.jsonl', announcement=local+'/sessions/reader.json'
  const append=text=>appendFileSync(record,JSON.stringify({sessionId:'a',type:'assistant',message:{content:text}})+'\n')
  writeFileSync(announcement,JSON.stringify({session:'a',record}))
  append('before attach')
  assert.equal(observer('lyx','reader','--headless'),'1')
  const follow=spawn(exe,['gui','1','--url'],{cwd:local,env,stdio:['ignore','pipe','inherit']})
  try {
    const [link]=await once(createInterface({input:follow.stdout}),'line',{signal:AbortSignal.timeout(10000)})
    await b.load(link)
    await wait('document.querySelector("#messages")?.shadowRoot?.textContent.includes("before attach")')
    await js('window.q=s=>document.querySelector(s);true')
    await wait('q("#status").textContent.includes("Read only")')
    assert.equal(await js('["draft","send","queue","new","resume"].every(id=>q("#"+id).disabled)'),true)
    assert.ok(await js('q("#routes").hidden&&q("#device").hidden'))
    await checkIsolated(link)
    append('while attached')
    await wait('q("#messages").shadowRoot.textContent.includes("while attached")')
    writeFileSync(announcement+'.next',JSON.stringify({session:'b',record}))
    renameSync(announcement+'.next',announcement)
    await wait('q("#status").textContent.includes("ended")')
    assert.equal(await js('q("#draft").disabled && q("#send").disabled'),true)
    console.log('Lyx observer history, live update, read-only controls and session change OK')
  } finally {
    follow.kill()
    observer('stop')
  }
  // The writable project host is still running, but only the demo has slot 60.
  const demo=spawn(exe,['--demo','gui','60','--url'],{cwd,env,stdio:['ignore','pipe','inherit']})
  try {
    const [link]=await once(createInterface({input:demo.stdout}),'line',{signal:AbortSignal.timeout(10000)})
    await checkIsolated(link)
    console.log('Demo launch and routing isolation OK')
  } finally {
    demo.kill()
    cli('--demo','stop','--force')
  }
  assert.deepEqual(b.exceptions,[])
  ok=true
} catch(e) {
  if(b)await b.shot(dir+'gui-failure.png').catch(()=>{})
  throw e
} finally {
  if(b)await b.close()
  if(bridge&&bridge.exitCode===null)bridge.kill()
  if(!ok){try{cli('--provider','claude','stop','--force')}catch{}}
  cli('stop','--force')
  if(ok)rmSync(cwd,{force:true,recursive:true})
}
