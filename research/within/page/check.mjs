import assert from 'node:assert/strict'
import { fileURLToPath } from 'node:url'
import { chromium } from '../../../ops-bench/tests/browser.mjs'

assert(process.argv[2],'node check.mjs /path/to/chromium')
process.env.TMPDIR=fileURLToPath(new URL('target/',import.meta.url))
const {open,stop,send,navigate,read,until,errors,click}=chromium(process.argv[2])
const size=(width,height)=>send('Emulation.setDeviceMetricsOverride',{width,height,deviceScaleFactor:1,mobile:false})
const mouse=(type,[x,y],clickCount=1)=>send('Input.dispatchMouseEvent',{
  type,x,y,button:'left',buttons:type==='mouseReleased'?0:1,clickCount,
})
const press=async (xy,n=1)=>{
  await mouse('mousePressed',xy,n)
  await mouse('mouseReleased',xy,n)
}
async function key(key,code,modifiers=0,text=''){
  for(const type of ['keyDown','keyUp'])await send('Input.dispatchKeyEvent',{
    type,key,windowsVirtualKeyCode:code,modifiers,text:type==='keyDown'?text:'',
  })
}
const input=text=>send('Input.insertText',{text})
const settled=()=>until('!motion && !pending')
const location=at=>read(`(()=>{
  const r=canvas.getBoundingClientRect()
  return [r.left+(w-Math.min(w-2*font,font*39))/2+wasm.column(${at}),
          r.top+(wasm.row(${at})+1.5)*pitch-viewport.scrollTop]
})()`)
async function scrub(value){
  await read(`slider.value=${value};slider.dispatchEvent(new Event('input'))`)
  await settled()
  return read(`(()=>{
    let hash=0
    const rgba=pen.getImageData(0,0,canvas.width,canvas.height)
    for(const pixel of new Uint32Array(rgba.data.buffer))hash=Math.imul(hash,31)+pixel|0
    return hash
  })()`)
}
try {
  await open()
  await size(1120,740)
  await navigate('Page.navigate',{url:new URL('target/within.html',import.meta.url).href})
  await settled()
  const initial=await read('text')
  assert.equal(initial.trim().split(/\s+/).length,500)
  assert(await read('z===2 && editing() && extent>h && caret()===0'))
  const ferry=initial.indexOf('ferry')
  await press(await location(ferry+2))
  assert.equal(await read('caret()'),ferry+2)
  await press(await location(ferry+2),2)
  assert.equal(await read('text.slice(doc.selectionStart,doc.selectionEnd)'),'ferry')
  await key('f',70,4)
  assert(await read("find.value==='ferry' && hits.length===2"))
  await key('Escape',27)
  await input('boat')
  assert.equal(await read('text'),initial.replace('ferry','boat'))
  await key('Enter',13,0,'\r')
  assert.equal(await read('text'),initial.replace('ferry','boat\n'))
  await key('z',90,4)
  assert.equal(await read('text'),initial.replace('ferry','boat'))
  await key('z',90,12)
  assert.equal(await read('text'),initial.replace('ferry','boat\n'))
  await settled()
  await click('#undo')
  await settled()
  await click('#undo')
  assert.equal(await read('text'),initial)
  await settled()
  const end=initial.indexOf('groceries')
  await mouse('mousePressed',await location(end))
  await mouse('mouseMoved',await location(ferry))
  await mouse('mouseReleased',await location(ferry))
  assert.deepEqual(await read('range()'),[ferry,end,'backward'])
  const hashes=new Map()
  for(const n of [2000,1700,1490,1250,1000,500,0])hashes.set(n,await scrub(n))
  assert.equal(new Set(hashes.values()).size,hashes.size)
  for(const [n,hash] of [...hashes].reverse())assert.equal(await scrub(n),hash)
  assert.deepEqual(await read('range()'),[ferry,end,'backward'])
  await input('blue 🚲\n\nnew paragraph ')
  assert.equal(await read('text'),initial.slice(0,ferry)+'blue 🚲\n\nnew paragraph '+initial.slice(end))
  await settled()
  await click('#undo')
  assert.deepEqual(await read('range()'),[ferry,end,'backward'])
  await press(await location(5))
  await key('ArrowDown',40)
  assert.equal(await read('wasm.row(caret())'),1)
  await key('ArrowUp',38)
  assert.equal(await read('caret()'),5)
  console.log('500 words, click, word and paragraph selection, typing, Enter, undo/redo, wrap, reversible pixels')

  await key('f',70,4)
  await input('hinge')
  assert.equal(await read('hits.length'),3)
  await key('Enter',13)
  await key('Enter',13)
  await settled()
  const final=initial.lastIndexOf('hinge')
  assert.equal(await read('doc.selectionStart'),final)
  assert(await read('viewport.scrollTop>0'))
  await key('Escape',27)
  await size(390,760)
  await until('w<=390 && !pending')
  assert(await read('document.documentElement.scrollWidth<=innerWidth'))
  assert.equal(await read('doc.selectionStart'),final)
  await input('latch')
  const changed=initial.slice(0,final)+'latch'+initial.slice(final+5)
  assert.equal(await read('text'),changed)
  await read(`URL.createObjectURL=blob=>{window.saved=blob;return 'blob:local'}
    HTMLAnchorElement.prototype.click=function(){window.savedAs=this.download};true`)
  await click('#save')
  assert.equal(await read('saved.text()'),changed)
  assert.equal(await read('savedAs'),'The night ferry.txt')
  await settled()
  await click('#undo')
  await click('#new')
  await input('a\n\nb🚲')
  assert.equal(await read('text'),'a\n\nb🚲')
  await settled()
  await click('#undo')
  assert.equal(await read('text'),'')
  await read("openFile(new File(['\\uFEFFfirst\\r\\nlast'],'utf8.txt'))")
  await click('#save')
  assert.deepEqual(await read('saved.arrayBuffer().then(b=>Array.from(new Uint8Array(b)))'),[...Buffer.from('\uFEFFfirst\r\nlast')])
  await read("window.messages=[]; window.alert=m=>messages.push(m);openFile(new File([new Uint8Array([255])],'bad'))")
  await read("load('x'.repeat(65537),'long')")
  assert(await read("messages.length===2 && text==='first\\nlast'"))
  assert.deepEqual(errors,[])
  console.log('Find, scroll, narrow reflow, local edit, new file, UTF-8 export and import bounds')
  // Compare each local edit to independent segmentation and a fresh plane.
  await read(`load("a\\nb\\n👩👧\\ne\\nlast","boundaries")`)
  for(const [a,b,insert] of [
    [0,0,'\n'],[1,3,''],[2,2,'\n\n'],[7,7,'\u200d'],[12,12,'\u0301'],
    [0,13,'🚲\nz\n\n'],[2,2,'x'],[0,2,''],[2,4,' '],
  ]){
    await read(`doc.setSelectionRange(${a},${b});true`)
    const expected=await read(`text.slice(0,${a})+${JSON.stringify(insert)}+text.slice(${b})`)
    if(insert)await input(insert)
    else await key('Backspace',8)
    assert.equal(await read('text'),expected)
    await settled()
    assert(await read(`(()=>{
      const snapshot=()=>pen.getImageData(0,0,canvas.width,canvas.height).data
      const positions=()=>Array.from({length:text.length+1},(_,i)=>[wasm.row(i),wasm.column(i)])
      const before=snapshot(),rows=positions()
      index()
      wasm.invalidate_surface()
      paint()
      const after=snapshot()
      return before.every((v,i)=>v===after[i]) && JSON.stringify(rows)===JSON.stringify(positions())
    })()`),'incremental edit diverged from full reindex')
  }
  assert.deepEqual(errors,[])
  console.log('Paragraph splits, merges and Unicode agree with a clean reindex and redraw')
} finally {stop()}
