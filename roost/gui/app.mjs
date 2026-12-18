import {surface,lexer,referenceHandle,referenceTarget} from './surface.mjs'
import {connect} from './client.mjs'
import {el,icon,button} from './icons.mjs'

const $=id=>document.getElementById(id)
const frame=$('frame'), area=$('messages'), scroll=$('scroll'), draft=$('draft')
const narrow=matchMedia('(max-width: 740px)')
for(const node of document.querySelectorAll('[data-icon]')) node.prepend(icon(node.dataset.icon))
const address=location.hash.slice(1)||history.state?.address||''
const [initial,key]=address.split('.')
if(location.hash) history.replaceState({address},'',location.pathname)
const adapter=id=>connect(key,'/room',id)
const identity=(n,id=context)=>id+':'+n
const projects=new Map()
let api=adapter(),routing=false
const providerName=name=>name==='claude'?'Claude Code':name==='codex'?'Codex':name
const leaf=path=>path?.split('/').at(-1)||path
const syntax=await lexer().catch(()=>null)
const view=surface(area,{highlight:syntax})
await view.ready
let context, active=0, current, roster=[], online=false, watch, scheduled=0, follow=true
const rooms=new Map(), drafts=new Map(), records=new Map(), positions=new Map(), sending=new Set()
const labels={you:'You',agent:'Agent',command:'Command',web:'Web',files:'Files',tool:'Tool',system:'System',error:'Error'}
const states={background:'Background activity',following:'Read only · following',ended:'Read only · ended',working:'Working',input:'Needs input',draft:'Draft',sending:'Sending',ready:'Ready',paused:'Paused',error:'Error'}
const tools=new Set(['tool','command','files','web'])
const title=r=>r.title||r.agent||'Conversation '+r.slot
const agent=r=>r?.agent||'Agent'
const slotText=n=>'#'+n
const label=r=>states[r.state]||r.state
const safeTitle=t=>t.replace(/\s+/g,' ').trim().slice(0,90)
let pending, destination
const links=[]
function notice(text='') {
  $('notice').textContent=text
  $('notice').hidden=!text
}
function setOnline(value) {
  online=value
  frame.classList.toggle('connected',online)
  const project=projects.get(context)
  $('connection').textContent=value&&project?project.name:watch?'Disconnected':'Connecting'
  $('connection').title=project?.cwd||''
  $('retry').hidden=value
  controls()
}
function controls() {
  const busy=current?.state==='working', locked=sending.has(identity(active))
  const observing=['following','ended'].includes(current?.state)
  draft.disabled=!active||!context||observing
  if(observing) draft.placeholder='Read only · message in the original session'
  $('roomLink').disabled=!current
  $('send').disabled=observing||!online||locked||!draft.value.trim()||current?.state==='input'
  $('send').setAttribute('aria-label',busy?'Steer turn':'Send message')
  $('send').title=busy?'Steer turn':'Send message'
  $('queue').hidden=!busy
  $('queue').disabled=$('send').disabled
  $('stop').hidden=!busy
  $('stop').disabled=!online||locked
  $('new').disabled=observing||!online
  $('resume').disabled=observing||!online
  $('newCodex').disabled=$('newClaude').disabled=observing||!online||routing
}
function resize() {
  draft.rows=1
  draft.rows=Math.max(1,Math.min(8,Math.round(draft.scrollHeight/24)))
  controls()
}
draft.oninput=()=>{drafts.set(identity(active),draft.value);resize();markDraft(active)}
const resizeObserver=new ResizeObserver(()=>{
  if(follow) scroll.scrollTop=scroll.scrollHeight
})
resizeObserver.observe(area)
resizeObserver.observe(scroll)
scroll.onscroll=()=>{
  if(!current)return
  follow=scroll.scrollHeight-scroll.scrollTop-scroll.clientHeight<25
  $('latest').hidden=follow
}
$('latest').onclick=()=>{follow=true;scroll.scrollTop=scroll.scrollHeight}
$('expand').onclick=()=>frame.classList.toggle(narrow.matches?'open':'closed')
$('collapse').onclick=()=>{if(narrow.matches)frame.classList.remove('open');else frame.classList.add('closed')}
$('shade').onclick=()=>frame.classList.remove('open')
function filter() {
  const query=$('filter').value.trim().toLowerCase()
  let count=0
  for(const [n,row] of rooms) {
    row.hidden=!row.title.toLowerCase().includes(query)&&!roster[n-1]?.thread.toLowerCase().includes(query)
    if(!row.hidden) count++
  }
  $('count').textContent=count
}
$('filter').oninput=filter
function markDraft(n) { rooms.get(n)?.classList.toggle('unsent',!!drafts.get(identity(n))) }
function updateRooms(next) {
  let changed=false
  for(const r of next) {
    const before=roster[r.slot-1]
    let row=rooms.get(r.slot)
    if(!row) {
      row=el('button','room')
      row.type='button'
      row.append(el('span','signal'),el('span','roomtitle'),el('span','number',slotText(r.slot)))
      row.onclick=()=>show(r.slot)
      referenceTarget(row,from=>join(enrich(from),conversation(roster[r.slot-1])))
      rooms.set(r.slot,row)
      markDraft(r.slot)
      $('rooms').append(row)
    }
    if(before&&before.thread===r.thread&&before.title===r.title&&before.agent===r.agent&&before.state===r.state&&before.queued===r.queued&&before.model===r.model) continue
    row.title=[slotText(r.slot),agent(r),title(r),label(r),r.queued?r.queued+' queued':''].join(' ')
    row.dataset.state=r.state
    row.children[1].textContent=title(r)
    row.setAttribute('aria-label',row.title)
    changed=true
  }
  roster=next
  if(changed) {
    filter()
    if(saved.open&&!onDevice) choices()
  }
}
function source(item) {
  return {context,slot:active,thread:current.thread,turn:item.turn,id:item.id,local:item.key,role:item.kind}
}
function present(item) {
  const author=item.kind==='agent'?agent(current):labels[item.kind]||item.kind
  const tool=tools.has(item.kind)
  const target=source(item)
  return {
    key:item.key,source:target,authorSource:{...target,field:'author',label:author},
    author,at:item.observed?item.observed*1000:null,text:item.text,
    fold:tool?safeTitle(item.text.split('\n',1)[0])||author:null,
    tone:tool?'tool':item.kind==='you'?'self':item.kind
  }
}
function flush(batch,updates,first) {
  const previous=current
  context=batch.context
  if(first) {
    displayProvider(batch.provider)
    projects.set(context,{cwd:batch.cwd,name:providerName(provider)+' · '+leaf(batch.cwd)})
    $('routes').hidden=$('device').hidden=!batch.launcher
    if(batch.launcher){
      $('project').textContent='Launch project · '+leaf(batch.launcher)
      $('project').title=batch.launcher
      for(const id of ['newCodex','newClaude'])$(id).title=$(id).textContent+' in '+batch.launcher
    }
  }
  updateRooms(batch.roster)
  current=roster[active-1]
  if(first) {
    rooms.get(active)?.setAttribute('aria-current','true')
    rooms.get(active)?.scrollIntoView({block:'nearest'})
    setOnline(true)
  }
  if(first||current.agent!==previous.agent||current.state!==previous.state||
    current.model!==previous.model||current.title!==previous.title||current.queued!==previous.queued) {
    $('agent').textContent=current.agent||title(current)
    document.title=$('agent').textContent+' · Roost'
    $('status').textContent=slotText(active)+'  ·  '+label(current)+(current.queued?'  ·  '+current.queued+' queued':'')
    $('model').textContent=current.model
    $('recipient').textContent=agent(current)+'  ·  '+slotText(active)+'  ·  '+projects.get(context).name
    draft.placeholder='Message '+agent(current)+'…'
    controls()
  }
  if(batch.offline) {setOnline(false);notice(batch.offline)}
  else if(batch.pending) notice('Request '+batch.pending+' is waiting in Roost. Answer in the terminal.')
  else if($('notice').textContent.startsWith('Request ')) notice()
  $('earlier').hidden=!batch.dropped
  for(const k of records.keys()) {
    if(+k>=+batch.first) break
    records.delete(k)
    view.remove(k)
  }
  for(const [k,item] of updates) {
    if(+k<+batch.first) continue
    records.set(k,item)
    view.put(present(item))
  }
  if(previous&&(previous.agent!==current.agent||previous.thread!==current.thread))
    for(const item of records.values()) view.put(present(item))
  $('empty').hidden=!!records.size
  if(first&&!follow) scroll.scrollTop=positions.get(identity(active))??0
  if(follow) scroll.scrollTop=scroll.scrollHeight
  if(destination) {const to=destination;destination=null;reveal(to)}
}
function show(slot,force=false,target,host=context) {
  destination=target
  frame.classList.remove('open')
  if(!force&&host===context&&slot===active&&online) return
  if(active) {
    positions.set(identity(active),follow?null:scroll.scrollTop)
    drafts.set(identity(active),draft.value)
    rooms.get(active)?.removeAttribute('aria-current')
  }
  watch?.abort()
  cancelAnimationFrame(scheduled)
  scheduled=0
  if(host!==context){
    context=host
    api=adapter(context)
    rooms.clear()
    roster=[]
    $('rooms').replaceChildren()
    $('filter').value=''
  }
  active=slot
  current=null
  follow=positions.get(identity(slot))==null
  $('latest').hidden=follow
  draft.value=drafts.get(identity(slot))||''
  records.clear()
  view.replace([])
  $('agent').textContent='Connecting…'
  $('status').textContent=slotText(slot)
  $('model').textContent=''
  $('recipient').textContent=slotText(slot)
  $('empty').hidden=true
  $('earlier').hidden=true
  draft.placeholder='Message '+slotText(slot)+'…'
  watch=null
  setOnline(false)
  resize()
  notice()
  const {signal}=watch=new AbortController()
  let first=true, latest
  const updates=new Map()
  api.watch(slot,batch=>{
    if(signal.aborted||batch.slot!==active) return
    if(context&&context!==batch.context)throw Error('Host changed. Reopen Roost.')
    latest=batch
    // Background tabs can suspend frame delivery while the stream advances.
    for(const k of updates.keys()) if(+k<+batch.first) updates.delete(k)
    for(const item of batch.items) updates.set(item.key,item)
    function paint(){
      scheduled=0
      flush(latest,updates,first)
      first=false
      updates.clear()
    }
    // WebKit can suspend animation frames until a host view is visible.
    // Resolve initial navigation immediately, even when mounted offscreen.
    if(first) paint()
    else if(!scheduled) scheduled=requestAnimationFrame(paint)
  },signal).catch(error=>{
    if(signal.aborted)return
    cancelAnimationFrame(scheduled)
    scheduled=0
    setOnline(false)
    notice(error.message+' · Your draft stays here.')
  })
}
async function command(op) {
  const n=active, id=identity(n), start=watch
  const text=['send','queue'].includes(op)?draft.value:''
  if(!online||sending.has(id)||(['send','queue'].includes(op)&&!text.trim())) return
  if(new TextEncoder().encode(text).length>131072) {notice('Message exceeds 128 KiB.');return}
  sending.add(id)
  controls()
  notice()
  try {
    const next=await api.command(op,n,text)
    if(op==='new') {if(start===watch){show(next);draft.focus()}return}
    if(text&&drafts.get(id)===text) {
      drafts.delete(id)
      if(identity(n)===id)markDraft(n)
      if(identity(active)===id) {draft.value='';resize();draft.focus();follow=true;scroll.scrollTop=scroll.scrollHeight}
    }
  } catch(error) {if(start===watch)notice(slotText(n)+' · '+error.message)}
  finally {sending.delete(id);controls()}
}
async function route(name) {
  if(!online||routing)return
  const start=watch
  routing=true
  controls()
  notice('Opening '+providerName(name)+'…')
  try{
    const result=await api.route(name)
    if(start===watch&&!saved.open){show(result.slot,false,null,result.context);draft.focus()}
    else if(start===watch)notice()
  }catch(error){if(start===watch)notice(error.message)}
  finally{routing=false;controls()}
}
$('newClaude').onclick=()=>route('claude')
$('newCodex').onclick=()=>route('codex')
$('new').onclick=()=>command('new')
$('compose').onsubmit=e=>{e.preventDefault();if(!$('send').disabled)command('send')}
$('queue').onclick=()=>command('queue')
$('stop').onclick=()=>command('interrupt')
$('retry').onclick=()=>show(active,true)
draft.onkeydown=e=>{
  if(e.isComposing||e.key!=='Enter'||e.shiftKey||e.altKey) return
  e.preventDefault()
  if(!e.repeat&&!$('send').disabled) command(e.ctrlKey&&!$('queue').hidden?'queue':'send')
}

