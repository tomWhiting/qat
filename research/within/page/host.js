'use strict'
const $=id=>document.getElementById(id)
const doc=$('edit'),canvas=$('ink'),pen=canvas.getContext('2d',{alpha:false})
const viewport=$('scroll'),slider=$('zoom'),find=$('find')
const bytes=data=>Uint8Array.from(atob(data),c=>c.charCodeAt(0))
const wasm=new WebAssembly.Instance(new WebAssembly.Module(bytes('WASM_BYTES'))).exports
const sample=new TextDecoder().decode(bytes('DOCUMENT_BYTES'))
const reduced=matchMedia('(prefers-reduced-motion: reduce)')
const clusters=new Intl.Segmenter(undefined,{granularity:'grapheme'})
const atlas=new Map()
const pad=document.createElement('canvas')
pad.width=256
pad.height=128
const type=pad.getContext('2d',{willReadFrequently:true})
type.font='64px system-ui, sans-serif'
const space=type.measureText(' ').width/64
function glyph(ch){
  if(ch==='\n')return -1
  if(ch===' ')return -2
  if(ch==='\t')return -3
  if(atlas.has(ch))return atlas.get(ch)
  type.clearRect(0,0,256,128)
  type.fillText(ch,16,86)
  const data=type.getImageData(0,0,256,128).data
  const a=new Uint8Array(wasm.memory.buffer,wasm.mask(),256*128)
  for(let i=0;i<a.length;i++)a[i]=data[i*4+3]
  const id=wasm.glyph(Math.max(2,type.measureText(ch).width))
  atlas.set(ch,id)
  return id
}

