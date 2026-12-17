// Transport-free. Instances share no data, navigation, keyboard bindings,
// scroll container or global component names. The host owns all connections.
import {el,button,icon} from './icons.mjs'
import {renderText} from './text.mjs'
export {lexer} from './text.mjs'
export const referenceType='application/x-roost-reference+json'
const time=new Intl.DateTimeFormat(undefined,{hour:'numeric',minute:'2-digit'})

// An embedding app can use either gesture independently on any element.
// No document listeners, global drag registry or assumptions about endpoints.
export function referenceHandle(handle,read,emit) {
  // Cancelling mouse-down prevents native dragging. Capture the source
  // before the browser collapses its selection.
  let pressed
  const draggable=handle.draggable
  const down=()=>{pressed=read()}
  const click=e=>{
    const detail=e.detail&&pressed?pressed:read()
    pressed=null
    if(detail)emit('roost-reference',detail)
  }
  const drag=e=>{
    const detail=pressed||read()
    pressed=null
    if(!detail){e.preventDefault();return}
    e.dataTransfer.effectAllowed='link'
    e.dataTransfer.setData(referenceType,JSON.stringify(detail))
    emit('roost-drag',detail)
  }
  handle.draggable=true
  handle.addEventListener('mousedown',down)
  handle.addEventListener('click',click)
  handle.addEventListener('dragstart',drag)
  return ()=>{
    handle.draggable=draggable
    handle.removeEventListener('mousedown',down)
    handle.removeEventListener('click',click)
    handle.removeEventListener('dragstart',drag)
  }
}

export function referenceTarget(node,accept) {
  const over=e=>{
    if(e.dataTransfer.types.includes(referenceType)) {
      e.preventDefault()
      e.dataTransfer.dropEffect='link'
      node.classList.add('over')
    }
  }
  const leave=e=>{if(!node.contains(e.relatedTarget))node.classList.remove('over')}
  const drop=e=>{
    node.classList.remove('over')
    const value=e.dataTransfer.getData(referenceType)
    if(!value||value.length>262144)return
    e.preventDefault()
    let from
    try {from=JSON.parse(value)} catch {return}
    if(from?.source!=null)accept(from,e.target)
  }
  node.addEventListener('dragover',over)
  node.addEventListener('dragleave',leave)
  node.addEventListener('drop',drop)
  return ()=>{
    node.classList.remove('over')
    node.removeEventListener('dragover',over)
    node.removeEventListener('dragleave',leave)
    node.removeEventListener('drop',drop)
  }
}