// This client provides one optional use of references. They remain local
// to the window. No link, selection or draft is posted to a provider.
function conversation(room) {
  if(!room)return
  return {source:{context,slot:room.slot,thread:room.thread,field:'conversation'},preview:safeTitle(title(room))}
}
function describe(ref) {
  const s=ref.source
  const text=s.field==='author'?s.label:ref.quote||ref.preview||s.role
  return (s.context===context?'':(projects.get(s.context)?.name||'Other host')+' · ')+slotText(s.slot)+'  '+safeTitle(text)
}
function enrich(ref) {
  const s=ref?.source, item=records.get(s?.local)
  if(!s||s.context!==context)return
  if(s.field==='conversation') {
    const room=roster[s.slot-1]
    if(room&&room.slot===s.slot&&room.thread===s.thread)return conversation(room)
    return
  }
  if(!current||s.slot!==active||!item||s.thread!==current.thread||s.turn!==item.turn||s.id!==item.id||
    s.role!==item.kind||s.field&&s.field!=='author') return
  if(s.field==='author') {
    const author=present(item).authorSource
    if(s.label===author.label) return {source:author}
    return
  }
  if(ref.start!=null&&!view.locate(s.local,ref))return
  if(ref.start==null)return {source:source(item),preview:safeTitle(item.text)}
  return {source:source(item),start:ref.start,end:ref.end,quote:ref.quote}
}
function begin(ref) {
  pending=ref
  $('pending').hidden=!ref
  $('pending').firstElementChild.textContent=ref?'Connect '+describe(ref)+'  ·  Choose another reference':''
}
function reveal(ref) {
  const s=ref.source,item=records.get(s.local)
  if(s.context!==context||s.slot!==active) {notice('This reference belongs to another connection.');return}
  if(s.field==='conversation'&&s.thread===current.thread) {
    $('roomLink').focus()
    if(narrow.matches)drawer(false)
    return
  }
  if(!item||s.thread!==current.thread||s.id!==item.id||s.turn!==item.turn||
    s.role!==item.kind||s.field==='author'&&s.label!==present(item).author) {
    notice('This source is no longer in the live view.');return
  }
  const result=view.locate(s.local,ref,{allowSource:true})
  if(!result){notice('This passage has changed.');return}
  follow=false
  const {node,range}=result
  node.scrollIntoView({block:'center'})
  if(range) {
    const selection=area.shadowRoot.getSelection?.()||getSelection()
    selection.removeAllRanges()
    selection.addRange(range)
    const box=range.getBoundingClientRect(), pane=scroll.getBoundingClientRect()
    scroll.scrollTop+=box.top-pane.top-pane.height/2
  } else node.focus({preventScroll:true})
  if(narrow.matches) drawer(false)
}
function drawer(open) {
  $('links').hidden=!open
  $('connections').setAttribute('aria-expanded',String(open))
  if(!open)return
  $('list').replaceChildren()
  if(!links.length) $('list').append(el('p','instructions','Select words first to connect a passage. Drag a link handle to a message, name or conversation, or click two references.'))
  for(const pair of links) {
    const row=el('div','pair')
    const remove=button('Remove link','close')
    remove.onclick=()=>{links.splice(links.indexOf(pair),1);renderLinks()}
    row.append(remove)
    const label=el('input','relation')
    label.setAttribute('aria-label','Link label')
    label.placeholder='Label (optional)'
    label.value=pair.label
    label.maxLength=256
    label.oninput=()=>{pair.label=label.value}
    for(const ref of [pair.from,pair.to]) {
      if(ref===pair.to)row.append(label)
      const b=el('button','endpoint',describe(ref))
      b.title=projects.get(ref.source.context)?.name||''
      b.onclick=()=>{
        if(ref.source.context!==context)jump(ref.source.context,ref.source.slot,ref)
        else if(active===ref.source.slot&&current)reveal(ref)
        else show(ref.source.slot,true,ref)
      }
      row.append(b)
    }
    $('list').append(row)
  }
}
function renderLinks() {
  $('total').textContent=links.length||''
  $('save').disabled=!links.length
  drawer(true)
}
function join(a,b) {
  if(!a||!b)return
  if(JSON.stringify(a.source)===JSON.stringify(b.source)&&a.start===b.start&&a.end===b.end){begin(null);return}
  if(links.length>=256) {notice('Remove a link before adding more.');return}
  links.push({from:a,to:b,label:''})
  begin(null)
  renderLinks()
}
function choose(detail) {
  const ref=enrich(detail)
  if(!ref)return
  if(pending) join(pending,ref)
  else begin(ref)
}
area.addEventListener('roost-reference',e=>choose(e.detail))
referenceHandle($('roomLink'),()=>conversation(current),(type,ref)=>{
  if(type==='roost-reference')choose(ref)
})
area.addEventListener('roost-link',e=>join(enrich(e.detail.from),enrich(e.detail.to)))
$('pending').lastElementChild.onclick=()=>begin(null)
$('connections').onclick=()=>{if($('links').hidden)renderLinks();else drawer(false)}
$('close').onclick=()=>drawer(false)
$('save').onclick=()=>{
  // Display previews never leave the window. Include only explicitly selected text.
  const endpoint=({source,start,end,quote})=>({source,start,end,quote})
  const json=JSON.stringify(links.map(({from,to,label})=>({from:endpoint(from),to:endpoint(to),label})),null,2)
  const native=window.webkit?.messageHandlers?.saveLinks
  if(native) {native.postMessage(json);return}
  const file=new Blob([json],{type:'application/json'})
  const a=el('a')
  a.download='roost-links.json'
  a.href=URL.createObjectURL(file)
  a.click()
  setTimeout(()=>URL.revokeObjectURL(a.href),10000)
}
document.addEventListener('keydown',event=>{
  if(event.key==='Escape'&&!$('saved').open){if(pending)begin(null);else if(!$('links').hidden)drawer(false);else frame.classList.remove('open')}
})
window.addEventListener('pagehide',()=>watch?.abort())
window.addEventListener('beforeunload',event=>{
  if(links.length||[...drafts.values()].some(Boolean)){event.preventDefault();event.returnValue=true}
})
window.roostHasEdits=()=>links.length>0||[...drafts.values()].some(Boolean)

