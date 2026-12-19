import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { pathToFileURL } from 'node:url'
import { chromium } from '../../ops-bench/tests/browser.mjs'
const { open, send, read, navigate, until, stop, errors } = chromium(process.argv[2])
const width = Number(process.argv[4] || 1200)
const frame = 'document.querySelector("section:not([inert]) iframe")'
const doc = frame + '.contentDocument'
const el = (id) => doc + '.getElementById("' + id + '")'
const stage = doc + '.querySelector("main")'
const at = async (level) =>
  await until(stage + '?.dataset.depth==="' + level + '"&&' + stage + '.dataset.settled==="true"')
const shot = async (name) => {
  if (!process.env.LORIEN_FRAMES) return
  const image = await send('Page.captureScreenshot', { format: 'png' })
  writeFileSync('target/' + name + width + '.png', Buffer.from(image.data, 'base64'))
}
const key = async (key, n) => {
  for (const type of ['keyDown', 'keyUp']) {
    await send('Input.dispatchKeyEvent', { type, key, code: key, windowsVirtualKeyCode: n })
  }
}
async function choose(which) {
  await read('document.querySelector(\'a[href="#' + which + '"]\').click()')
  await until(
    frame + '?.title.toLowerCase()==="' + which + '"&&' + stage + '?.dataset.settled==="true"',
  )
  await until('!document.getAnimations().length')
  if (process.argv[3] === 'webgpu') await until(stage + '.dataset.renderer==="webgpu"')
  assert.equal(await read(doc + '.documentElement.scrollWidth'), width)
  await shot(which)
}
// Use a fixed pointer and clock in both studies. Let the first level
// settle before the tail so an animation cannot conceal a second entry.
async function wheelStops() {
  const roll = (deltas, start) =>
    read(`(()=>{
      const host=${stage}, r=host.getBoundingClientRect()
      for (const [i, deltaY] of [${deltas}].entries()) {
        const event=new WheelEvent("wheel",{deltaY,clientX:r.left+8,clientY:r.top+8,cancelable:true})
        Object.defineProperty(event,"timeStamp",{value:${start}+i*40})
        host.dispatchEvent(event)
      }
      return new Promise(resolve=>host.ownerDocument.defaultView.requestAnimationFrame(()=>resolve(true)))
    })()`)
  await roll([-40], 0)
  await at(1)
  await roll([-35, -28, -20, -16, -12, -10, -8, -6, -4, -3], 40)
  await at(1)
  await roll([-40], 440)
  await at(2)
  await roll([60], 480)
  await at(1)
  // A deliberate slower roll still has to leave this landing.
  await roll(Array(20).fill(40), 520)
  await at(0)
}
const click = async (id, n) => {
  await read(el(id) + '.click()')
  await at(n)
}
const type = async (id, text) => {
  await read(el(id) + '.focus()')
  await send('Input.insertText', { text })
}
const position = (u, v) =>
  read(
    '(()=>{const f=' + frame + '.getBoundingClientRect(),s=' + stage +
      '.getBoundingClientRect();return [f.x+s.x+s.width*' + u + ',f.y+s.y+s.height*' + v + ']})()',
  )
const mouse = (type, x, y) =>
  send('Input.dispatchMouseEvent', {
    type,
    x,
    y,
    button: 'left',
    buttons: type === 'mouseReleased' ? 0 : 1,
    clickCount: 1,
  })
