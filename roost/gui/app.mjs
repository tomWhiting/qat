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
const api=connect(key)
const syntax=await lexer().catch(()=>null)
const view=surface(area,{highlight:syntax})
await view.ready
let context, active=0, current, roster=[], online=false, watch, scheduled=0, follow=true
const rooms=new Map(), drafts=new Map(), records=new Map(), positions=new Map(), sending=new Set()
const labels={you:'You',agent:'Agent',command:'Command',web:'Web',files:'Files',tool:'Tool',system:'System',error:'Error'}
const states={following:'Read only · following',ended:'Read only · ended',working:'Working',input:'Needs input',draft:'Draft',sending:'Sending',ready:'Ready',paused:'Paused',error:'Error'}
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
  $('connection').textContent=value?'Connected to Roost':watch?'Disconnected':'Connecting'
  $('retry').hidden=value
  controls()
}
function controls() {
  const busy=current?.state==='working', locked=sending.has(active)
  const observing=['following','ended'].includes(current?.state)
  draft.disabled=!active||observing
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
}
function resize() {
  draft.rows=1
  draft.rows=Math.max(1,Math.min(8,Math.round(draft.scrollHeight/24)))
  controls()
}
draft.oninput=()=>{drafts.set(active,draft.value);resize();markDraft(active)}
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
function markDraft(n) { rooms.get(n)?.classList.toggle('unsent',!!drafts.get(n)) }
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
      $('rooms').append(row)
    }
    if(before&&before.thread===r.thread&&before.title===r.title&&before.agent===r.agent&&before.state===r.state&&before.queued===r.queued) continue
    row.title=[slotText(r.slot),agent(r),title(r),label(r),r.queued?r.queued+' queued':''].join(' ')
    row.dataset.state=r.state
    row.children[1].textContent=title(r)
    row.setAttribute('aria-label',row.title)
    changed=true
  }
  roster=next
  if(changed)filter()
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
    $('recipient').textContent=agent(current)+'  ·  '+slotText(active)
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
  if(first&&!follow) scroll.scrollTop=positions.get(active)??0
  if(follow) scroll.scrollTop=scroll.scrollHeight
  if(destination) {const to=destination;destination=null;reveal(to)}
}
function show(slot,force=false,target) {
  destination=target
  frame.classList.remove('open')
  if(!force&&slot===active&&online) return
  if(active) {
    positions.set(active,follow?null:scroll.scrollTop)
    drafts.set(active,draft.value)
    rooms.get(active)?.removeAttribute('aria-current')
  }
  watch?.abort()
  cancelAnimationFrame(scheduled)
  scheduled=0
  active=slot
  current=null
  follow=positions.get(slot)==null
  $('latest').hidden=follow
  draft.value=drafts.get(slot)||''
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
  const n=active
  const text=['send','queue'].includes(op)?draft.value:''
  if(!online||sending.has(n)||(['send','queue'].includes(op)&&!text.trim())) return
  if(new TextEncoder().encode(text).length>131072) {notice('Message exceeds 128 KiB.');return}
  sending.add(n)
  controls()
  notice()
  try {
    const next=await api.command(op,n,text)
    if(op==='new') {if(active===n){show(next);draft.focus()}return}
    if(text&&drafts.get(n)===text) {
      drafts.delete(n)
      markDraft(n)
      if(active===n) {draft.value='';resize();draft.focus();follow=true;scroll.scrollTop=scroll.scrollHeight}
    }
  } catch(error) {notice(slotText(n)+' · '+error.message)}
  finally {sending.delete(n);controls()}
}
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
  return {source:{context,slot:room.slot,thread:room.thread,field:'conversation'}}
}
function describe(ref) {
  const s=ref.source
  if(s.field==='conversation')return slotText(s.slot)+'  '+title(roster[s.slot-1])
  const text=s.field==='author'?s.label:ref.quote||ref.preview||s.role
  return slotText(s.slot)+'  '+safeTitle(text)
}
function enrich(ref) {
  const s=ref?.source, item=records.get(s?.local)
  if(!s||s.context!==context)return
  if(s.field==='conversation') {
    const room=roster[s.slot-1]
    if(room&&room.slot===s.slot&&room.thread===s.thread)return conversation(room)
    return
  }
  if(s.slot!==active||!item||s.thread!==current.thread||s.turn!==item.turn||s.id!==item.id||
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
  if(s.context!==context) {notice('This reference belongs to another connection.');return}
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
      b.onclick=()=>{if(active===ref.source.slot&&current)reveal(ref);else show(ref.source.slot,true,ref)}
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
  if(event.key==='Escape'){if(pending)begin(null);else if(!$('links').hidden)drawer(false);else frame.classList.remove('open')}
})
window.addEventListener('pagehide',()=>watch?.abort())
window.addEventListener('beforeunload',event=>{
  if(links.length||[...drafts.values()].some(Boolean)){event.preventDefault();event.returnValue=true}
})
if(key) show(+initial)
else {setOnline(false);draft.disabled=true;notice('Open Roost from the project directory with roost gui.')}


