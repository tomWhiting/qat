// Use the generated file and real browser input, with an isolated local profile.
import assert from 'node:assert/strict'
import { fileURLToPath } from 'node:url'
import { chromium } from '../../../ops-bench/tests/browser.mjs'

assert(process.argv[2], 'node check.mjs /path/to/chromium')
process.env.TMPDIR = fileURLToPath(new URL('./target/', import.meta.url))
const { open, stop, send, read, until, navigate, click, errors } = chromium(process.argv[2])
const input = text => send('Input.insertText', { text })
const mouse = (type, y) => send('Input.dispatchMouseEvent', {
  type, x: 200, y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1,
})
const zoom = n => read("slider.value="+n+";slider.dispatchEvent(new Event('input'))")
const page = new URL('./target/within.html', import.meta.url).href
try {
  await open()
  await navigate('Page.navigate', { url: page })
  assert(await read('lines>100 && wasm.memory instanceof WebAssembly.Memory && !ticket'))
  // Exercise actual File decoding, the export bytes and import rejection.
  await read(`window.messages=[]
    window.alert = msg=>messages.push(msg)
    HTMLAnchorElement.prototype.click=function(){window.savedName=this.download}
    URL.createObjectURL = blob=>{window.saved=blob;return 'blob:local'}
    openFile(new File(['\\uFEFFone\\r\\ntwo\\r\\n'],'two.txt'))`)
  assert.equal(await read('doc.value'), 'one\ntwo\n')
  await click('#save')
  assert.equal(await read('savedName'), 'two.txt')
  assert.deepEqual(await read('saved.arrayBuffer().then(b=>Array.from(new Uint8Array(b)))'),
    [...Buffer.from('\uFEFFone\r\ntwo\r\n')])
  await read("openFile(new File([new Uint8Array([255])],'invalid'))")
  await read("openFile(new File([new Uint8Array(2097153)],'oversize'))")
  assert(await read("messages.length===2 && doc.value==='one\\ntwo\\n'"))

  await read("load('wide','x'.repeat(3000)+'needle');find.focus()")
  await input('needle')
  assert(await read("doc.selectionStart===3000 && doc.scrollLeft>20000 && doc.style.backgroundImage!=='none'"))
  await read("load('many','row\\n'.repeat(100000));doc.setSelectionRange(200000,200000);doc.scrollTop=1149780")
  await zoom(1000)
  assert(await read('lines===100001 && pinned===50000 && wasm.hit(670)>70000 && !ticket'))
  await zoom(0)
  assert(await read('caret()===200000 && doc.scrollTop===1149780 && !ticket'))
  await read("load('README.md',first)")
  const before = await read(`doc.focus()
    doc.setSelectionRange(9000,9020,'backward')
    doc.scrollTop=wasm.line(9000)*23-200
    snap()`)
  await zoom(1000)
  const target = await read('wasm.hit(135-canvas.getBoundingClientRect().top)')
  await mouse('mousePressed', 420)
  assert.notEqual(await read('probe'), target)
  await mouse('mouseMoved', 135)
  assert.equal(await read('probe'), target)
  await mouse('mouseReleased', 135)
  await until('!ticket && !distance')
  assert.equal(await read('wasm.line(caret())'), target)
  await click('#back')
  assert.deepEqual(await read('snap()'), before)

  await read("find.focus()")
  await input('README')
  assert(await read("hits && source.slice(doc.selectionStart,doc.selectionEnd)==='README'"))
  await click('#back')
  assert.deepEqual(await read('snap()'), before)
  await zoom(1000)
  await mouse('mousePressed', 135)
  await mouse('mouseReleased', 135)
  await until('!ticket && !distance')
  const inserted = 'hello🚲\n'
  await input(inserted)
  await click('#back')
  assert.deepEqual(await read('snap()'), { ...before, start: before.start + inserted.length,
    end: before.end + inserted.length, top: before.top + 23 })
  await zoom(1000)
  const key = key => send('Input.dispatchKeyEvent',{type:'keyDown',key})
  await key('ArrowDown')
  const dest=await read('pinned+1')
  await key('Enter')
  await until('!ticket && !distance')
  assert.equal(await read('wasm.line(caret())'),dest)
  await key('Escape')
  assert.equal(await read('doc.selectionStart'),before.start+inserted.length)
  assert.deepEqual(errors, [])
  console.log('Passed file round trip, rejection, long lines, 100k rows, mouse, keyboard, search and edited return')
} finally {
  stop()
}