let text='',original='',filename='',eol='\n',bom=false
let z=2,pending=0,motion=null,drag=null,preferred=null,composing=false
let w,h,density,font,pitch,extent,wordCount=0
let hits=[],current=-1,from=0
const undo=[],redo=[]
const editing=()=>document.activeElement===doc
const caret=()=>doc.selectionDirection==='backward'?doc.selectionStart:doc.selectionEnd
const anchor=()=>doc.selectionDirection==='backward'?doc.selectionEnd:doc.selectionStart
const range=()=>[doc.selectionStart,doc.selectionEnd,doc.selectionDirection]
const focusPage=()=>doc.focus({preventScroll:true})
const maxScroll=()=>Math.max(0,extent-h)
const clampTop=top=>Math.min(maxScroll(),Math.max(0,top))
function layout(){
  w=viewport.clientWidth
  h=viewport.clientHeight
  font=w<540?17:19
  pitch=Math.round(font*1.61)
  density=Math.min(2.5,Math.max(1.5,devicePixelRatio),3000/Math.max(1,w),2000/Math.max(1,h))
  const width=Math.max(1,Math.round(w*density)),height=Math.max(1,Math.round(h*density))
  if(canvas.width!==width)canvas.width=width
  if(canvas.height!==height)canvas.height=height
  canvas.style.width=w+'px'
  canvas.style.height=h+'px'
  if(gpu){
    gpu.layer.style.width=canvas.style.width
    gpu.layer.style.height=canvas.style.height
  }
  reflow()
}
function reflow(){
  extent=wasm.wrap(text.length,w,font,space*font)
  $('paper').style.height=Math.max(0,extent-h)+'px'
  invalidate()
}
function index(at,after,shift){
  const clear=atlas.size>640
  if(clear)atlas.clear()
  // A textarea normalises newlines to LF. Segment to both hard breaks,
  // including neighbours that can join the insertion into one grapheme.
  const partial=at!==undefined && !clear
  const start=partial && at ? text.lastIndexOf('\n',at-1)+1 : 0
  const boundary=partial ? text.indexOf('\n',after) : -1
  const end=boundary<0 ? text.length : boundary
  const replace=start!==0 || end!==text.length
  if(!replace)wasm.reset(clear)
  let count=0
  for(const {segment,index} of clusters.segment(text.slice(start,end))){
    wasm.unit(start+index,glyph(segment))
    count++
  }
  if(replace)wasm.splice(start,end-shift,shift,count)
  wordCount=text.match(/\S+/gu)?.length||0
  reflow()
  scan()
}
function reveal(at=caret()){
  const y=pitch*(1+wasm.row(at))
  const margin=Math.min(pitch,Math.max(0,(h-pitch)/2))
  if(y<viewport.scrollTop+margin)viewport.scrollTop=clampTop(y-margin)
  else if(y+pitch>viewport.scrollTop+h-margin)viewport.scrollTop=clampTop(y+pitch-h+margin)
}
function move(at,extend=false,follow=true){
  const fixed=extend?anchor():at
  doc.setSelectionRange(Math.min(fixed,at),Math.max(fixed,at),fixed>at?'backward':'forward')
  if(follow)reveal(at)
  invalidate()
}
function status(){
  const at=caret(),n=doc.selectionEnd-doc.selectionStart
  const prefix=text.slice(0,at)
  $('where').textContent='Ln '+(prefix.split('\n').length)+'   Col '+(at-prefix.lastIndexOf('\n'))
  $('count').textContent=wordCount+' words'+(n?' · '+n+' selected':'')
  $('mode').textContent=z===2?(editing()?'Editing':'Page'):z<0.5?'Point':'Click a line to edit'
  $('change').textContent=text===original?'':'•'
  $('undo').disabled=!undo.length
  $('redo').disabled=!redo.length
  $('matches').textContent=find.value?(current<0?hits.length+' found':(current+1)+' / '+hits.length):''
  $('prev').disabled=$('next').disabled=!hits.length
  slider.value=Math.round(z*1000)
  canvas.style.cursor=z<2?'zoom-in':'text'
}
let gpu=null
function present(rgba,x,y,width,height){
  if(gpu){
    try {gpu.send(rgba,x,y,width,height);return}
    catch(error){gpu.stop(error);return}
  }
  pen.putImageData(new ImageData(rgba,canvas.width,canvas.height),0,0,x,y,width,height)
}
canvas.oncontextrestored=()=>{wasm.invalidate_surface();invalidate()}
function paint(){
  const ptr=wasm.draw(canvas.width,canvas.height,density,viewport.scrollTop,z,
    doc.selectionStart,doc.selectionEnd,caret(),editing())
  const x=wasm.damage(0),y=wasm.damage(1),width=wasm.damage(2)-x,height=wasm.damage(3)-y
  if(width && height){
    const rgba=new Uint8ClampedArray(wasm.memory.buffer,ptr,canvas.width*canvas.height*4)
    present(rgba,x,y,width,height)
  }
  doc.style.left=Math.max(0,Math.min(w-3,(w-Math.min(w-2*font,font*39))/2+wasm.column(caret())))+'px'
  doc.style.top=Math.max(0,Math.min(h-font,(wasm.row(caret())+1)*pitch-viewport.scrollTop))+'px'
  status()
}
let followInput=false,paintedStart=-1,paintedEnd=-1,paintedCaret=-1
function frame(t){
  pending=0
  if(followInput && editing())reveal()
  followInput=false
  paintedStart=doc.selectionStart
  paintedEnd=doc.selectionEnd
  paintedCaret=caret()
  if(motion){
    const v=Math.max(0,Math.min(1,(t-motion.start)/motion.duration))
    const part=v*v*(3-2*v)
    z=motion.from+(motion.to-motion.from)*part
    if(motion.scroll)viewport.scrollTop=motion.scroll.start+(motion.scroll.desired-motion.scroll.start)*part
    if(v===1){z=motion.to;motion=null}
    else invalidate()
  }
  if(drag && drag.speed){
    const old=viewport.scrollTop
    viewport.scrollTop=clampTop(old+drag.speed)
    if(old!==viewport.scrollTop){
      const at=wasm.vertical(Math.max(0,Math.floor((viewport.scrollTop+drag.y)/pitch)-1),drag.x)
      move(at,true,false)
      invalidate()
    }
  }
  paint()
}
function invalidate(){pending ||=requestAnimationFrame(frame)}
function distance(to,immediate=false){
  to=Math.max(0,Math.min(2,to))
  motion=null
  if(to!==2 && editing())doc.blur()
  if(to===2 && !find.matches(':focus'))focusPage()
  if(!immediate && !reduced.matches && z!==to){
    motion={from:z,to,start:performance.now(),duration:Math.abs(to-z)*210}
  }else z=to
  invalidate()
}
function load(value,name,hasBom=false){
  if(value.length>65536 || value.includes('\0'))return alert('Choose up to 65,536 characters of plain text.')
  if(text!==original && !confirm('Discard the unsaved edits?'))return
  eol=value.includes('\r\n') && !/([^\r]|^)\n|\r(?!\n)/.test(value)?'\r\n':'\n'
  bom=hasBom
  filename=name
  $('name').textContent=name
  document.title=name+' · Within'
  doc.value=value
  text=original=doc.value
  undo.length=redo.length=0
  find.value=''
  preferred=null
  index()
  viewport.scrollTop=0
  doc.setSelectionRange(0,0)
  distance(2,true)
  focusPage()
}

