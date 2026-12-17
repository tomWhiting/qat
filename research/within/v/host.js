'use strict'
const el = id => document.getElementById(id)
// Save the reader with its material. Empty the slot before taking the
// template so saving a reopened point never nests earlier copies.
const payload=el('piece').textContent
el('piece').textContent=''
const shell='<!doctype html>\n'+document.documentElement.outerHTML
const canvas = el('ink'), pen = canvas.getContext('2d',{alpha:false})
const slider = el('distance'), stops = Array.from(el('stops').children), edit = el('edit')
const reduced = matchMedia('(prefers-reduced-motion: reduce)')
const bytes = Uint8Array.from(atob('WASM_BYTES'), c=>c.charCodeAt(0))
const wasm = new WebAssembly.Instance(new WebAssembly.Module(bytes)).exports
const sample = `The tide has turned.
A light moves across the bay.
The last boat comes in.

I leave the gate unlatched.
The light stays on.
You said you would travel light.

Footsteps on the gravel.
You follow the light home.
I put the kettle on.`

// This host knows about words. The projection sees occurrences of opaque
// source IDs and sequences of measured glyphs. Equal strings start apart.
let places=[], trailing='', held=0, zoom=0, target=0, tween, pending=0, joining=false
let name='Within', changes=[], dirty=false, density=1, notice='', selection, composing=false
const pins=new Map()
let linkFrom
const at = () => places[held]
const related = () => places.filter(p=>p.source===at().source)
const segmenter = new Intl.Segmenter(undefined,{granularity:'grapheme'})
const split = text => Array.from(segmenter.segment(text),p=>p.segment)
const pad = document.createElement('canvas')
pad.width=256
pad.height=128
const type=pad.getContext('2d',{willReadFrequently:true})
type.font='64px Georgia, serif'
const space=type.measureText(' ').width/64
const atlas=new Map()
function glyph(letter) {
  if (atlas.has(letter)) return atlas.get(letter)
  type.clearRect(0,0,256,128)
  type.fillText(letter,16,84)
  const pixels=type.getImageData(0,0,256,128).data
  const dst=new Uint8Array(wasm.memory.buffer,wasm.mask(),256*128)
  for(let i=0;i<dst.length;i++) dst[i]=pixels[4*i+3]
  const id=wasm.glyph(64,16,64,Math.max(3,type.measureText(letter).width))
  atlas.set(letter,id)
  return id
}
function rebuild(fresh=false) {
  if (atlas.size>512) fresh=true
  if(fresh) atlas.clear()
  wasm.reset(fresh)
  const ids=new Map()
  for(const p of places) {
    if(!ids.has(p.source)) ids.set(p.source,ids.size)
    wasm.place(p.row,p.group,ids.get(p.source),p.gap)
    if(p.source.print!==p.source.text){
      p.source.print=p.source.text
      p.source.letters=split(p.source.text)
    }
    p.letters=p.source.letters
    const blank=!p.source.text.trim()
    for(const ch of p.letters.length ? p.letters : ['·']) wasm.letter(glyph(blank?'·':ch))
  }
}
function load(value,filename,example=false) {
  if(value.length>2048 || value.includes('\0')) return tell('Use a short passage of plain text.')
  const rows=value.replace(/\r\n?/g,'\n').split('\n')
  const result=[]
  let prefix='',row=0,group=0
  for(const line of rows) {
    const start=result.length
    let offset=0
    for(const part of line.matchAll(/[\p{L}\p{N}\p{M}_]+(?:['’\-][\p{L}\p{N}\p{M}_]+)*|[^\s\p{L}\p{N}\p{M}_]+/gu)) {
      const gap=line.slice(offset,part.index)
      prefix+=gap
      result.push({row,group,prefix,gap:gap.replaceAll('\t','    ').length*space,source:{text:part[0]}})
      prefix=''
      offset=part.index+part[0].length
    }
    prefix+=line.slice(offset)+'\n'
    if(result.length===start) {
      if(row) group=result.at(-1).group+1
      continue
    }
    row++
    if(row>12 || line.length>64) return tell('Use up to 12 nonempty lines of 64 characters each.')
  }
  if(!result.length) return tell('Choose a passage containing words.')
  if(dirty && !confirm('Replace your edited passage?')) return
  edit.blur()
  pins.clear()
  selection=null
  name=filename
  places=result
  trailing=prefix.slice(0,-1)
  held=0
  joining=dirty=false
  changes=[]
  if(example) {
    const lights=places.filter(p=>p.source.text==='light')
    lights[0].source=lights[3].source=lights[1].source
    held=places.indexOf(lights[1])
  }
  document.title=name+' · Within V'
  rebuild(true)
  go(example?0:2,true)
}
function text() {return places.map(p=>p.prefix+p.source.text).join('')+trailing}
// An edit changes either one value or one reference. The inverse only
// needs the previous value of that field, even for a widely shared source.
function remember(reverse,range=currentSelection()){
  changes.push({reverse,held,range})
  if(changes.length>64) changes.shift()
  dirty=true
}
function tell(message) { notice=message; el('hint').textContent=message; return false }
function info(){
  const uses=related().length
  const word=at().source.text
  const use=uses===1?'1 place':uses+' places'
  const active=Math.round(zoom)
  const hint=[
    'Click the point or drag it to the right',
    'Choose a line or keep moving closer',
    '“'+(word.length<18?word:word.slice(0,17)+'…')+'” · '+use+' · Click a word to follow it',
    use+' · Type to edit · Click a line to compare · Esc to return',
  ][active]
  const message=notice || (joining?'Choose matching text on another line · Esc cancels':hint)
  if(el('hint').textContent!==message) el('hint').textContent=message
  slider.value=zoom*1000
  slider.setAttribute('aria-valuetext',stops[active].textContent)
  stops.forEach((button,i)=>button.setAttribute('aria-current',i===active))
  el('split').disabled=uses<2 || zoom!==2 || joining
  el('split').title='Make the selected use on line '+(1+at().row)+' independent'
  el('undo').disabled=!changes.length
  el('link').disabled=zoom<2
  el('link').textContent=joining?'Cancel':'Link…'
}
// Native ranges use UTF-16, while the drawing uses grapheme boundaries.
function which(pos) {
  let col=0,offset=0
  for(const ch of at().letters) {
    if(offset>=pos) break
    offset+=ch.length
    col++
  }
  return col
}
function render(){
  const w=canvas.clientWidth,h=canvas.clientHeight
  density=Math.min(2.5,Math.max(1.5,devicePixelRatio),2600/w,1800/h)
  const width=Math.max(1,Math.round(w*density)),height=Math.max(1,Math.round(h*density))
  if(canvas.width!==width||canvas.height!==height){canvas.width=width;canvas.height=height}
  for(const [row,p] of pins) wasm.inspect(row,p.value)
  const range=currentSelection()
  const start=range?which(range.a):0, finish=range?which(range.b):0
  const ptr=wasm.draw(width,height,density,zoom,held,start,finish)
  const rgba=new Uint8ClampedArray(wasm.memory.buffer,ptr,width*height*4)
  pen.putImageData(new ImageData(rgba,width,height),0,0)
  if(zoom===3 && document.activeElement===edit) {
    const x=wasm.edge(held,start)
    const end=wasm.edge(held,finish)
    const y=wasm.middle(held),size=wasm.size(held)
    pen.globalCompositeOperation='screen'
    pen.fillStyle=x===end?'#8ecbf5':'#123755'
    pen.fillRect(Math.round(x),y-size*0.55,Math.max(density,end-x),size*1.1)
    pen.globalCompositeOperation='source-over'
    edit.style.left=x/density+'px'
    edit.style.top=(y-size*0.5)/density+'px'
  }
  canvas.style.cursor=zoom===3?'text':'zoom-in'
  info()
}
function editSource(all=true){
  edit.value=at().source.text
  edit.setAttribute('aria-label','Edit source in '+related().length+' places')
  edit.focus({preventScroll:true})
  if(all) edit.select()
  else if(selection && selection.i===held) edit.setSelectionRange(selection.a,selection.b,selection.dir)
  else edit.setSelectionRange(edit.value.length,edit.value.length)
}
// Opening context is local. It changes no source, camera or edit focus.
function compare(row) {
  const old=pins.get(row)
  pins.set(row,{from:old?.value??0,value:old?.value??0,to:old?.to?0:1,start:performance.now()})
  invalidate()
}
function view(now){
  pending=0
  for(const [row,p] of pins){
    const t=reduced.matches?1:Math.min(1,Math.max(0,(now-p.start)/220))
    p.value=p.from+(p.to-p.from)*t*t*(3-2*t)
    if(t<1) invalidate()
    else if(!p.to){wasm.inspect(row,0);pins.delete(row)}
  }
  if(tween){
    const t=Math.min(1,Math.max(0,(now-tween.start)/tween.ms))
    zoom=tween.from+(target-tween.from)*t*t*(3-2*t)
    if(t===1){
      zoom=target
      tween=null
      if(zoom===3 && !editing()) editSource(!selection || selection.i!==held)
    }else invalidate()
  }
  render()
}
function invalidate(){pending ||= requestAnimationFrame(view)}
function go(value,direct=false){
  notice=''
  target=Math.min(3,Math.max(0,value))
  if(target!==3 && document.activeElement===edit) edit.blur()
  if(target!==2) joining=false
  if(!direct && !reduced.matches && zoom!==target) {
    tween={from:zoom,start:performance.now(),ms:Math.min(700,Math.max(150,Math.abs(zoom-target)*430))}
  }else{
    tween=null
    zoom=target
    if(zoom===3 && document.activeElement!==edit) editSource(!selection || selection.i!==held)
  }
  invalidate()
}
function select(i){
  if(held===i) return
  edit.blur()
  selection=selection && at().source===places[i].source ? {...selection,i} : null
  held=i
}
function advance(){go(Math.floor(target)+1)}
function retreat(){go(Math.ceil(target)-1)}
slider.oninput=()=>go(slider.value/1000,true)
stops.forEach((button,i)=>button.onclick=()=>go(i))
new ResizeObserver(invalidate).observe(canvas)
function currentSelection(){
  return editing()?{i:held,a:edit.selectionStart,b:edit.selectionEnd,dir:edit.selectionDirection}:selection
}
function snapshot(){
  const sources=Array.from(new Set(places.map(p=>p.source)))
  const data={
    name,held,trailing,selection:currentSelection(),
    compare:Array.from(pins).filter(([,p])=>p.to).map(([i])=>i),
    values:sources.map(s=>s.text),
    occurrences:places.map(p=>[p.row,p.group,p.prefix,sources.indexOf(p.source)])
  }
  const encoded=new TextEncoder().encode(JSON.stringify(data))
  let binary=''
  for(const byte of encoded) binary+=String.fromCharCode(byte)
  const slot=el('piece').cloneNode(false)
  slot.textContent=btoa(binary)
  return shell.replace(el('piece').outerHTML,()=>slot.outerHTML)
}
function reopen(){
  const data=JSON.parse(new TextDecoder().decode(Uint8Array.from(atob(payload),c=>c.charCodeAt(0))))
  const sources=data.values.map(text=>({text}))
  places=data.occurrences.map(([row,group,prefix,id])=>({
    row,group,prefix,source:sources[id],gap:prefix.split('\n').at(-1).replaceAll('\t','    ').length*space
  }))
  held=data.held
  trailing=data.trailing
  selection=data.selection
  name=data.name
  for(const row of data.compare) pins.set(row,{value:1,from:1,to:1,start:0})
  document.title=name+' · Within V'
  rebuild(true)
  go(0,true)
}
if(payload) reopen()
else load(sample,'The tide',true)

// Follow an occurrence back out. Picking the same ink at the centre must
// never change the place you came from to the first use of that ink.
function point(e) {
  const r=canvas.getBoundingClientRect()
  const x=(e.clientX-r.left)*canvas.width/r.width, y=(e.clientY-r.top)*canvas.height/r.height
  const i=wasm.pick(x,y), p=places[i], radius=Math.max(10*density,wasm.size(i)*0.7)
  const dx=Math.max(0,wasm.edge(i,0)-x,x-wasm.edge(i,p.letters.length||1))
  const dy=Math.abs(wasm.middle(i)-y)
  return {x,i,over:dx<=radius && dy<=radius}
}
function offset(x) {
  let pos=0
  for(let j=0;j<at().letters.length;j++) {
    if(x<(wasm.edge(held,j)+wasm.edge(held,j+1))/2) break
    pos+=at().letters[j].length
  }
  return pos
}
let drag, pull
canvas.onpointerdown=e=>{
  if(e.button!==0 || composing) return
  e.preventDefault()
  const {i,x,over}=point(e)
  if(zoom<3 && !joining) {
    canvas.setPointerCapture(e.pointerId)
    pull={x:e.clientX,z:zoom,i,over,moved:false}
    return
  }
  if(zoom===3 && over && places[i].source===at().source) {
    canvas.setPointerCapture(e.pointerId)
    if(!editing()) editSource(false)
    drag=offset(x)
    edit.setSelectionRange(drag,drag)
    invalidate()
    return
  }
  if(zoom===3 && over && !related().some(p=>p.row===places[i].row)) {
    compare(places[i].row)
    return
  }
  canvas.focus({preventScroll:true})
  if(joining) {
    if(over) connect(i)
    return
  }
  if(zoom===3) {
    // Both wings lead back to the occurrence on their line.
    const row=places[i].row
    const anchor=places.findIndex(p=>p.row===row && p.source===at().source)
    if(over && anchor>=0) select(anchor)
    go(2)
  }
}
canvas.onpointerup=e=>{
  if(!pull || !canvas.hasPointerCapture(e.pointerId)) return
  const {moved,i,over}=pull
  pull=null
  if(moved) return
  canvas.focus({preventScroll:true})
  if(zoom<0.8){advance();return}
  if(zoom<1.8) {
    if(over) {
      const item=places.findIndex(p=>p.row===places[i].row && p.source===at().source)
      select(item<0?i:item)
    }
    go(2)
  }else if(zoom<=2) {
    if(over) select(i)
    go(3)
  }else go(3)
}
canvas.onpointermove=e=>{
  if(pull && canvas.hasPointerCapture(e.pointerId)) {
    const dx=e.clientX-pull.x
    if(pull.moved || Math.abs(dx)>4) {
      pull.moved=true
      go(pull.z+dx/(canvas.clientWidth*0.14),true)
    }
    return
  }
  if(drag==null && zoom!==3 && zoom!==2) return
  const {x,i,over}=point(e)
  if(drag!=null && canvas.hasPointerCapture(e.pointerId)){
    const to=offset(x)
    edit.setSelectionRange(Math.min(drag,to),Math.max(drag,to),to<drag?'backward':'forward')
    invalidate()
  }else if(zoom===3) canvas.style.cursor=!over?'zoom-out':places[i].source===at().source?'text':'pointer'
  else if(zoom===2) canvas.style.cursor=over?'pointer':'zoom-in'
}
canvas.onlostpointercapture=()=>{drag=null;pull=null}
canvas.ondblclick=e=>{
  if(zoom===3 && editing() && places[point(e).i].source===at().source) edit.select()
}
canvas.onwheel=e=>{
  if(e.ctrlKey || e.metaKey || composing) return
  e.preventDefault()
  if(!tween && ((zoom===3 && e.deltaY>=0)||(zoom===0 && e.deltaY<=0))) return
  go(zoom+e.deltaY*(e.deltaMode ? 0.085 : 0.003),true)
}
function editing(){return document.activeElement===edit}
function cycle(step,rows){
  const line=at().row
  const count=places.at(-1).row+1
  const row=(line+step+count)%count
  const same=places.findIndex(p=>p.row===row && p.source===at().source)
  const j=rows ? (same>=0?same:places.findIndex(p=>p.row===row)) : (held+step+places.length)%places.length
  select(j)
  if(zoom>2) go(2)
  notice=''
  invalidate()
}
document.onkeydown=e=>{
  if(e.isComposing || composing) return
  const cmd=e.metaKey||e.ctrlKey
  const key=e.key
  if(cmd && key==='s') el('save').click()
  else if(cmd && key==='o') el('open').click()
  else if(cmd && key==='z') undo()
  else if(key==='Escape'){
    if(joining){select(linkFrom);joining=false;notice='';invalidate()}
    else retreat()
  }
  else if(key==='Enter' && e.target.tagName!=='BUTTON') {
    if(zoom===3) go(2)
    else if(joining) connect(held)
    else advance()
  }
  else if(editing() || cmd || e.target===slider || e.target.tagName==='BUTTON') return
  else if(key==='+' || key==='=') advance()
  else if(key==='-') retreat()
  else if(key==='ArrowDown' || key==='ArrowUp') cycle(key==='ArrowDown'?1:-1,true)
  else if(key==='ArrowRight' || key==='ArrowLeft') cycle(key==='ArrowRight'?1:-1,false)
  else return
  e.preventDefault()
}
edit.onblur=()=>{
  selection={i:held,a:edit.selectionStart,b:edit.selectionEnd,dir:edit.selectionDirection}
  invalidate()
}
edit.onfocus=edit.onselect=edit.onkeyup=()=>invalidate()
let before
edit.onbeforeinput=()=>{if(!composing) before=currentSelection()}
edit.oncompositionstart=()=>{before=currentSelection();composing=true}
edit.oncompositionend=()=>{composing=false;commitEdit()}
edit.oninput=()=>{if(!composing) commitEdit()}
function commitEdit(){
  const word=edit.value, source=at().source, old=source.text
  if(word===old) return
  remember(()=>{source.text=old},before)
  before=null
  source.text=word
  rebuild()
  notice=''
  invalidate()
}
function undo(){
  const last=changes.pop()
  if(!last) return
  edit.blur()
  last.reverse()
  held=last.held
  selection=last.range
  joining=false
  notice=''
  rebuild()
  if(zoom===3) editSource(false)
  invalidate()
}
el('undo').onclick=undo
el('link').onclick=()=>{
  if(zoom>2) go(2)
  canvas.focus({preventScroll:true})
  if(joining) select(linkFrom)
  else linkFrom=held
  joining=!joining
  notice=''
  invalidate()
}
function assign(place,source) {
  const previous=place.source
  remember(()=>{place.source=previous})
  place.source=source
  rebuild()
}
function connect(i){
  select(linkFrom)
  const other=places[i].source
  if(other===at().source) return tell('Already connected · Esc cancels')
  if(other.text!==at().source.text) return tell('Choose matching text · Esc cancels')
  if(related().some(p=>p.row===places[i].row)) return tell('Choose a different line · Esc cancels')
  const group=places.filter(p=>p.source===other)
  if(group.length>1 && related().length>1) return tell('Separate that use first · Esc cancels')
  if(group.some(p=>p.row===at().row)) return tell('Choose a different line · Esc cancels')
  if(group.length>1) assign(at(),other)
  else assign(places[i],at().source)
  joining=false
  notice=''
  invalidate()
}
el('split').onclick=()=>{
  if(related().length<2 || zoom!==2) return
  assign(at(),{text:at().source.text})
  go(2)
}
async function openFile(file){
  if(!file) return
  try {
    if(file.size>65536) throw Error()
    const value=new TextDecoder('utf-8',{fatal:true}).decode(await file.arrayBuffer())
    load(value,file.name)
  }catch { tell('Choose a small UTF-8 file.') }
}
el('open').onclick=()=>el('file').click()
el('file').onchange=e=>{openFile(e.target.files[0]);e.target.value=''}
document.ondragover=e=>{if(e.dataTransfer.types.includes('Files'))e.preventDefault()}
document.ondrop=e=>{
  if(e.dataTransfer.files.length){e.preventDefault();openFile(e.dataTransfer.files[0])}
}
document.onpaste=e=>{
  if(editing()) {
    const clip=e.clipboardData.getData('text/plain')
    if(/[\r\n]/.test(clip)||clip.length+edit.value.length-(edit.selectionEnd-edit.selectionStart)>64){
      e.preventDefault()
      tell('Use a single line up to 64 characters. Paste a passage at the point.')
    }
    return
  }
  e.preventDefault()
  load(e.clipboardData.getData('text/plain'),'Passage')
}
function download(file,data,type='text/plain'){
  const a=document.createElement('a')
  a.href=URL.createObjectURL(new Blob([data],{type:type+';charset=utf-8'}))
  a.download=file
  a.click()
  setTimeout(()=>URL.revokeObjectURL(a.href),3000)
}
el('save').onclick=()=>download(name+'.within.html',snapshot(),'text/html')
el('plain').onclick=()=>download(name.endsWith('.txt')?name:name+'.txt',text())
window.onbeforeunload=e=>{if(dirty){e.preventDefault();e.returnValue=true}}
