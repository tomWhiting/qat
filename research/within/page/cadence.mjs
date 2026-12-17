import {createHash} from 'node:crypto'
import assert from 'node:assert/strict'
import {fileURLToPath} from 'node:url'
import {chromium} from '../../../ops-bench/tests/browser.mjs'
import {setTimeout as wait} from 'node:timers/promises'
process.env.TMPDIR=fileURLToPath(new URL('target/',import.meta.url))
assert(process.argv[2],'node cadence.mjs /path/to/chrome 1440 900 2 1 within')
const mode=process.argv[7]||'within'
const gpuMode=mode==='gpu'
const compare=process.argv[8]==='hash'
const browser=chromium(process.argv[2])
const {open,navigate,stop,send,read,errors,until}=browser
function observe(){
  window.measure=[]
  const clock=()=>performance.now()
  let counter=0
  const advance=()=>{counter++;requestAnimationFrame(advance)}
  requestAnimationFrame(advance)
  const realPaint=paint,realRecord=record,realIndex=index
  let e
  const state=()=>[caret(),text.length,viewport.scrollTop]
  doc.addEventListener('keydown',ev=>{
    e={k:ev.key,start:clock(),frame:counter,pre:state(),paints:[]}
    measure.push(e)
  },true)
  doc.addEventListener('keyup',()=>{e.release=clock();e.post=state()},true)
  index=(...args)=>{const t=clock();realIndex(...args);if(e)e.index=clock()-t}
  record=()=>{const t=clock();realRecord();if(e)e.record=clock()-t}
  let at,draw,blit,bytes
  const hook=fn=>(...args)=>{
    const t=clock()
    draw=t-at
    fn(...args)
    blit=clock()-t
    bytes=4*(args[3]??canvas.width)*(args[4]??canvas.height)
  }
  if(typeof present==='function')present=hook(present)
  else pen.putImageData=hook(pen.putImageData.bind(pen))
  paint=()=>{
    draw=blit=bytes=0
    at=clock()
    realPaint()
    if(e)e.paints.push({memory:wasm.memory.buffer.byteLength,n:counter-e.frame,wait:at-e.start,draw,blit,bytes,paint:clock()-at,end:clock()-e.start,state:state()})
  }
}
const tick=n=>read('new Promise(resolve=>{let n='+n+';function next(){if(n--<=1)resolve(true);else requestAnimationFrame(next)}requestAnimationFrame(next)})')
const percentile=(values,frac)=>+values.toSorted((a,b)=>a-b)[Math.ceil(frac*values.length)-1].toFixed(2)
function stats(events) {
  const first=events.map(e=>e.paints[0])
  const out={}
  for(const k of ['bytes','record','index','wait','draw','blit','paint','end','work']){
    const series=first.map((p,i)=>k==='work'?p.paint+(events[i].record||0):p[k]??events[i][k]??0)
    out[k]=[.5,.95].map(q=>percentile(series,q))
  }
  return {n:first.length,firstCallback:first.filter(p=>p.n===1).length,second:first.filter(p=>p.n===2).length,duplicate:events.filter(e=>e.paints.length>1 && e.paints.every(p=>String(p.state)===String(e.paints[0].state))).length,...out}
}
try {
  await open()
  const [width,height,dpr,mult]=process.argv.slice(3,7).map(Number)
  await send('Emulation.setDeviceMetricsOverride',{width,height,deviceScaleFactor:dpr,mobile:false})
  await navigate('Page.navigate',{url:new URL('./target/'+(gpuMode?'within.html?gpu':mode+'.html'),import.meta.url).href})
  if(gpuMode)await until('gpu?.layer.isConnected && !pending')
  await read('load(sample.repeat('+mult+'),"cadence");move(20);true')
  await until('editing() && !pending')
  await read('('+observe.toString()+')()')
  const hashes=[]
  const key=async (k,code,num,text='')=>{
    for(const type of ['keyDown','keyUp']){
      await send('Input.dispatchKeyEvent',{type,key:k,code,windowsVirtualKeyCode:num,text:type==='keyDown'?text:''})
      await tick(type==='keyDown'?3:2)
      if(compare){
        const {data}=await send('Page.captureScreenshot',{format:'png'})
        hashes.push(createHash('sha256').update(Buffer.from(data,'base64')).digest('hex'))
      }
    }
  }
  for(let j=0;j<(compare?2:20);j++){
    await wait((j*7)%14);await key('a','KeyA',65,'a')
    await wait((j*3)%13);await key('Backspace','Backspace',8)
  }
  for(let j=0;j<(compare?2:7);j++){
    await key('ArrowLeft','ArrowLeft',37)
    await key('ArrowRight','ArrowRight',39)
  }
  const data=await read('measure')
  for(const e of data){
    assert.equal(e.paints[0].state[0]-e.pre[0],['a','ArrowRight'].includes(e.k)?1:-1)
    assert.deepEqual(e.post,e.paints[0].state)
  }
  assert(await read('text===sample.repeat('+mult+') && caret()===20'))
  assert.deepEqual(errors,[])
  if(gpuMode)assert(await read('!!gpu'))
  if(compare){
    assert.equal(new Set(hashes).size,3,'expected three distinct screen states')
    if(gpuMode){
      await read('gpu.device.destroy()')
      await until('!gpu && !pending')
      const {data}=await send('Page.captureScreenshot',{format:'png'})
      assert.equal(createHash('sha256').update(Buffer.from(data,'base64')).digest('hex'),hashes.at(-1))
      assert.deepEqual(errors,[])
    }
    console.log(JSON.stringify(hashes))
  }
  else {
    const view=await read('[canvas.width,canvas.height,wordCount,wasm.memory.buffer.byteLength]')
    const edits=stats(data.slice(4,40)),arrows=stats(data.slice(42))
    console.log(JSON.stringify({mode,view,edits,arrows}))
    if(mode==='within'||gpuMode){
      assert.equal(data.length,54)
      const fixed=width===1440 && height===900 && dpr===2 && (mult===1||mult===10)
      if(fixed){
        assert.equal(view[2],mult*500)
        assert(view[3]<=22*1024**2,'exceeded 22 MiB Wasm memory')
        assert(data.slice(4).every(e=>e.paints[0].memory===view[3]),'Wasm memory grew after warmup')
        assert(edits.work[1]<=4,'p95 edit work exceeded 4 ms')
        assert(arrows.work[1]<=1,'p95 arrow work exceeded 1 ms')
      }
      for(const e of data){
        assert.equal(e.paints.length,1,'unnecessary paint')
        assert.equal(e.paints[0].n,1,'missed first callback')
        assert(e.paints[0].bytes>0,'no output')
        if(fixed)assert(e.paints[0].bytes<=(e.k.startsWith('Arrow')?8192:1572864),'damage exceeded budget')
      }
    }
  }
}finally{stop()}