// Filtering and switching live slots stay local. Only an explicit saved
// selection can open a session. Late replies must never take focus back.
const saved=$('saved'), term=$('term'), results=$('choices'), submit=$('lookup').querySelector('button')
let page, lookup, opening, provider='', live=false, onDevice=false, filters=['','',''], historyCursors=[], failure=''
let scanning, discovered=[], deviceStatus='', deviceOffset=0
const devicePage=80
// Keep the original watch and composer alive until the selected destination
// has proved that it still owns the slot. Contexts never track replacements.
async function jump(id,slot,ref) {
  const start=watch,request=opening={}
  try{
    await adapter(id).command('switch',slot,'')
    if(request!==opening||start!==watch||(ref?saved.open:!saved.open))return
    if(!ref)saved.close()
    show(slot,!!ref,ref,id)
  }catch(e){
    if(request!==opening||start!==watch)return
    if(ref)notice(e.message)
    else $('result').textContent=e.message
  }finally{if(request===opening)opening=null}
}
async function scanDevice() {
  scanning?.abort()
  const {signal}=scanning=new AbortController()
  discovered=[]
  deviceOffset=0
  deviceStatus='Looking up live hosts…'
  mode('device')
  try{
    const hosts=await api.device(signal)
    if(signal.aborted)return
    discovered=hosts.flatMap(h=>h.slots.map(room=>({...room,cwd:h.cwd,host:h.context,source:providerName(h.provider)})))
    deviceStatus=discovered.length?'':'No live slots registered on this device.'
  }catch(e){
    if(signal.aborted)return
    deviceStatus=e.message
  }
  if(onDevice)choices()
}
function displayProvider(name) {
  provider=name
  $('provider').textContent=providerName(name)
}
async function openThread(id,slot) {
  if(opening||!saved.open)return
  const here=slot??roster.find(room=>room.thread===id)?.slot
  if(here){saved.close();show(here);return}
  const request=opening={},start=watch
  $('result').textContent='Opening session…'
  try{
    const target=await api.command('resume',active,id)
    if(request===opening&&saved.open&&start===watch){saved.close();show(target)}
  }catch(e){if(request===opening)$('result').textContent=e.message}
  finally{if(request===opening)opening=null}
}
function directID() {
  return !live&&/^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/i.test(term.value.trim())
}