export function surface(host, {highlight, references=true, stylesheet, format=renderText}={}) {
  const root=host.shadowRoot||host.attachShadow({mode:'open'})
  if(root.childElementCount) throw Error('Mount in an empty container')
  const style=el('link')
  style.rel='stylesheet'
  style.href=stylesheet||new URL('surface.css',import.meta.url)
  const ready=new Promise((resolve,reject)=>{
    style.onload=resolve
    style.onerror=()=>reject(Error('Could not load surface styles'))
  })
  const stream=el('div','stream')
  stream.setAttribute('role','list')
  root.append(style,stream)
  const rows=new Map(), origins=new WeakMap()
  const emit=(type,detail)=>host.dispatchEvent(new CustomEvent(type,{detail,bubbles:true,composed:true}))
  function selection(within,original) {
    const s=root.getSelection?.()||window.getSelection()
    // WebKit can report a collapsed selection at the shadow host, even
    // though its composed range still holds both real endpoints.
    if(!s) return
    const r=s.getComposedRanges?.({shadowRoots:[root]})[0]||(s.rangeCount?s.getRangeAt(0):null)
    if(!r||r.collapsed)return
    // Native select-all, double click and keyboard selection may end
    // between elements. Use the nearest mapped text inside those edges.
    const edge=(node,offset,last)=>{
      if(node.nodeType===Node.TEXT_NODE) {
        const start=origins.get(node)
        if(start!==undefined)return [node,start+offset]
        return
      }
      if(node.getRootNode()!==root) return
      const child=node.childNodes[offset-(last?1:0)]
      if(!child)return
      const walker=document.createTreeWalker(child,NodeFilter.SHOW_TEXT,{
        acceptNode:t=>origins.has(t)?NodeFilter.FILTER_ACCEPT:NodeFilter.FILTER_SKIP
      })
      const text=origins.has(child)?child:last?walker.lastChild():walker.firstChild()
      if(text)return [text,origins.get(text)+(last?text.length:0)]
    }
    const [a,start]=edge(r.startContainer,r.startOffset,false)||[]
    const [b,end]=edge(r.endContainer,r.endOffset,true)||[]
    const row=a?.parentElement?.closest('article')
    if(!row||!b||!row.contains(b)||within&&within!==row) return
    const item=original||rows.get(row.dataset.key)?.item
    if(!item) return
    if(start>=end) return
    return {source:item.source,start,end,quote:item.text.slice(start,end)}
  }
  function ref(row,author=false) {
    if(!row) return
    if(author) return {source:row.item.authorSource??row.item.source}
    const part=selection(row.node)
    return part&&part.source===row.item.source ? part : {source:row.item.source}
  }
  function make(item) {
    const node=el('article')
    node.setAttribute('part','item')
    node.dataset.key=item.key
    node.setAttribute('role','listitem')
    node.tabIndex=-1
    const meta=el('header'), avatar=el('span','avatar'), name=el(references?'button':'span','name')
    const stamp=el('time'), actions=el('div','actions'), content=el('div','content')
    for(const [part,child] of Object.entries({meta,avatar,name,stamp,actions,content}))child.setAttribute('part',part)
    const row={node,avatar,name,stamp,content,raw:false,item}
    const source=button('Show source','source')
    row.setRaw=raw=>{
      row.raw=raw
      source.setAttribute('aria-pressed',String(row.raw))
      source.title=row.raw?'Show formatted message':'Show source'
      source.setAttribute('aria-label',source.title)
      paint(row)
    }
    source.onclick=()=>row.setRaw(!row.raw)
    actions.append(source)
    if(references) {
      const link=button('Connect or drag a reference','link')
      link.classList.add('link')
      referenceHandle(link,()=>ref(row),emit)
      referenceHandle(name,()=>ref(row,true),emit)
      actions.append(link)
      referenceTarget(node,(from,target)=>{
        const source=target===name?row.item.authorSource??row.item.source:row.item.source
        emit('roost-link',{from,to:{source}})
      })
    }
    meta.append(name,stamp,actions)
    const body=el('div','entry')
    body.append(meta,content)
    node.append(avatar,body)
    return row
  }
  function paint(row) {
    const {item,content}=row
    const body=()=>format(item.text,origins,highlight,row.raw)
    if(item.fold && !row.raw) {
      const details=el('details')
      const summary=el('summary')
      summary.append(icon('right'),el('span','',item.fold))
      details.append(summary)
      if(row.details?.open) details.open=true
      if(details.open) details.append(body())
      details.ontoggle=()=>{
        if(details.open&&details.childElementCount===1&&row.details===details) details.append(body())
      }
      row.details=details
      content.replaceChildren(details)
    } else {
      row.details=null
      content.replaceChildren(body())
    }
  }
  // Keep the actual selected text node alive during a plain streaming
  // reply. Any possible change in block or inline syntax goes to the parser.
  function extend(row,old) {
    const text=row.item.text
    if(format!==renderText||row.item.fold||old.fold||!text.startsWith(old.text))return false
    const body=row.content.firstChild
    const paragraph=row.raw?body:body.firstChild
    if(!row.raw&&(!paragraph||paragraph.tagName!=='P'||body.childNodes.length!==1||
       text.length>65536||/[\n\r*`]/.test(text)||/^\s*[#~]/.test(text)))return false
    const node=paragraph.firstChild
    if(!node||node.nextSibling||origins.get(node)!==0||node.data!==old.text)return false
    node.appendData(text.slice(old.text.length))
    return true
  }
  function validate(item) {
    if(typeof item?.key!=='string'||!item.key||typeof item.text!=='string'||item.source==null)
      throw TypeError('An item needs a key, source and text')
  }
  function put(item) {
    validate(item)
    let row=rows.get(item.key)
    const old=row?.item
    if(!row) {
      row=make(item)
      rows.set(item.key,row)
      stream.append(row.node)
    }
    row.item=item
    if(!old||old.author!==item.author||old.tone!==item.tone) {
      row.name.textContent=item.author||'Message'
      row.avatar.textContent=String.fromCodePoint((item.author||'·').codePointAt(0)).toUpperCase()
      row.node.dataset.tone=item.tone||''
      row.name.title=references?'Reference '+row.name.textContent:''
    }
    if(!old||old.at!==item.at) {
      const date=new Date(item.at)
      if(item.at!=null&&Number.isFinite(date.getTime())){
        row.stamp.dateTime=date.toISOString()
        row.stamp.textContent=time.format(date)
        row.stamp.title=date.toLocaleString()
      } else { row.stamp.textContent='';row.stamp.removeAttribute('datetime');row.stamp.title='' }
    }
    if(!old) paint(row)
    else if(old.fold!==item.fold||old.text!==item.text&&!extend(row,old)) {
      // A new fence or table may require rebuilding the body. Rebind an
      // existing selection only when its original source still matches.
      const picked=selection(row.node,old)
      paint(row)
      const range=picked&&locate(item.key,picked)?.range
      if(range) {
        const s=root.getSelection?.()||window.getSelection()
        s.removeAllRanges()
        s.addRange(range)
      }
    }
    return row.node
  }
  function remove(key) {
    const row=rows.get(key)
    rows.delete(key)
    row?.node.remove()
  }
  function replace(items) {
    const keys=new Set(items.map(x=>{validate(x);return x.key}))
    if(keys.size!==items.length) throw Error('Duplicate item keys')
    for(const key of rows.keys()) if(!keys.has(key)) remove(key)
    let cursor=stream.firstElementChild
    for(const item of items) {
      const node=put(item)
      if(node!==cursor&&(cursor||node.nextSibling)) stream.insertBefore(node,cursor)
      cursor=node.nextElementSibling
    }
  }
  function locate(key,reference={}, {allowSource=false}={}) {
    const row=rows.get(key)
    if(!row) return
    const {start,end,quote}=reference
    if(start==null) return {node:row.node}
    if(!Number.isInteger(start)||!Number.isInteger(end)||start<0||end<=start||
      end>row.item.text.length||quote!==row.item.text.slice(start,end)) return
    if(row.details&&!row.details.open) {
      if(!allowSource)return
      row.details.open=true
      if(row.details.childElementCount===1) row.details.append(format(row.item.text,origins,highlight,false))
    }
    const range=document.createRange()
    const walk=document.createTreeWalker(row.content,NodeFilter.SHOW_TEXT)
    let found=false
    for(let t=walk.nextNode();t;t=walk.nextNode()) {
      const i=origins.get(t)
      if(i===undefined) continue
      if(i<=start&&start<i+t.length){range.setStart(t,start-i);found=true}
      if(found&&i<end&&end<=i+t.length){range.setEnd(t,end-i);return {node:row.node,range}}
    }
    // A reference may include punctuation hidden by formatting. Only
    // change presentation when the embedding host explicitly asks.
    if(allowSource&&!row.raw) {
      row.setRaw(true)
      return locate(key,reference)
    }
  }
  return {ready,put,replace,remove,selection:()=>selection(),locate,
    get size(){return rows.size},
    element:key=>rows.get(key)?.node,
    destroy(){rows.clear();root.replaceChildren()}
  }
}
