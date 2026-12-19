// Switch actual offline builds in one browsing context. Never play sound to the device.
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { pathToFileURL } from 'node:url'
import { chromium } from '../../ops-bench/tests/browser.mjs'

const { open, send, read, navigate, until, stop, errors } = chromium(process.argv[2])
const url = pathToFileURL('target/lorien.html').href + '#ribbon'
const active = 'document.querySelector("section:not([inert]) iframe")'
const doc = active + '.contentDocument'
const item = (selector) => doc + '.querySelector("' + selector + '")'
const link = (name) => `document.querySelector('a[href="#${name}"]')`
async function shown(name) {
  await until(
    `${active}?.title === "${name}" && ${active}.getBoundingClientRect().left === 0 && ${doc}?.readyState === 'complete'`,
  )
  assert.equal(await read('document.querySelectorAll("a[aria-current]").length'), 1)
  assert.equal(await read('document.querySelector("a[aria-current]").textContent'), name)
  assert.equal(await read('document.documentElement.scrollWidth'), await read('innerWidth'))
  if (process.env.LORIEN_FRAMES) {
    const shot = await send('Page.captureScreenshot', { format: 'png' })
    writeFileSync('target/gallery-' + name + '.png', Buffer.from(shot.data, 'base64'))
  }
}
async function choose(name) {
  await read(link(name.toLowerCase()) + '.scrollIntoView({inline:"nearest"})')
  const [x, y] = await read(
    `(()=>{const r=${
      link(name.toLowerCase())
    }.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]})()`,
  )
  for (const type of ['mousePressed', 'mouseReleased']) {
    await send('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 })
  }
  await shown(name)
}
async function key(key, code) {
  for (const type of ['keyDown', 'keyUp']) {
    await send('Input.dispatchKeyEvent', {
      type,
      key,
      code: key === ' ' ? 'Space' : key,
      windowsVirtualKeyCode: code,
    })
  }
}
const duet = 'document.querySelector(\'iframe[title="Duet"]\').contentWindow'
try {
  await open()
  await send('Page.addScriptToEvaluateOnNewDocument', {
    source: `
   self.AudioContext=class extends AudioContext{
     constructor(){super();self.audio=this;this.silent=super.createGain();this.silent.gain.value=0;this.silent.connect(super.destination)}
     get destination(){return this.silent}
   }`,
  })
  await navigate('Page.navigate', { url })
  await shown('Ribbon')
  assert.deepEqual(await read('[...document.links].map(a=>a.textContent)'), [
    'Plot',
    'Pulse',
    'History',
    'Mixer',
    'Station',
    'Agents',
    'Relay',
    'Lines',
    'Ribbon',
    'Weave',
    'Duet',
  ])
  assert.equal(await read('document.querySelectorAll("iframe").length'), 1)
  await until(item('#bend') + '?.ariaValueNow==="72"')
  if (process.argv[3] === 'webgpu') await until(item('section') + '.dataset.renderer==="webgpu"')
  await read(item('#bend') + '.focus()')
  await key('ArrowDown', 40)
  await until(item('#bend') + '.ariaValueNow==="67"')
  await read(item('button') + '.click()')
  await until(item('#bend') + '.ariaValueNow==="0"')
  await choose('Weave')
  await until(item('#fork') + '?.ariaValueNow==="54"')
  await read(item('#fork') + '.focus()')
  await key('ArrowRight', 39)
  await until(item('#fork') + '.ariaValueNow==="56"')
  await read(link('weave') + '.focus()')
  await key('ArrowRight', 39)
  await shown('Duet')
  await until(item('main') + '?.dataset.settled==="true"')
  if (process.argv[3] === 'webgpu') await until(item('main') + '.dataset.renderer==="webgpu"')
  await read(item('main') + '.focus()')
  await key(' ', 32)
  await until(item('#play') + '.ariaLabel!=="Play"')
  assert.equal(await read(item('#play') + '.ariaLabel'), 'Pause')
  for (const id of ['launcher', 'write']) {
    await read(item('#' + id) + '.click()')
    await until(item('#margin') + '.dataset.settled==="true"')
  }
  await until(doc + '.activeElement.id==="draft"')
  await send('Input.insertText', { text: 'Leave this here.' })
  await read(item('#draft') + '.setSelectionRange(6,10,"backward")')
  await choose('Ribbon')
  assert.equal(await read(item('button') + '.textContent'), 'Restore bend')
  await read(item('button') + '.click()')
  await until(item('#bend') + '.ariaValueNow==="67"')
  await until(duet + '.audio.state==="suspended"')
  await read('history.back()')
  await shown('Duet')
  assert.equal(await read(item('#play') + '.ariaLabel'), 'Play')
  assert.deepEqual(
    await read(
      '((d)=>[d.value,d.selectionStart,d.selectionEnd,d.selectionDirection])(' + item('#draft') +
        ')',
    ),
    ['Leave this here.', 6, 10, 'backward'],
  )
  await choose('Weave')
  assert.equal(await read(item('#fork') + '.ariaValueNow'), '56')
  await choose('Ribbon')
  assert.equal(await read(item('#bend') + '.ariaValueNow'), '67')
  await send('Emulation.setDeviceMetricsOverride', {
    width: 320,
    height: 568,
    deviceScaleFactor: 1,
    mobile: false,
  })
  await send('Emulation.setEmulatedMedia', {
    features: [{ name: 'prefers-reduced-motion', value: 'reduce' }],
  })
  await choose('Duet')
  assert.equal(await read('document.getAnimations().length'), 0)
  assert.equal(await read('document.querySelectorAll("iframe").length'), 3)
  // Exercise the bundled score too. Switch away inside a different
  // contributor, then retrace the two original marks without a pointer.
  await read(item('#launcher') + '.click()')
  await until(item('#margin') + '.dataset.settled==="true"')
  const arrive = async (mode, id) => {
    await until(
      item('main') + `.dataset.mode==="${mode}" && ` + item('main') + '.dataset.settled==="true"',
    )
    assert.equal(await read(doc + '.activeElement.id'), id)
  }
  await read(item('#note-0-2') + '.focus()')
  await key('Enter', 13)
  await arrive('voice', 'note-0-2')
  await read(item('#note-0-1') + '.focus()')
  await key('Enter', 13)
  await arrive('detail', 'note-0-1')
  await key('Enter', 13)
  await arrive('sources', 'note-0-1')
  const source = item('#note-0-0')
  await read(source + '.focus()')
  const time = Number(await read(source + '.ariaValueNow'))
  await key('ArrowRight', 39)
  await until(source + `.ariaValueNow==="${time + 25}"`)
  await choose('Ribbon')
  await choose('Duet')
  assert.equal(await read(item('main') + '.dataset.mode'), 'sources')
  await read(source + '.focus()')
  for (const [mode, mark] of [['detail', 1], ['voice', 1], ['mix', 2]]) {
    await key('Escape', 27)
    await arrive(mode, 'note-0-' + mark)
  }
  assert.equal(Number(await read(source + '.ariaValueNow')), time + 25)
  await navigate('Page.reload')
  await shown('Duet')
  assert.equal(await read('document.querySelectorAll("iframe").length'), 1)
  if (process.argv[3] === 'webgpu') {
    await choose('Lines')
    const map = item('canvas')
    await until(map + '?.dataset.state==="-4"')
    await read(map + '.focus()')
    await key('Enter', 13)
    await until(map + '.dataset.phase==="-1"')
    await key('ArrowRight', 39)
    await until(map + '.dataset.state==="5"')
    await choose('Duet')
    await choose('Lines')
    assert.equal(await read(map + '.dataset.state'), '5')
    await read(map + '.focus()')
    await key('Escape', 27)
    await until(map + '.dataset.phase==="0"')
    assert.equal(await read(map + '.dataset.state'), '-4')
  }
  assert.deepEqual(errors, [])
  console.log(
    'Lazy start, edits, backward draft, paused audio, history, narrow layout, reduced motion and direct entry',
  )
} finally {
  stop()
}