function choices() {
  const selected=results.contains(document.activeElement)?document.activeElement.dataset.key:null
  const words=term.value.toLowerCase().trim().split(/\s+/)
  const list=onDevice?discovered:live?roster:page?.rows??[]
  const opened=new Map(roster.filter(r=>r.thread).map(r=>[r.thread,r]))
  const rows=document.createDocumentFragment()
  let restore, total=0
  for(const r of list) {
    const host=onDevice?r.host:context
    const room=live?r:opened.get(r.id)
    const id=live?r.thread:r.id
    const name=live?title(r):r.name||r.preview||id
    const state=room?'Live #'+room.slot:'Saved'
    const info=room?[label(room),room.agent,room.model,room.queued?room.queued+' queued':'',
      room.slot===active&&context===host?'Current':'',drafts.get(identity(room.slot,host))?'Unsent draft':'']:[]
    const stamp=r.updated?new Date(r.updated*1000).toLocaleString():''
    const text=[name,id,r.preview,r.cwd,r.source,state,stamp,...info].join(' ').toLowerCase()
    if(!words.every(w=>text.includes(w)))continue
    if(onDevice&&(++total<=deviceOffset||total>deviceOffset+devicePage))continue
    const row=el('button','session')
    row.dataset.key=live?identity(room.slot,host):id
    if(row.dataset.key===selected)restore=row
    const heading=el('span','sessionTitle')
    heading.append(el('strong','',name),el('small','',state))
    row.append(heading)
    if(r.preview&&r.preview!==name)row.append(el('span','summary',r.preview))
    const details=[...info,stamp,r.source].filter(Boolean).join('  ·  ')
    if(details)row.append(el('small','',details))
    if(r.cwd)row.append(el('small','path',r.cwd))
    if(id)row.append(el('small','',id))
    row.title=[name,r.preview,r.cwd,id].filter(Boolean).join('\n')
    row.onclick=()=>onDevice?jump(host,room.slot):openThread(id,room?.slot)
    rows.append(row)
  }
  const count=rows.childElementCount
  if(onDevice){
    $('backDevice').disabled=deviceOffset===0
    $('nextDevice').disabled=deviceOffset+count>=total
  }
  if(!opening) $('result').textContent=onDevice?deviceStatus||(count?(deviceOffset+1)+'–'+(deviceOffset+count)+' of '+total+' live sessions':'No matches'):live?count+' of '+list.length+' live in this host':
    !page?failure||'Looking up saved sessions…':
    (count?count+' on this page':'No matches on this page')+
    (page.query?'  ·  Title contains “'+page.query+'”':'')
  results.replaceChildren(rows)
  if(selected)(restore??term).focus({preventScroll:true})
  $('sessionHint').textContent=onDevice?'Live sessions across projects. Select a row to switch hosts.':live?'Switch slots without stopping the current turn.':
    provider==='claude'?'Claude resumes on the next message in this host’s working directory.':
    'Use ↑ ↓ to choose and Enter to open. Live sessions reuse their slot.'
}
function mode(scope) {
  opening=null
  filters[onDevice?2:+live]=term.value
  live=scope!=='history'
  onDevice=scope==='device'
  term.value=filters[onDevice?2:+live]
  term.placeholder=onDevice?'Filter hosts, projects or sessions':live?'Filter by name, model, state or ID':'Filter this page or paste an ID'
  for(const name of ['device','live','history'])$(name).setAttribute('aria-pressed',String(scope===name))
  $('devicePages').hidden=!onDevice
  $('provider').hidden=onDevice
  $('pages').hidden=submit.hidden=live
  submit.textContent=directID()?'Open ID':'Search titles'
  choices()
  results.scrollTop=0
  term.focus()
}
async function loadSaved(query='',cursors=[]) {
  opening=null
  lookup?.abort()
  const request=lookup=new AbortController()
  page=null
  failure=''
  $('newer').disabled=$('older').disabled=true
  choices()
  try{
    const data=await api.sessions(active,$('allProjects').checked,query,cursors.at(-1)??'',request.signal)
    if(request.signal.aborted)return
    page=data
    historyCursors=cursors
    if(page.provider)displayProvider(page.provider)
    $('older').disabled=!page.next
    $('newer').disabled=!cursors.length
  }catch(e){
    if(request.signal.aborted)return
    failure=e.message
  }
  if(!live){choices();results.scrollTop=0}
}
$('resume').onclick=()=>{
  filters=['','','']
  term.value=''
  $('allProjects').checked=false
  page=null
  saved.showModal()
  mode('history')
  loadSaved()
}
$('dismiss').onclick=()=>saved.close()
saved.onclose=()=>{
  if(saved.open)return
  lookup?.abort()
  scanning?.abort()
  discovered=[]
  lookup=opening=page=null
  historyCursors=[]
  results.replaceChildren()
}
$('history').onclick=()=>mode('history')
$('live').onclick=()=>mode('live')
$('device').onclick=$('rescan').onclick=scanDevice
$('backDevice').onclick=()=>{deviceOffset-=devicePage;choices();results.scrollTop=0}
$('nextDevice').onclick=()=>{deviceOffset+=devicePage;choices();results.scrollTop=0}
$('allProjects').onchange=()=>loadSaved(page?.query)
$('recent').onclick=()=>{term.value='';term.oninput();loadSaved()}
$('older').onclick=()=>loadSaved(page.query,[...historyCursors.slice(-63),page.next])
$('newer').onclick=()=>loadSaved(page.query,historyCursors.slice(0,-1))
term.oninput=()=>{opening=null;if(onDevice)deviceOffset=0;submit.textContent=directID()?'Open ID':'Search titles';choices();results.scrollTop=0}
$('lookup').onsubmit=e=>{
  e.preventDefault()
  if(live)return results.firstElementChild?.focus()
  const q=term.value.trim()
  if(directID())return openThread(q)
  term.value=''
  loadSaved(q)
}
saved.onkeydown=e=>{
  if(e.isComposing||e.altKey||e.metaKey||e.ctrlKey||e.shiftKey)return
  const row=e.target.closest('.session')
  if(!row&&e.target!==term)return
  if(e.key==='ArrowDown'||e.key==='ArrowUp') {
    e.preventDefault()
    if(e.key==='ArrowDown')(row?row.nextElementSibling:results.firstElementChild)?.focus()
    else (row?row.previousElementSibling??term:results.lastElementChild)?.focus()
  }
}

if(key) show(+initial)
else {setOnline(false);draft.disabled=true;notice('Open Roost from the project directory with roost gui.')}