// Keep immutable before and after ranges and only the changed span for undo.
// The hidden textarea owns actual editing, IME, the clipboard and key repeat.
let before
function record(){
  const next=doc.value
  if(next===text)return
  if(next.length>65536){
    doc.value=text
    doc.setSelectionRange(...(before||[text.length,text.length]))
    alert('This study holds up to 65,536 characters.')
    return
  }
  let a=0,b=text.length,c=next.length
  while(a<b && a<c && text[a]===next[a])a++
  while(b>a && c>a && text[b-1]===next[c-1]){b--;c--}
  undo.push({a,old:text.slice(a,b),next:next.slice(a,c),before:before||[a,b],after:range()})
  if(undo.length>256)undo.shift()
  redo.length=0
  text=next
  preferred=null
  index(a,c,c-b)
  reveal()
}
function history(back){
  const change=(back?undo:redo).pop()
  if(!change)return
  const {a,old,next}=change
  const remove=back?next:old,insert=back?old:next
  text=text.slice(0,a)+insert+text.slice(a+remove.length)
  doc.value=text
  doc.setSelectionRange(...(back?change.before:change.after))
  ;(back?redo:undo).push(change)
  preferred=null
  index(a,a+insert.length,insert.length-remove.length)
  distance(2,true)
  reveal()
  focusPage()
}
doc.onbeforeinput=e=>{
  if(e.inputType==='historyUndo'||e.inputType==='historyRedo'){
    e.preventDefault()
    history(e.inputType==='historyUndo')
  }else if(!composing)before=range()
}
doc.oncompositionstart=()=>{before=range();composing=true}
doc.oncompositionend=()=>{composing=false;record()}
doc.oninput=()=>{
  if(z!==2||motion)distance(2,true)
  if(!composing){record();before=range()}
}
doc.onfocus=doc.onblur=doc.onselect=()=>invalidate()
doc.onkeyup=()=>{
  if(editing() && (paintedStart!==doc.selectionStart || paintedEnd!==doc.selectionEnd || paintedCaret!==caret())){
    followInput=true
    invalidate()
  }
}
doc.onkeydown=e=>{
  if(e.isComposing)return
  const cmd=e.ctrlKey||e.metaKey
  const key=e.key
  if(cmd && e.key.toLowerCase()==='a'){
    e.preventDefault()
    doc.select()
    invalidate()
  }else if(['ArrowDown','ArrowUp','PageDown','PageUp'].includes(key) && !cmd && !e.altKey){
    e.preventDefault()
    preferred??=wasm.column(caret())
    const rows=key.startsWith('Page')?Math.max(1,Math.floor(h/pitch)-1):1
    const line=wasm.row(caret())+(key.endsWith('Down')?rows:-rows)
    move(line<0?0:wasm.vertical(line,preferred),e.shiftKey)
  }else if(key==='Home'||key==='End'||(e.metaKey && ['ArrowLeft','ArrowRight'].includes(key))){
    e.preventDefault()
    const left=key==='Home'||key==='ArrowLeft'
    const at=cmd&&!key.startsWith('Arrow')?(left?0:text.length):wasm.vertical(wasm.row(caret()),left?0:1e7)
    preferred=null
    move(at,e.shiftKey)
  }else{
    preferred=null
    followInput=true
    invalidate()
  }
}