function centre(id) {
  return read(
    '(()=>{const a=' + frame + '.getBoundingClientRect(),b=' + el(id) +
      '.getBoundingClientRect();return [a.x+b.x+b.width/2,a.y+b.y+b.height/2]})()',
  )
}
async function pull(id, dx, dy, cancel = false) {
  const [x, y] = await centre(id)
  for (const [i, event] of ['mousePressed', 'mouseMoved', 'mouseReleased'].entries()) {
    if (cancel && i === 2) await key('Escape', 27)
    await send('Input.dispatchMouseEvent', {
      type: event,
      x: x + (i ? dx : 0),
      y: y + (i ? dy : 0),
      button: 'left',
      buttons: i < 2 ? 1 : 0,
      clickCount: 1,
    })
  }
}
try {
  await open()
  await send('Page.addScriptToEvaluateOnNewDocument', {
    source: `
 self.AudioContext=class extends AudioContext{
 constructor(){super();self.audio=this;this.silent=super.createGain();this.silent.gain.value=0;this.silent.connect(super.destination)}
 get destination(){return this.silent}
 }`,
  })
  await send('Emulation.setDeviceMetricsOverride', {
    width,
    height: width < 600 ? 680 : 800,
    deviceScaleFactor: 1,
    mobile: false,
  })
  if (width < 600) {
    await send('Emulation.setEmulatedMedia', {
      features: [{ name: 'prefers-reduced-motion', value: 'reduce' }],
    })
  }
  await navigate('Page.navigate', { url: pathToFileURL('target/lorien.html').href })
  await at(0)
  if (!['sound', 'pulse'].includes(process.argv[5])) {
    await choose('plot')
    if (width > 600) {
      // Reverse after the cells have left the graph but before they settle.
      await read(frame + '.contentWindow.keptCell=' + el('cell-2'))
      await read(el('day-2') + '.click()')
      await until(
        stage + '.dataset.settled==="false" && ' + el('back') + '.getBoundingClientRect().width>3',
      )
      await shot('plot-moving')
      await click('back', 0)
      assert.ok(await read(frame + '.contentWindow.keptCell===' + el('cell-2')))
    }
    await pull('day-mark-2', 0, -24, true)
    await click('day-2', 1)
    assert.equal(await read(el('cell-2') + '.value'), '47')
    await read(el('cell-2') + '.select()')
    await type('cell-2', '62')
    await key('Enter', 13)
    await at(0)
    assert.equal(await read(el('cell-2') + '.value'), '62')
    await pull('day-mark-2', 0, -24)
    await click('next', 1)
    assert.ok(Number(await read(el('cell-2') + '.value')) > 62)
    await shot('cells')
    const total = Number(await read(el('cell-2') + '.value'))
    if (width > 600) {
      // Reverse while the water and headroom are curling into arcs.
      await read(el('day-2') + '.click()')
      await until(
        stage + '.dataset.settled==="false" && ' +
          el('store-0') + '?.getBoundingClientRect().width>5',
      )
      await shot('plot-bending')
      await click('back', 1)
      assert.ok(await read(frame + '.contentWindow.keptCell===' + el('cell-2')))
      assert.equal(Number(await read(el('cell-2') + '.value')), total)
    }
    await click('day-2', 2)
    await shot('reservoirs')
    assert.equal(await read(stage + '.dataset.route'), 'week/Wed')
    const first = Number(await read(el('store-0') + '.value'))
    await read(el('store-0') + '.select()')
    await type('store-0', String(first - 6))
    await key('Enter', 13)
    await at(1)
    assert.equal(Number(await read(el('cell-2') + '.value')), total - 2)
    await choose('history')
    await pull('margin', width * .36, 0)
    await at(1)
    await shot('revisions')
    await click('rev-17', 2)
    await type('draft-17', 'Wait for the tide')
    await read(el('draft-17') + '.setSelectionRange(2,9,"backward")')
    await click('action', 2)
    await until(doc + '.querySelector("output").textContent.includes("18 available")')
    await shot('pinned')
    await click('question', 3)
    await click('sighting-2', 3)
    await until(el('report') + '.textContent.includes("Lower shelf")')
    await shot('survey')
    await click('back', 2)
    assert.equal(await read(el('draft-17') + '.value'), 'Wait for the tide')
    await click('back', 1)
    await click('rev-18', 2)
    assert.equal(await read(el('draft-18') + '.value'), '')
    await click('back', 1)
    await click('rev-17', 2)
    assert.deepEqual(
      await read(
        '((e)=>[e.value,e.selectionStart,e.selectionEnd,e.selectionDirection])(' + el('draft-17') +
          ')',
      ),
      ['Wait for the tide', 2, 9, 'backward'],
    )
  }
  if (!['data', 'sound'].includes(process.argv[5])) {
    await choose('pulse')
    await wheelStops()
    await click('next', 1)
    await until(el('peak') + '!==null')
    await shot('graph')
    // Hold one displayed frame while the pointer crosses other columns.
    const [px, py] = await position(.995, .5)
    await mouse('mousePressed', px, py)
    await until(el('action') + '.textContent==="Resume"')
    const chosen = await read(el('latest') + '.dataset.last')
    await mouse('mouseMoved', px - width * .57, py)
    await mouse('mouseReleased', px - width * .57, py)
    await at(2)
    assert.equal(
      await read(stage + '.dataset.route'),
      'frames/' + (await read(doc + '.querySelector("h1").textContent')).split(' ')[1],
    )
    assert.equal(await read(stage + '.dataset.route'), 'frames/' + chosen)
    const pinned = await read(doc + '.querySelector("h1").textContent')
    assert.match(pinned, /^Frame [0-9]+$/)
    await shot('frame')
    await click('op-1', 3)
    await shot('op')
    await click('back', 2)
    assert.equal(await read(doc + '.querySelector("h1").textContent'), pinned)
  }
  if (!['data', 'pulse'].includes(process.argv[5])) {
    await choose('mixer')
    await click('next', 1)
    await shot('instruments')
    await click('track-1', 2)
    assert.equal(await read(el('track-1') + '.textContent'), 'Reed')
    await click('note-2', 3)
    assert.equal(await read(el('note-2') + '.textContent'), 'C₃')
    assert.equal(await read(el('track-1') + '.textContent'), 'Reed')
    await shot('partials')
    await read(el('partial-2') + '.focus()')
    await key('ArrowUp', 38)
    await until(el('partial-2') + '.ariaValueNow==="25"')
    await click('action', 3)
    await until(frame + '.contentWindow.audio?.state==="running"')
    await choose('station')
    await wheelStops()
    await until(
      'document.querySelector(\'iframe[title="Mixer"]\').contentWindow.audio.state==="suspended"',
    )
    await click('next', 1)
    await shot('map')
    // The browser dispatches click to the current handler on the reused button.
    // Hold through a change of subject, then through a return to the same one.
    const follow = async (route, name) => {
      await read(el(route) + '.click()')
      await until(doc + '.querySelector("h1").textContent.includes("' + name + '")')
      await at(1)
    }
    const consolePoint = await centre('terminal')
    const stillOnMap = async () => {
      await read(
        'new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve(true))))',
      )
      assert.equal(await read(stage + '.dataset.depth'), '1')
    }
    await mouse('mousePressed', ...consolePoint)
    await follow('route-0-1', 'Nova')
    await mouse('mouseReleased', ...consolePoint)
    await stillOnMap()
    await read(el('next') + '.focus()')
    const space = (type) =>
      send('Input.dispatchKeyEvent', {
        type,
        key: ' ',
        code: 'Space',
        windowsVirtualKeyCode: 32,
      })
    await space('keyDown')
    await follow('route-1-0', 'Desi')
    await follow('route-0-1', 'Nova')
    assert.equal(await read(doc + '.activeElement.id'), 'next')
    await space('keyUp')
    await stillOnMap()
    await follow('route-1-0', 'Desi')
    if (width > 600) {
      await read(
        '(()=>{const win=' + frame +
          '.contentWindow;const observer=new win.MutationObserver(()=>{if(win.document.getElementById("rider")){win.rideSeen=true;observer.disconnect()}});observer.observe(win.document.querySelector("main"),{childList:true})})()',
      )
    }
    const [x, y] = await position(.65, .5)
    await mouse('mousePressed', x, y)
    await mouse('mouseReleased', x, y)
    if (width > 600) await until(frame + '.contentWindow.rideSeen===true')
    await until(doc + '.querySelector("h1").textContent.includes("Nova")')
    await at(1)
    await click('next', 2)
    await type('command', 'log')
    await key('Enter', 13)
    await until(el('reply') + '.textContent.includes("Opened a map")')
    await shot('console')
    await type('command', 'open Astra')
    await key('Enter', 13)
    await until(el('command') + '.dataset.who==="Astra"')
    await at(2)
    await key('Escape', 27)
    await at(1)
  }
  assert.deepEqual(errors, [])
  console.log('Studies passed', process.argv[5] ?? 'all', width, process.argv[3])
} finally {
  stop()
}