window.roostHasEdits=()=>links.length>0||[...drafts.values()].some(Boolean)

// Local filtering never sends keystrokes. Only submit, scope and paging
// request another bounded page from the provider.
const saved=$('saved'), term=$('term')
let page, lookup, opening=false
async function openThread(id) {
  if(opening)return
  const here=roster.find(room=>room.thread===id)
  const request=lookup
  opening=true
  try{
    const target=here?.slot??await api.command('resume',active,id)
    // Closing the picker while a resume is pending should never jump
    // away from the draft the user has returned to.
    if(request===lookup&&saved.open){saved.close();show(target)}
  }catch(e){if(request===lookup)$('result').textContent=e.message}
  finally{opening=false}

}
function directID() {
  return /^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/i.test(term.value.trim())
}
function choices() {
  const words=term.value.toLowerCase().trim().split(/\s+/)
  const items=page.rows.filter(r=>{
    const text=[r.id,r.name,r.preview,r.cwd,r.source].join(' ').toLowerCase()
    return words.every(w=>text.includes(w))
  })
  $('result').textContent=(items.length?items.length+' on this page':'No matches on this page')+
    (page.query?'  ·  Title contains “'+page.query+'”':'')
  $('choices').replaceChildren()
  for(const r of items) {
    const row=el('button','session')
    const live=roster.find(room=>room.thread===r.id)
    const stamp=r.updated?new Date(r.updated*1000).toLocaleString():''
    row.append(el('strong','',r.name||r.preview||r.id))
    if(r.name&&r.preview)row.append(el('span','',r.preview))
    row.append(el('small','',[live?'Live #'+live.slot:'Saved',stamp,r.source,r.cwd].filter(Boolean).join('  ·  ')),
      el('small','',r.id))
    row.onclick=()=>openThread(r.id)
    $('choices').append(row)
  }
}
async function loadSaved(query='',cursor='') {
  lookup?.abort()
  const request=lookup=new AbortController()
  page=null
  $('choices').replaceChildren()
  $('older').disabled=true
  $('result').textContent='Looking up saved sessions…'
  try{
    const data=await api.sessions(active,$('allProjects').checked,query,cursor,request.signal)
    if(request.signal.aborted)return
    page=data
    $('older').disabled=!page.next
    choices()
    $('choices').scrollTop=0
  }catch(e){if(!request.signal.aborted)$('result').textContent=e.message}
}
$('resume').onclick=()=>{
  term.value=''
  term.oninput()
  $('allProjects').checked=false
  saved.showModal()
  loadSaved()
}
$('dismiss').onclick=()=>saved.close()
saved.onclose=()=>{lookup?.abort();lookup=null;page=null;$('choices').replaceChildren()}
$('allProjects').onchange=()=>loadSaved(page?.query)
$('recent').onclick=()=>{term.value='';term.oninput();loadSaved()}
$('older').onclick=()=>loadSaved(page.query,page.next)
term.oninput=()=>{$('lookup').querySelector('button').textContent=directID()?'Open ID':'Search titles';if(page)choices()}
$('lookup').onsubmit=e=>{e.preventDefault();const q=term.value.trim();if(directID())return openThread(q);term.value='';loadSaved(q)}
