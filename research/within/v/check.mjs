// Drive the packed page from disk. Keep profiles and saved points here.
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { chromium } from '../../../ops-bench/tests/browser.mjs'

assert(process.argv[2], 'node check.mjs /path/to/chromium')
const out=new URL('./target/',import.meta.url)
process.env.TMPDIR=fileURLToPath(out)
const { open,stop,send,navigate,read,until,errors }=chromium(process.argv[2])
const size=(width,height)=>send('Emulation.setDeviceMetricsOverride',{width,height,deviceScaleFactor:1,mobile:false})
const settle=z=>until('!pending && !tween && zoom==='+z)
async function load(name='within'){
  await open()
  await size(1120,740)
  await navigate('Page.navigate',{url:new URL(name+'.html',out).href})
  await settle(0)
}
const mouse=(type,[x,y])=>send('Input.dispatchMouseEvent',{
  type,x,y,button:'left',buttons:type==='mouseReleased'?0:1,clickCount:1,
})
async function click(xy){
  await mouse('mousePressed',xy)
  await mouse('mouseReleased',xy)
}
const button=selector=>read(`(()=>{const r=document.querySelector('${selector}').getBoundingClientRect()
  return [r.x+r.width/2,r.y+r.height/2]})()`).then(click)
const token=(i,at)=>read(`(()=>{
  const i=${i},r=canvas.getBoundingClientRect()
  const x=${at==null?'(wasm.edge(i,0)+wasm.edge(i,places[i].letters.length))/2':'wasm.edge(i,'+at+')'}
  return [r.left+x*r.width/canvas.width,r.top+wasm.middle(i)*r.height/canvas.height]
})()`)
const key=async key=>{
  for(const type of ['keyDown','keyUp']) await send('Input.dispatchKeyEvent',{type,key})
}
const input=text=>send('Input.insertText',{text})
async function scrub(n){
  await read('slider.value='+n+';slider.dispatchEvent(new Event("input"))')
  await settle(n/1000)
  return read(`(()=>{
    const w=canvas.width,h=canvas.height
    const p=new Uint32Array(pen.getImageData(0,0,w,h).data.buffer)
    let hash=0,rows=0,marks=0,above=false
    for(let y=0;y<h;y++){
      let ink=false,last=false
      for(let x=0;x<w;x++){
        const color=p[y*w+x]
        hash=Math.imul(hash,31)+color|0
        const dot=(color>>>16&255)>70
        ink ||= dot
        if(y===Math.floor(h/2) && dot && !last) marks++
        last=dot
      }
      if(ink&&!above)rows++
      above=ink
    }
    return {rows,marks,hash}
  })()`)
}
async function save(){
  // Collect the actual download Blob without writing to a downloads folder.
  await read(`URL.createObjectURL=blob=>{window.savedBlob=blob;return 'blob:local'}
    HTMLAnchorElement.prototype.click=function(){window.savedAs=this.download};true`)
  await button('#save')
  assert(await read("savedAs.endsWith('.within.html') && savedBlob.type.startsWith('text/html')"))
  const html=await read('savedBlob.text()')
  writeFileSync(new URL('roundtrip.html',out),html)
  return html.length
}
try {
  await load()
  const initial=await read('text()')
  const distances=[0,230,590,1000,1260,1500,1620,1810,2000,2200,2500,2640,2830,2960,3000]
  const frames=new Map()
  for(const n of distances)frames.set(n,await scrub(n))
  assert.deepEqual([0,230,1000].map(n=>frames.get(n).rows),[1,3,9])
  assert.deepEqual([1000,1260,1500].map(n=>frames.get(n).marks),[1,4,16])
  assert.equal(new Set([...frames.values()].map(f=>f.hash)).size,distances.length)
  for(const n of distances.toReversed())assert.deepEqual(await scrub(n),frames.get(n))
  console.log('15 reversible pixel samples, 1 → 3 → 9 rows and 1 → 4 → 16 intervals')

  const center=await buttonCenter()
  async function buttonCenter(){
    return read('(()=>{const r=canvas.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]})()')
  }
  await mouse('mousePressed',center)
  const dest=[center[0]+235,center[1]]
  await mouse('mouseMoved',dest)
  await mouse('mouseReleased',dest)
  await until('!pending')
  assert(await read('zoom>1.45 && zoom<1.55 && !tween'))
  await key('Enter')
  await settle(2)
  const lights=await read("places.map((p,i)=>p.source.text==='light'?i:-1).filter(i=>i>=0)")
  assert.equal(lights.length,4)
  await click(await token(lights[1]))
  await settle(3)
  assert(await read("editing() && edit.value==='light' && related().length===3"))
  const before=await token(lights[1])
  await click(await token(lights[2]))
  await until('!pending')
  assert(await read('editing() && pins.get(5)?.value===1'))
  assert.deepEqual(await token(lights[1]),before)
  await input('lantern')
  await until('!pending')
  const changed=initial.replace(/light/g,'lantern').replace('travel lantern','travel light')
  assert.equal(await read('text()'),changed)
  await mouse('mousePressed',await token(lights[1],5))
  await mouse('mouseMoved',await token(lights[1],1))
  await mouse('mouseReleased',await token(lights[1],1))
  const range=[lights[1],1,5,'backward']
  const selection=()=>read('[held,edit.selectionStart,edit.selectionEnd,edit.selectionDirection]')
  assert.deepEqual(await selection(),range)
  const length=await save()
  await load('roundtrip')
  assert.equal(await read('text()'),changed)
  await button('#stops button:last-child')
  await settle(3)
  assert.deepEqual(await selection(),range)
  assert(await read('pins.get(5)?.value===1 && related().length===3'))
  assert.equal(await save(),length)
  console.log('Drag, compare, shared edit, saved point, backwards selection and re-save')

  await click(await token(lights[3]+1))
  await settle(2)
  assert.equal(await read('held'),lights[3])
  // Look for the carried range in the actual ink of each source. Equal
  // spelling on the independent line should remain unmarked.
  for(const n of [2000,1000]) {
    await scrub(n)
    assert.deepEqual(await read(`[${lights}].map(i=>{
      const x=Math.floor(wasm.edge(i,1)), y=Math.floor(wasm.middle(i))
      const w=Math.max(1,Math.floor(wasm.edge(i,5))-x)
      const data=pen.getImageData(x,y-15,w,30).data
      return data.some((r,j)=>j%4===0 && r>data[j+2]+50)
    })`),[true,true,false,true])
  }
  await scrub(0)
  await scrub(3000)
  assert.deepEqual(await selection(),[lights[3],1,5,'backward'])
  await scrub(2000)
  await button('#split')
  await until('!pending')
  assert.equal(await read('related().length'),1)
  await button('#link')
  await click(await token(lights[2]))
  assert(await read("joining && related().length===1 && notice.includes('matching')"))
  await click(await token(lights[0]))
  await until('!pending')
  assert(await read('!joining && related().length===3'))
  await button('#undo')
  assert.equal(await read('related().length'),1)
  await button('#undo')
  assert.equal(await read('related().length'),3)
  assert.equal(await read('text()'),changed)
  await scrub(3000)
  await input('x')
  await until('!pending')
  assert.equal(await read('edit.value'),'lxrn')
  await button('#undo')
  await until('!pending')
  assert.equal(await read('text()'),changed)
  assert.deepEqual(await selection(),[lights[3],1,5,'backward'])
  console.log('Return by branch, separation, mismatched link rejection, relinking and undo')

  await load()
  await send('Emulation.setEmulatedMedia',{features:[{name:'prefers-reduced-motion',value:'reduce'}]})
  await size(375,740)
  await until('reduced.matches && !pending')
  const own='Blue sky.\n\nBlue sea.\nBlue eyes.'
  await read('load('+JSON.stringify(own)+',"own")')
  await settle(2)
  assert.equal(await read('text()'),own)
  assert.equal(await read('related().length'),1)
  const height=await read('canvas.clientHeight')
  await button('#link')
  await click(await token(3))
  await until('!pending')
  assert.equal(await read('related().length'),2)
  await click(await token(0))
  assert(await read('!tween && zoom===3'))
  await settle(3)
  assert.equal(await read('canvas.clientHeight'),height)
  await input('Green')
  assert.equal(await read('text()'),'Green sky.\n\nGreen sea.\nBlue eyes.')
  assert(await read('document.documentElement.scrollWidth===innerWidth'))
  assert.equal(await read("load('x'.repeat(65),'long')"),false)
  assert.equal(await read("load('x\\n'.repeat(13),'many')"),false)
  assert.equal(await read("load('\\0','invalid')"),false)
  assert.equal(await read('text()'),'Green sky.\n\nGreen sea.\nBlue eyes.')
  assert.deepEqual(errors,[])
  console.log('Independent passage, narrow viewport, reduced motion and import bounds')
} finally {
  stop()
}