function scan(){
  hits=[]
  current=-1
  const query=find.value
  if(query){
    for(let i=text.indexOf(query);i!==-1;i=text.indexOf(query,i+query.length))hits.push(i)
  }
  wasm.clear_hits()
  for(const at of hits)wasm.highlight(at,at+query.length)
  invalidate()
}
function seek(step){
  if(!hits.length)return
  if(current<0){
    current=hits.findIndex(at=>at>=from)
    if(current<0)current=0
    if(step<0)current--
  }else current+=step
  current=(current+hits.length)%hits.length
  const at=hits[current]
  doc.setSelectionRange(at,at+find.value.length)
  reveal(at)
  invalidate()
}
find.onfocus=()=>{from=doc.selectionStart}
find.oninput=()=>{scan();seek(1)}
find.onkeydown=e=>{
  if(e.key==='Enter'){e.preventDefault();seek(e.shiftKey?-1:1)}
  if(e.key==='Escape'){e.preventDefault();distance(2,true);focusPage();reveal()}
}
$('prev').onclick=()=>seek(-1)
$('next').onclick=()=>seek(1)
$('undo').onclick=()=>history(true)
$('redo').onclick=()=>history(false)
$('new').onclick=()=>load('','Untitled.txt')
$('open').onclick=()=>$('file').click()
async function openFile(file){
  if(!file)return
  if(file.size>262144)return alert('Choose a smaller text file.')
  let value
  try{value=new TextDecoder('utf-8',{fatal:true}).decode(await file.arrayBuffer())}
  catch{return alert('Choose a UTF-8 text file.')}
  const head=new Uint8Array(await file.slice(0,3).arrayBuffer())
  load(value,file.name,head[0]===239&&head[1]===187&&head[2]===191)
}
document.ondragover=e=>{if(e.dataTransfer.types.includes('Files'))e.preventDefault()}
document.ondrop=e=>{
  if(e.dataTransfer.files.length){e.preventDefault();openFile(e.dataTransfer.files[0])}
}
$('file').onchange=e=>{openFile(e.target.files[0]);e.target.value=''}
$('save').onclick=()=>{
  const a=document.createElement('a')
  a.download=filename
  a.href=URL.createObjectURL(new Blob([(bom?'\uFEFF':'')+text.replaceAll('\n',eol)],{type:'text/plain;charset=utf-8'}))
  a.click()
  setTimeout(()=>URL.revokeObjectURL(a.href),3000)
}
window.onbeforeunload=e=>{if(text!==original){e.preventDefault();e.returnValue=true}}
document.onkeydown=e=>{
  if(e.isComposing)return
  if(e.metaKey||e.ctrlKey){
    const k=e.key.toLowerCase()
    if(k==='f'){
      e.preventDefault()
      const chosen=text.slice(doc.selectionStart,doc.selectionEnd)
      find.focus()
      if(chosen && !chosen.includes('\n')){
        from=doc.selectionStart
        find.value=chosen
        scan()
        seek(1)
      }
      find.select()
    }
    if(k==='s'){e.preventDefault();$('save').click()}
    if(k==='o'){e.preventDefault();$('open').click()}
    if(k==='z' && !find.matches(':focus')){e.preventDefault();history(!e.shiftKey)}
    if(k==='y' && e.ctrlKey && !find.matches(':focus')){e.preventDefault();history(false)}
  }else if((e.key==='Enter'||e.key==='Escape') && z!==2 && !e.defaultPrevented){
    e.preventDefault();distance(2);reveal()
  }
}
viewport.onscroll=invalidate
canvas.onwheel=e=>{
  if(e.ctrlKey||e.metaKey)return
  e.preventDefault()
  const delta=e.deltaY*(e.deltaMode?pitch:1)
  if(e.altKey || z!==2)distance(z-delta*0.003,true)
  else viewport.scrollTop+=delta
}
slider.oninput=()=>distance(slider.value/1000,true)
$('point').onclick=()=>distance(0)
$('page').onclick=()=>distance(2)
const pick=(x,y)=>wasm.pick(x,y,w,h,viewport.scrollTop,z)
function hit(e){
  const box=canvas.getBoundingClientRect()
  return {x:e.clientX-box.left,y:e.clientY-box.top}
}
canvas.onpointerdown=e=>{
  if(e.button!==0||composing)return
  e.preventDefault()
  preferred=null
  const {x,y}=hit(e)
  if(z<0.4){focusPage();distance(2);return}
  const at=pick(x,y)
  focusPage()
  if(z!==2){
    const row=wasm.row(at)
    const match=hits.find(i=>wasm.row(i)===row)
    if(match!=null){
      current=hits.indexOf(match)
      doc.setSelectionRange(match,match+find.value.length)
    }else doc.setSelectionRange(at,at)
    const desired=clampTop((row+1.5)*pitch-y)
    const start=viewport.scrollTop
    distance(2)
    if(motion)motion.scroll={start,desired}
    else viewport.scrollTop=desired
    return
  }
  move(at,e.shiftKey,false)
  drag={speed:0}
  canvas.setPointerCapture(e.pointerId)
}
const words=new Intl.Segmenter(undefined,{granularity:'word'})
canvas.onclick=e=>{
  // Pointer events have no click count. The following click carries it.
  if(z!==2 || e.detail<2)return
  const {x,y}=hit(e)
  const at=pick(x,y)
  if(e.detail>=3){
    const start=at?text.lastIndexOf('\n',at-1)+1:0
    const end=text.indexOf('\n',at)
    doc.setSelectionRange(start,end<0?text.length:end)
  }else{
    const segments=words.segment(text)
    const here=segments.containing(at)
    const part=here?.isWordLike?here:segments.containing(at-1)||here
    if(part)doc.setSelectionRange(part.index,part.index+part.segment.length)
  }
  invalidate()
}
canvas.onpointermove=e=>{
  if(!drag||!canvas.hasPointerCapture(e.pointerId))return
  const {x,y}=hit(e)
  drag={x:x-(w-Math.min(w-2*font,font*39))/2,y:Math.min(h-1,Math.max(0,y)),speed:y<0?-pitch:y>h?pitch:0}
  move(pick(x,y),true,false)
}
canvas.onlostpointercapture=()=>{drag=null}
new ResizeObserver(()=>{layout();reveal()}).observe(viewport)
layout()
load(sample,'The night ferry.txt')
