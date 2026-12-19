// Run against the packed example through real input. Never attach to a user's session.
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { chromium } from '../../ops-bench/tests/browser.mjs'
const [binary, which = 'navigate'] = process.argv.slice(2)
assert(binary, 'Supply a Chromium executable')
const { open, stop, send, read, navigate, until, errors, click } = chromium(binary)
const mobile = which === 'touch',
  narrow = mobile || which === 'keys' || which === 'phone' || which === 'zoom'
const screen = (width, height) =>
  send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false })
const settled = () => until("document.querySelector('main')?.dataset.settled==='true'")
const mode = () => read("document.querySelector('main').dataset.mode")
const frame = () =>
  read('new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(()=>resolve(true))))')
async function box(id) {
  return await read(
    `(()=>{const el=document.getElementById('${id}'),r=el.getBoundingClientRect();const x=r.x+r.width/2,y=r.y+r.height/2;return {x,y,w:r.width,h:r.height,hit:el.contains(document.elementFromPoint(x,y)),value:el.getAttribute('aria-valuenow')}})()`,
  )
}
async function mouse(type, x, y, buttons = 0) {
  await send('Input.dispatchMouseEvent', {
    type,
    x,
    y,
    button: type === 'mouseMoved' && !buttons ? 'none' : 'left',
    buttons,
    clickCount: 1,
  })
}
async function key(key, modifiers = 0) {
  const vk = {
    ArrowRight: 39,
    ArrowLeft: 37,
    ArrowDown: 40,
    ArrowUp: 38,
    Tab: 9,
    Home: 36,
    End: 35,
    Escape: 27,
    Enter: 13,
    ' ': 32,
  }[key]
  for (const type of ['keyDown', 'keyUp']) {
    await send('Input.dispatchKeyEvent', {
      type,
      key,
      code: key === ' ' ? 'Space' : key,
      windowsVirtualKeyCode: vk,
      modifiers,
      text: key === 'Enter' && type === 'keyDown' ? String.fromCharCode(13) : '',
    })
  }
}
async function hit(id) {
  const { x, y, hit } = await box(id)
  assert(hit, id + ' must be reachable')
  await mouse('mouseMoved', x, y)
  await mouse('mousePressed', x, y, 1)
  await mouse('mouseReleased', x, y)
}
async function drag(id, dx, dy, cancel = false) {
  const { x, y, hit } = await box(id)
  assert(hit, id + ' must be reachable')
  if (mobile) {
    const touch = (type, x, y) =>
      send('Input.dispatchTouchEvent', {
        type,
        touchPoints: x === undefined ? [] : [{ x, y, id: 1 }],
      })
    await touch('touchStart', x, y)
    await touch('touchMove', x + dx, y + dy)
    await frame()
    await touch(cancel ? 'touchCancel' : 'touchEnd')
  } else {
    await mouse('mousePressed', x, y, 1)
    await mouse('mouseMoved', x + dx, y + dy, 1)
    await frame()
    if (cancel) await key('Escape')
    await mouse('mouseReleased', x + dx, y + dy)
  }
  await frame()
}
const close = (a, b, limit = .1) => assert(Math.abs(a - b) < limit, `${a} vs ${b}`)
async function snapshot(label) {
  if (!process.env.LORIEN_FRAMES) return
  writeFileSync(
    new URL('../target/' + which + '-' + label + '.png', import.meta.url),
    Buffer.from((await send('Page.captureScreenshot', { format: 'png' })).data, 'base64'),
  )
}
async function navigation() {
  const before = await box('middle')
  await drag('middle', 57, 0)
  close((await box('middle')).x, before.x + 57)
  const curve = await box('start')
  await drag('start', -35, 0)
  close((await box('start')).x, curve.x - 35)
  const shifted = await box('middle')
  await drag('middle', -65, 0, true)
  assert.deepEqual(await box('middle'), shifted)
  await hit('ember')
  await settled()
  assert.equal(await mode(), 'voice')
  assert.equal(await read('document.activeElement.id'), 'note-1-0')
  await hit('flat')
  await settled()
  const note = await box('note-1-1')
  await drag('note-1-1', 42, 0)
  const placed = await box('note-1-1')
  close(placed.x, note.x + 42, .5)
  assert.notEqual(placed.value, note.value)
  await hit('round')
  await settled()
  assert.equal((await box('note-1-1')).value, placed.value)
  await snapshot('loop')
  await key('Escape')
  await settled()
  assert.equal(await read('document.activeElement.id'), 'ember')
  assert.deepEqual(await box('middle'), shifted)
  await key('Escape')
  await settled()
  assert.equal(await mode(), 'dot')
  const gathered = await box('middle')
  for (const id of ['note-0-0', 'note-1-2', 'start', 'end', 'tide', 'ember']) {
    const piece = await box(id)
    close(piece.x, gathered.x)
    close(piece.y, gathered.y)
  }
  await hit('middle')
  await settled()
  assert.equal(await mode(), 'mix')
  await hit('ember')
  await settled()
  assert.equal((await box('note-1-1')).value, placed.value)
  console.log('Pointer, cancel, curve, line → loop, gather and re-entry', note.value, placed.value)
}
async function touch() {
  await hit('flat')
  await settled()
  const mixNote = await box('note-0-1')
  await drag('note-0-1', 18, 0)
  close((await box('note-0-1')).x, mixNote.x + 18, .6)
  assert.equal(await mode(), 'mix')
  await hit('undo')
  await frame()
  const initial = await box('middle')
  await drag('middle', 0, 32, true)
  assert.deepEqual(await box('middle'), initial)
  await drag('middle', 0, 32)
  close((await box('middle')).y, initial.y + 32, .5)
  const { x, y } = await box('tide')
  await send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y, id: 1 }] })
  await send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] })
  await settled()
  await frame()
  assert.equal(await mode(), 'voice')
  await click('#flat')
  await settled()
  const note = await box('note-0-1')
  await drag('note-0-1', 18, 0)
  close((await box('note-0-1')).x, note.x + 18, .5)
  const pitch = await read("document.getElementById('note-0-1').getAttribute('aria-valuetext')")
  await drag('note-0-1', 0, -36)
  assert.notEqual(
    await read("document.getElementById('note-0-1').getAttribute('aria-valuetext')"),
    pitch,
  )
  close((await box('note-0-1')).x, note.x + 18, .5)
  await screen(844, 390)
  await frame()
  assert.equal(await mode(), 'voice')
  for (let j = 0; j < 3; j++) assert((await box('note-0-' + j)).hit)
  console.log('Touch cancel, mix, enter, reposition and rotate')
}
async function keys() {
  await key('Tab')
  assert.equal(await read('document.activeElement.id'), 'back')
  await key('Tab')
  await key('Tab')
  assert.equal(await read('document.activeElement.id'), 'tide')
  await key('Enter')
  await settled()
  assert.equal(await read('document.activeElement.id'), 'note-0-0')
  const before = await box('note-0-0')
  const name = await read("document.getElementById('note-0-0').getAttribute('aria-valuetext')")
  await key('ArrowRight')
  await frame()
  assert.equal(Number((await box('note-0-0')).value), Number(before.value) + 25)
  await key('ArrowUp')
  await frame()
  assert.notEqual(
    await read("document.getElementById('note-0-0').getAttribute('aria-valuetext').split(' ')[0]"),
    name.split(' ')[0],
  )
  await key('Escape')
  await settled()
  await key('Tab')
  assert.equal(await read('document.activeElement.id'), 'middle')
  const prev = await box('middle')
  await key('ArrowDown')
  await frame()
  assert((await box('middle')).y > prev.y)
  await key('Escape')
  await settled()
  assert.equal(await mode(), 'dot')
  await key('Enter')
  await settled()
  assert.equal(await mode(), 'mix')
  await snapshot('keyboard')
  console.log('Keyboard only, reduced motion, pitch, time, return focus, mix and gathering')
}
async function reversal() {
  const start = await box('middle')
  await hit('tide')
  await until(`document.querySelector('#middle').getBoundingClientRect().x>${start.x + 70}`)
  assert.equal(await read('document.querySelector("main").dataset.settled'), 'false')
  const between = await box('middle')
  await key('Escape')
  await frame()
  const back = await box('middle')
  assert(back.x > start.x + 20 && back.x < start.x + 420)
  await settled()
  assert.deepEqual(await box('middle'), start)
  await snapshot('returned')
  console.log('Interior reversal', start.x, between.x, back.x, (await box('middle')).x)
}
async function follow() {
  const third = 'note-1-2'
  const { x, y, value } = await box(third)
  await mouse('mousePressed', x, y, 1)
  await mouse('mouseReleased', x, y)
  await settled()
  assert.equal(await mode(), 'voice')
  assert.equal(await read('document.activeElement.id'), third)
  await key('ArrowLeft')
  await frame()
  assert.equal(Number((await box(third)).value), Number(value) - 25)
  await key('Escape')
  await settled()
  assert.equal(await read('document.activeElement.id'), third, 'return to the point of entry')
  await key('Enter')
  await settled()
  assert.equal(await read('document.activeElement.id'), third)
  console.log('Enter on the third mark, edit, return through the same mark')
}

// Enter on one mark, inspect another and edit a third. These are three
// distinct places, even after the layout turns through ninety degrees.
async function retrace() {
  const [a, b, c] = ['note-0-2', 'note-0-1', 'note-0-0']
  const land = async (view, id) => {
    await settled()
    assert.equal(await mode(), view)
    assert.equal(await read('document.activeElement.id'), id)
    assert((await box(id)).hit)
  }
  await hit(a)
  await land('voice', a)
  await hit(b)
  await land('detail', b)
  await key('Enter')
  await land('sources', b)
  await hit(c)
  const value = Number((await box(c)).value)
  await key('ArrowRight')
  await frame()
  await screen(390, 844)
  await frame()
  await key('Escape')
  await land('detail', b)
  await key('Escape')
  await land('voice', b)
  await key('Escape')
  await land('mix', a)
  assert.equal(Number((await box(c)).value), value + 25)
  await hit('tide')
  await settled()
  await key('Escape')
  await land('mix', 'tide')
  console.log('Entry, inspection and contributor kept separate across a resize and a fresh trip')
}

const noteText = (id) =>
  read("document.getElementById('" + id + "').getAttribute('aria-valuetext')")
async function overview() {
  await hit('flat')
  await settled()
  for (const i of [0, 1]) {
    const id = 'note-' + i + '-0'
    const a = await box(id), b = await box('note-' + i + '-2')
    await drag(id, b.x - a.x + 10, 2)
    assert.equal(await mode(), 'mix')
    assert(Number((await box(id)).value) > Number(b.value), 'must pass the other two notes')
    await key('Home')
    await frame()
    assert.equal((await box(id)).value, '0')
    await key('End')
    await frame()
    assert.equal((await box(id)).value, '1000')
  }
  await snapshot('ends')
  await key('Enter')
  await settled()
  await key('Enter')
  await settled()
  assert.equal(await mode(), 'detail')
  await snapshot('seam')
  await key('Escape')
  await settled()
  await key('Escape')
  await settled()
  await hit('undo')
  await frame()
  assert.equal((await box('note-1-0')).value, '0')
  await hit('note-0-1')
  await settled()
  assert.equal(await mode(), 'voice')
}
async function pitch() {
  const bent = await box('note-0-1')
  await send('Input.dispatchMouseEvent', {
    type: 'mousePressed',
    button: 'left',
    buttons: 1,
    x: bent.x,
    y: bent.y,
    modifiers: 8,
  })
  await mouse('mouseMoved', bent.x, bent.y - 18, 1)
  await mouse('mouseReleased', bent.x, bent.y - 18)
  await frame()
  assert((await noteText('note-0-1')).startsWith('C4'))
  assert.equal((await box('note-0-1')).value, bent.value)
  await hit('undo')
  await frame()
  await hit('tide')
  await settled()
  await hit('flat')
  await settled()
  const id = 'note-0-1', { x, y, value } = await box(id)
  await mouse('mousePressed', x, y, 1)
  for (
    const [up, pitch] of [[7, 'A3'], [10, 'A3'], [13, 'C4'], [8, 'C4'], [10, 'C4'], [5, 'A3'], [
      36,
      'D4',
    ]]
  ) {
    await mouse('mouseMoved', x + 3, y - up, 1)
    await frame()
    assert.equal((await box(id)).value, value, 'pitch moved the beat')
    assert((await noteText(id)).startsWith(pitch), 'pitch flutter at ' + up)
  }
  await snapshot('ladder')
  await key('Escape')
  await mouse('mouseReleased', x + 3, y - 36)
  await frame()
  assert((await noteText(id)).startsWith('A3'))
  await drag(id, 40, -24)
  assert((await noteText(id)).startsWith('A3'), 'timing changed pitch')
}
async function labels() {
  await hit('help')
  const check = async (label) => {
    await until("document.querySelector('#guide').getAnimations({subtree:true}).length===0")
    await frame()
    await snapshot(label)
    const labels = await read(`[...document.querySelectorAll('#guide span:not([hidden])')].map(el=>{
 const r=el.getBoundingClientRect()
 return {subject:el.dataset.for,text:el.innerText,x:r.x,y:r.y,w:r.width,h:r.height,inside:r.left>=0&&r.right<=innerWidth&&r.top>=0&&r.bottom<=innerHeight}
 })`)
    assert(labels.length >= 3)
    for (const [i, a] of labels.entries()) {
      assert(a.inside, JSON.stringify(a))
      for (const b of labels.slice(i + 1)) {
        assert(
          a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y,
          JSON.stringify([a, b]),
        )
      }
    }
    console.log(label, labels.map((l) => l.subject).join(' '))
  }
  await check('mix')
  for (const [w, h] of [[390, 844], [320, 568], [844, 390]]) {
    await screen(w, h)
    await frame()
    await check('width' + w)
  }
  await screen(390, 844)
  await frame()
  await hit('note-1-2')
  await settled()
  await hit('help')
  await check('voice')
  await hit('note-1-2')
  await settled()
  await hit('help')
  await check('detail')
  await key('Escape')
  assert.equal(await mode(), 'detail')
}
async function glide() {
  const start = await box('note-1-1')
  for (const cancel of [true, false]) {
    await mouse('mousePressed', 840, 446, 1)
    await mouse('mouseMoved', 840, 380, 1)
    await frame()
    const mid = await box('note-1-1')
    assert(Math.abs(mid.x - start.x) > 5, 'drag should move the camera before release')
    await mouse('mouseMoved', 840, 285, 1)
    if (cancel) await key('Escape')
    await mouse('mouseReleased', 840, 285)
    await settled()
    assert.equal(await mode(), cancel ? 'mix' : 'voice')
    if (cancel) close((await box('note-1-1')).x, start.x)
  }
  assert.equal(await read('document.querySelector("main").dataset.part'), '1')
  const id = 'note-1-1'
  const note = await box(id)
  const y = note.y + 43
  await mouse('mousePressed', note.x, y, 1)
  await mouse('mouseMoved', note.x, y - 164, 1)
  await frame()
  await mouse('mouseReleased', note.x, y - 164)
  await settled()
  assert.equal(await mode(), 'detail')
  assert.equal(await read('document.activeElement.id'), id)
  await key('Escape')
  await settled()
  close((await box(id)).x, note.x)
  await mouse('mousePressed', 570, 240, 1)
  await mouse('mouseMoved', 570, 400, 1)
  await mouse('mouseReleased', 570, 400)
  await settled()
  assert.equal(await mode(), 'mix')
}
async function seam() {
  await hit('tide')
  await settled()
  await key('Home')
  await frame()
  const first = await box('note-0-0'), last = await box('note-0-2')
  await drag('note-0-0', last.x - first.x, last.y - first.y)
  assert.equal(
    (await box('note-0-0')).value,
    last.value,
    'Crossing the loop seam reaches the beat under the pointer',
  )
  await key('Home')
  await hit('flat')
  await settled()
  const a = await box('note-0-0'), b = await box('note-0-2')
  await drag('note-0-0', b.x - a.x, b.y - a.y)
  assert.equal(
    (await box('note-0-0')).value,
    b.value,
    'The open line also lets two notes share one onset',
  )
  console.log('Loop seam wraps to the preceding beat, open span allows a long move')
}

async function interrupt() {
  const start = await box('middle')
  await hit('tide')
  await until(`document.querySelector('#middle').getBoundingClientRect().x>${start.x + 40}`)
  assert.equal(await read("document.querySelector('main').dataset.settled"), 'false')
  await hit('help')
  await settled()
  assert.equal(await read('document.activeElement.id'), 'help', 'Later input owns focus')
  await key('Escape')
  assert.equal(await read("document.querySelector('#guide').dataset.open"), 'false')
  await key('Escape')
  await settled()
  assert.equal(await mode(), 'mix')
  console.log('The last input keeps focus through a camera move')
}
// Drive the existing controls with the page clock stopped between frames.
// A new edit before landing must retire the old selection.
async function resume() {
  for (const id of ['launcher', 'expand']) {
    await hit(id)
    await until("document.querySelector('#margin').dataset.settled==='true'")
  }
  await send('Input.insertText', { text: 'Keep this backwards.' })
  await read(`(()=>{
    const queue=[], original=window.requestAnimationFrame
    let now=performance.now()
    window.requestAnimationFrame=fn=>queue.push(fn)
    performance.now=()=>now
    window.clock={
      tick(ms){now+=ms;queue.shift()(now)},
      restore(){window.requestAnimationFrame=original;delete performance.now;delete window.clock}
    }
  })()`)
  const record = () =>
    read(`(()=>{
    const d=document.getElementById('draft')
    return [d.value,d.selectionStart,d.selectionEnd,d.selectionDirection,document.activeElement.id]
  })()`)
  try {
    const [mid, reverse] = await read(`(()=>{
      const el=id=>document.getElementById(id)
      el('draft').setSelectionRange(5,9,'backward')
      el('tuck').click()
      clock.tick(205)
      const mid=el('sheet').getBoundingClientRect().x
      el('peek').click()
      clock.tick(0)
      const reverse=el('sheet').getBoundingClientRect().x
      clock.tick(410)
      return [mid,reverse]
    })()`)
    assert(mid > 800 && mid < 1140)
    assert.equal(mid, reverse)
    assert.deepEqual(await record(), ['Keep this backwards.', 5, 9, 'backward', 'draft'])
    await key('ArrowRight', 8)
    assert.deepEqual((await record()).slice(1, 3), [6, 9])
    await read(`(()=>{
      const el=id=>document.getElementById(id)
      el('tuck').click()
      clock.tick(410)
      el('peek').click()
      clock.tick(205)
      el('draft').focus()
      el('draft').setSelectionRange(0,0)
    })()`)
    await send('Input.insertText', { text: '!' })
    const edited = await record()
    assert.deepEqual(edited.slice(0, 3), ['!Keep this backwards.', 1, 1])
    await read('clock.tick(410)')
    assert.deepEqual(await record(), edited, 'a newer edit owns the caret')
    console.log('Reversal, backward selection, fresh caret', mid, reverse, edited)
  } finally {
    await read('clock.restore()')
  }
}

// While the sheet is moving, a caller may move a selection using the
// platform text API without sending a key or typing. The new place wins.
async function multiline() {
  for (const id of ['launcher', 'expand']) {
    await hit(id)
    await until("document.querySelector('#margin').dataset.settled==='true'")
  }
  const words = 'First line.\nSecond line.\nLast line.'
  await send('Input.insertText', { text: words })
  const range = () =>
    read(`(()=>{
    const d=document.getElementById('draft')
    return [d.value,d.selectionStart,d.selectionEnd,d.selectionDirection,document.activeElement.id]
  })()`)
  await read(`document.getElementById('draft').setSelectionRange(5,19,'backward')`)
  const before = await range()
  assert.deepEqual(before, [words, 5, 19, 'backward', 'draft'])
  const land = () => until("document.querySelector('#margin').dataset.settled==='true'")
  await hit('tuck')
  await land()
  await hit('peek')
  await land()
  assert.deepEqual(await range(), before)
  await key('ArrowRight', 8)
  assert.deepEqual((await range()).slice(1, 4), [6, 19, 'backward'])
  await hit('tuck')
  await land()
  await read(`(()=>{
    const d=document.getElementById('draft')
    document.getElementById('peek').click()
    d.focus({preventScroll:true})
    d.setSelectionRange(2,2,'none')
  })()`)
  const fresh = await range()
  assert.deepEqual(fresh.slice(1, 3), [2, 2])
  await land()
  assert.deepEqual(await range(), fresh, 'caret moved without typing during return')
  await hit('tuck')
  await land()
  await read(`(()=>{
    document.getElementById('peek').click()
    document.getElementById('help').focus()
  })()`)
  await land()
  assert.equal(await read('document.activeElement.id'), 'help', 'return stole a newer focus choice')
  console.log('Multiline selection returned backwards, then a new caret and a new focus won')
}

// Keep a pushed sheet beside the work right up to the last subpixel.
// A failed frame used to strand the scheduler with no further frame queued.
async function pushed() {
  for (const id of ['launcher', 'expand']) {
    await hit(id)
    await until("document.querySelector('#margin').dataset.settled==='true'")
  }
  for (const [w, h] of [[1920, 740], [390, 844]]) {
    await screen(w, h)
    await frame()
    const [middle, end, back] = await read(`(()=>{
      const el=id=>document.getElementById(id)
      const queue=[], original=window.requestAnimationFrame
      let time=performance.now()
      const tick=ms=>{
        time+=ms
        const fn=queue.shift()
        if(!fn)throw Error('No frame at '+ms)
        fn(time)
        const a=el('work').getBoundingClientRect(), b=el('sheet').getBoundingClientRect()
        return [innerWidth<740?a.bottom-b.top:a.right-b.left,a.width,a.height,el('margin').dataset.settled]
      }
      window.requestAnimationFrame=fn=>queue.push(fn)
      performance.now=()=>time
      try{
        el('tuck').click()
        const mid=tick(205)
        tick(204.975)
        const end=tick(.025)
        el('peek').click()
        return [mid,end,tick(411)]
      }finally{
        window.requestAnimationFrame=original
        delete performance.now
      }
    })()`)
    close(middle[0], 0, .02)
    assert.equal(middle[3], 'false')
    assert.deepEqual(end.slice(1), [w, h, 'true'])
    close(back[0], 0, .02)
    assert.equal(back[3], 'true')
    assert(back[1] < w || back[2] < h)
  }
  console.log('Shared edge, subpixel tuck and next return at 1920 and 390')
}

// Force a frame within half a millisecond of the end. The CSSOM may
// serialise its width as 1140px while layout is still one subpixel short.
async function precision() {
  for (const id of ['launcher', 'expand']) {
    await hit(id)
    await until("document.querySelector('#margin').dataset.settled==='true'")
  }
  const [near, final] = await read(`(()=>{
    const queue=[]
    const start=performance.now()
    const original=window.requestAnimationFrame
    window.requestAnimationFrame=fn=>queue.push(fn)
    performance.now=()=>start
    const measure=()=>[work.style.width,work.getBoundingClientRect().width]
    const work=document.querySelector('#work')
    try{
      document.getElementById('push').click()
      queue.shift()(start+409.5)
      const near=measure()
      queue.shift()(start+410)
      return [near,measure()]
    }finally{
      window.requestAnimationFrame=original
      delete performance.now
    }
  })()`)
  console.log('Subpixel landing', near, final)
  assert(near[1] < 1140)
  assert.equal(final[1], 1140)
}

async function recovery() {
  assert.equal(await read("document.querySelector('main').dataset.renderer"), 'webgpu')
  await hit('ember')
  await settled()
  await key('ArrowRight')
  await frame()
  const before = await box('note-1-0')
  await read('window.duetDevice.destroy()')
  await until("document.querySelector('main').dataset.renderer==='canvas'")
  await frame()
  assert.deepEqual(await box('note-1-0'), before)
  assert.equal(await read('document.activeElement.id'), 'note-1-0')
  assert(
    await read(
      "document.querySelector('#ink').getContext('2d').getImageData(0,0,1140,600).data.some(v=>v)",
    ),
  )
  await key('ArrowLeft')
  await frame()
  assert.equal(Number((await box('note-1-0')).value), Number(before.value) - 25)
  console.log(
    'Device loss retained subject, geometry and focus. Canvas painted and accepted the next edit.',
  )
}

async function annotations() {
  const dock = async () => {
    await until("document.querySelector('#margin').dataset.settled==='true'")
    await frame()
  }
  const button = async (id) => {
    await hit(id)
    await dock()
  }
  const record = () =>
    read(
      "(()=>{let d=document.querySelector('#draft');return [d.value,d.selectionStart,d.selectionEnd,d.selectionDirection,document.activeElement.id]})()",
    )
  const boxes = () =>
    read(
      "['work','sheet','launcher'].map(id=>{let r=document.getElementById(id).getBoundingClientRect();return [r.x,r.y,r.width,r.height]})",
    )
  const original = await boxes()
  await button('launcher')
  await button('pick')
  assert.equal(await read("document.querySelector('main').dataset.picking"), 'true')
  await button('note-0-1')
  assert.equal(await mode(), 'mix')
  assert.equal(await read('document.activeElement.id'), 'draft')
  assert.match(await read("document.getElementById('target').textContent"), /^Tide/)
  await send('Input.insertText', { text: 'Keep this backwards.' })
  await read("document.getElementById('draft').setSelectionRange(5,9,'backward')")
  const selection = ['Keep this backwards.', 5, 9, 'backward', 'draft']
  assert.deepEqual(await record(), selection)
  await snapshot('marked')
  await button('expand')
  assert.deepEqual(await record(), selection)
  const reserved = await boxes()
  assert.deepEqual(reserved[2], original[2])
  const axis = Number(narrow)
  close(reserved[0][axis + 2], reserved[1][axis], .51)
  await snapshot('push')
  await button('push')
  assert.deepEqual((await boxes())[0], original[0])
  assert.deepEqual(await record(), selection)
  await button('tuck')
  close((await boxes())[0][2], original[0][2])
  await button('peek')
  assert.deepEqual(await record(), selection)
  await button('push')
  await button('keep')
  assert.equal((await record())[0], '')
  assert.equal(
    await read("document.querySelector('.entry').lastChild.textContent"),
    'Keep this backwards.',
  )
  await snapshot('kept')
  await click('.entry')
  await settled()
  assert.equal(await mode(), 'voice')
  assert.equal(await read('document.activeElement.id'), 'note-0-1')
  await key('ArrowRight')
  await frame()
  const moved = (await box('note-0-1')).value
  await click('.entry')
  await settled()
  assert.equal(await read('document.activeElement.id'), 'note-0-1')
  assert.equal((await box('note-0-1')).value, moved)
  await click('#kept section button:last-child')
  assert.equal(await read("document.querySelectorAll('.entry').length"), 0)
  await button('launcher')
  await hit('back')
  await settled()
  await hit('back')
  await settled()
  assert.equal(await mode(), 'dot')
  close((await box('receipt')).w, 0)
  await hit('middle')
  await settled()
  assert((await box('receipt')).w > 10)
  await click('#receipt button')
  await button('launcher')
  await button('expand')
  assert.equal(await read("document.querySelectorAll('.entry').length"), 1)
  console.log(
    'Mark, selection, push, float, tuck, keep, follow edited note, remove and undo',
    reserved,
  )
}

async function crowded() {
  await hit('tide')
  await settled()
  await hit('flat')
  await settled()
  await read("document.getElementById('note-0-1').focus()")
  await key('Home')
  await frame()
  const a = await box('note-0-0'), b = await box('note-0-1')
  assert(a.hit && b.hit, 'Both neighbouring notes must be reachable ' + JSON.stringify([a, b]))
  await hit('round')
  await settled()
  for (const [j, k] of [[0, 'Home'], [2, 'End']]) {
    await read("document.getElementById('note-0-" + j + "').focus()")
    await key(k)
  }
  await frame()
  for (const id of ['note-0-0', 'note-0-1', 'note-0-2']) assert((await box(id)).hit, id)
  await key('Escape')
  await settled()
  for (const id of ['middle', 'tide', 'note-0-0', 'note-0-1', 'note-0-2']) {
    assert((await box(id)).hit, id)
  }
  await snapshot('seam')
  await navigate('Page.reload', {})
  await settled()
  for (const j of [0, 1, 2]) {
    const a = await box('note-0-' + j)
    assert(a.hit)
    assert.equal(a.value, j === 2 ? '1000' : '0')
  }
  await read("document.getElementById('note-0-1').focus()")
  await key('Enter')
  await settled()
  assert.equal(await read('document.activeElement.id'), 'note-0-1')
  console.log('Endpoints and neighbours separately targetable')
}
async function reload() {
  await hit('ember')
  await settled()
  await key('ArrowRight')
  await frame()
  const a = await box('note-1-0')
  await hit('launcher')
  await until("document.querySelector('#margin').dataset.settled==='true'")
  await hit('pick')
  await frame()
  await hit('note-1-0')
  await until("document.querySelector('#margin').dataset.settled==='true'")
  await send('Input.insertText', { text: 'Keep a different contour.' })
  const subject = await read("document.querySelector('#target').textContent")
  const accelerated = await read("document.querySelector('main').dataset.renderer==='webgpu'")
  await navigate('Page.reload', {})
  await settled()
  const restored = async () => {
    assert.equal(await read("document.querySelector('#draft').value"), 'Keep a different contour.')
    assert.equal(await read("document.querySelector('#target').textContent"), subject)
    assert.equal((await box('note-1-0')).value, a.value)
  }
  await restored()
  // With reduced motion the score can settle before the adapter arrives.
  if (accelerated) {
    await until("document.querySelector('main').dataset.renderer==='webgpu'")
    await frame()
    await restored()
  }
  console.log('Reload kept words, edited position and subject')
}
async function blocked() {
  await hit('tide')
  await settled()
  const id = 'note-0-0'
  const before = await box(id)
  await key('ArrowRight')
  await frame()
  assert.notEqual((await box(id)).value, before.value)
  const warning = () => read("document.querySelector('#storage')?.textContent || ''")
  assert(
    await read(
      "document.getElementById('storage').getBoundingClientRect().width>10 && document.documentElement.scrollWidth<=innerWidth",
    ),
  )
  assert.match(
    await warning(),
    /until reload/,
    'Storage refusal must be visible when the first edit fails',
  )
  await hit('launcher')
  await until("document.querySelector('#margin').dataset.settled==='true'")
  await hit('write')
  await until("document.querySelector('#margin').dataset.settled==='true'")
  await send('Input.insertText', { text: 'Keep me even with no storage.' })
  await hit('keep')
  assert.equal(
    await read("document.querySelector('.entry').lastChild.textContent"),
    'Keep me even with no storage.',
  )
  assert.match(await warning(), /until reload/)
  assert.equal(await read('sessionStorage.length'), 0)
  console.log('No session storage · warning and local editing intact')
}
async function selection() {
  const done = () => until("document.querySelector('#margin').dataset.settled==='true'")
  await hit('launcher')
  await done()
  await hit('pick')
  await done()
  await hit('ember')
  await done()
  await settled()
  assert.equal(await mode(), 'mix', 'Marking a name must not enter it')
  assert.equal(await read('document.activeElement.id'), 'draft')
  console.log('A mark stays a mark')
}

async function widths() {
  for (const width of [320, 344, 375, 390, 530, 531, 740, 768, 1280]) {
    await screen(width, 568)
    await frame()
    const button = await box('round'), feedback = await box('launcher')
    assert(
      button.x + button.w / 2 <= feedback.x - feedback.w / 2,
      'Loop/launcher collision at ' + width,
    )
    assert.equal(await read('document.scrollingElement.scrollWidth'), width)
    for (
      const id of ['flat', 'play', 'middle', 'tide', 'ember', 'start', 'end', 'help', 'launcher']
    ) assert((await box(id)).hit, id + ' unreachable at ' + width)
  }
  console.log('9 widths · Loop, launcher, fit and hit')
}

async function division() {
  const cursor = (selector) =>
    read("getComputedStyle(document.querySelector('" + selector + "')).cursor")
  const neutral = async () => {
    for (const target of ['main', '#tide', '#ember']) {
      assert.equal(await cursor(target), 'default', target)
    }
  }
  await neutral()
  const pose = await read("document.querySelector('main').getBoundingClientRect().height")
  const span = Math.min(.34 * pose, 210)
  await mouse('mousePressed', 270, 220, 1)
  for (const percent of [82, 60, 42, 31, 25, 18, 11, 0, 18, 25, 42, 60, 100]) {
    await mouse('mouseMoved', 270, 220 + span * (1 - percent / 100), 1)
    await frame()
    const r = await box('note-0-1')
    if (percent === 25) assert(Math.hypot(r.x - 570, r.y - 366) < 45)
    await snapshot('step' + percent)
  }
  await mouse('mouseReleased', 270, 220)
  await settled()
  assert.equal(await mode(), 'mix')
  await hit('tide')
  await settled()
  await neutral()
  await hit('note-0-1')
  await settled()
  await neutral()
  await key('Escape')
  await settled()
  await key('Escape')
  await settled()
  await key('Escape')
  await settled()
  assert.equal(await cursor('#middle'), 'default')
  await screen(390, 844)
  await frame()
  const { x, y } = await box('middle')
  await mouse('mousePressed', x, y, 1)
  await mouse('mouseMoved', x, y - 53, 1)
  await frame()
  const a = await box('note-0-1'), b = await box('note-1-1')
  assert(a.y < y - 8 && b.y > y + 8)
  await snapshot('upright')
  await key('Escape')
  await mouse('mouseReleased', x, y - 53)
  await settled()
  assert.equal(await mode(), 'dot')
  close((await box('note-0-1')).y, y)
  await mouse('mousePressed', x, y, 1)
  await mouse('mouseMoved', x, y - 176, 1)
  await mouse('mouseReleased', x, y - 176)
  await settled()
  assert.equal(await mode(), 'mix')
  console.log('Ordinary cursor at all depths, reversible division under the pointer')
}
async function approach() {
  const id = 'note-0-1', origin = await box(id)
  const near = origin.y + 34
  const far = (await box('note-0-0')).y + 50
  const sample = async (y, label) => {
    await mouse('mousePressed', origin.x, y, 1)
    await mouse('mouseMoved', origin.x, y - 55, 1)
    await frame()
    const quarter = await box(id)
    await mouse('mouseMoved', origin.x, y - 105, 1)
    await frame()
    const middle = await box(id)
    await snapshot(label)
    await mouse('mouseMoved', origin.x, y - 55, 1)
    await frame()
    const reversed = await box(id)
    close(reversed.x, quarter.x)
    close(reversed.y, quarter.y)
    await key('Escape')
    await mouse('mouseReleased', origin.x, y - 55)
    await settled()
    close((await box(id)).x, origin.x)
    close((await box(id)).y, origin.y)
    return { quarter, middle }
  }
  const a = await sample(near, 'near'), b = await sample(far, 'far')
  console.log('Same note, near / far', origin.y, a.quarter.x, a.middle.y, b.middle.y)
  assert(Math.abs(a.middle.y - b.middle.y) > 22, 'cursor did not affect the path')
  assert(Math.abs(a.quarter.x - origin.x) < 40, 'slid away from pointer')
  assert(Math.abs(a.middle.y - origin.y) > 5, 'no vertical arc')
}
// An input can arrive just before every paint, leaving the previous
// camera target no frame of its own. The view must still make progress.
async function continuousWheel() {
  const delta = await read(`new Promise(resolve=>{
    const note=document.querySelector('#note-0-1')
    const r=note.getBoundingClientRect()
    let count=0
    function turn(){
      if(count++===18){
        resolve(note.getBoundingClientRect().x-r.x)
        return
      }
      requestAnimationFrame(turn)
      note.dispatchEvent(new WheelEvent('wheel',{clientX:r.x+22,clientY:r.y+22,deltaY:-6,bubbles:true,cancelable:true}))
    }
    requestAnimationFrame(turn)
  })`)
  console.log('Continuous roll, travel while still turning', delta)
  assert(delta > 10, 'Pending input restarted the camera before every frame')
  await settled()
  assert.equal(await mode(), 'voice')
  assert.equal(await read('document.activeElement.id'), 'note-0-1')
}
// No pointer movement, no gaps between wheel events, no new click.
async function through() {
  const start = await box('note-0-1')
  // Measure where the same screen point lands after entering Tide.
  await hit('note-0-1')
  await settled()
  const distances = await Promise.all([0, 1, 2].map(async (j) => {
    const p = await box('note-0-' + j)
    return Math.hypot(p.x - start.x, p.y - start.y)
  }))
  const closest = distances.indexOf(Math.min(...distances))
  await key('Escape')
  await settled()
  const travel = async (deltaY, goal) => {
    const seen = await read(`new Promise(resolve=>{
 const stage=document.querySelector('main'), x=${start.x},y=${start.y}
 // Model wheel latching. The original event target moves away.
 const target=document.elementFromPoint(x,y)
 const modes=[stage.dataset.mode]
 let count=0
 function tick(){
  const mode=stage.dataset.mode
  if(modes.at(-1)!==mode)modes.push(mode)
  if(mode===${JSON.stringify(goal)} || count++>140) return resolve(modes)
  target.dispatchEvent(new WheelEvent('wheel',{clientX:x,clientY:y,deltaY:${deltaY},bubbles:true,cancelable:true}))
  requestAnimationFrame(tick)
 }
 requestAnimationFrame(tick)
 })`)
    console.log('Stationary pointer', seen)
    await settled()
    return seen
  }
  assert.deepEqual(await travel(-14, 'sources'), ['mix', 'voice', 'detail', 'sources'])
  assert.equal(await read('document.activeElement.id'), 'note-0-' + closest)
  await snapshot('inside')
  assert.deepEqual(await travel(14, 'mix'), ['sources', 'detail', 'voice', 'mix'])
  assert.equal(await read('document.activeElement.id'), 'note-0-1', 'wheel entry survives latching')
  close((await box('note-0-1')).x, start.x)
}
// The inspected time window and the edited onset need not coincide.
// Cancelling a source drag has to restore both, including the waveform.
async function sourceCancel() {
  const note = 'note-0-1'
  await hit(note)
  await settled()
  await key('Enter')
  await settled()
  const centre = await box(note)
  const clip = { x: 510, y: 240, width: 500, height: 240, scale: 1 }
  const ink = async () => (await send('Page.captureScreenshot', { clip, format: 'png' })).data
  const original = await ink()
  await key('ArrowRight', 8)
  await frame()
  const shifted = await box(note)
  close(shifted.x - centre.x, 1140 / 16)
  const before = await ink()
  assert(before !== original, 'shift must change the sampled ink')
  await key('Enter')
  await settled()
  assert.equal(await mode(), 'sources')
  const start = await box(note)
  await drag(note, 80, 0, true)
  assert.deepEqual(await box(note), start)
  await key('Escape')
  await settled()
  assert.equal(await mode(), 'detail')
  const returned = await box(note)
  assert.equal(returned.value, shifted.value)
  close(returned.x, shifted.x)
  assert(await ink() === before, 'waveform moved in a cancelled edit')
  await key('Enter')
  await settled()
  await drag(note, 80, 0)
  const changed = await box(note)
  assert.notEqual(changed.value, start.value)
  await key('Escape')
  await settled()
  close((await box(note)).x, centre.x)
  assert.equal((await box(note)).value, changed.value)
  await hit('undo')
  await settled()
  close((await box(note)).x, shifted.x)
  assert.equal((await box(note)).value, shifted.value)
  await hit(note)
  await settled()
  const oldPitch = await noteText(note)
  await key('ArrowUp')
  await frame()
  assert.notEqual(await noteText(note), oldPitch)
  await key('Escape')
  await settled()
  close((await box(note)).x, shifted.x)
  await hit('undo')
  await settled()
  close((await box(note)).x, shifted.x)
  assert(await ink() === before, 'the edited pitch should undo without moving the time window')
  // Undo after leaving and re-entering the same note. A 20 ms move
  // leaves the old onset visible. A 100 ms move puts it out of reach.
  for (const [modifier, offset] of [[8, -1140 / 8], [0, 0]]) {
    await hit(note)
    await settled()
    assert.equal(await mode(), 'sources')
    await key('ArrowRight', modifier)
    await frame()
    assert.notEqual((await box(note)).value, shifted.value)
    for (const action of ['Escape', 'Escape', 'Enter']) {
      await key(action)
      await settled()
    }
    assert.equal(await mode(), 'detail')
    close((await box(note)).x, centre.x)
    await hit('undo')
    await settled()
    assert.equal((await box(note)).value, shifted.value)
    close((await box(note)).x, centre.x + offset)
  }
  console.log('Source cancellation, time commit, pitch and undo preserve the inspection window')
}

async function sources() {
  await hit('note-0-1')
  await settled()
  await key('Enter')
  await settled()
  const origin = await box('note-0-1')
  await mouse('mousePressed', 130, 400, 1)
  await mouse('mouseMoved', 130, 308, 1)
  await frame()
  await snapshot('parting')
  await key('Escape')
  await mouse('mouseReleased', 130, 308)
  await settled()
  close((await box('note-0-1')).x, origin.x)
  assert.equal(await read('document.activeElement.id'), 'note-0-1')
  await key('Enter')
  await settled()
  assert.equal(await mode(), 'sources')
  await snapshot('inside')
  for (const j of [0, 1, 2]) assert((await box('note-0-' + j)).hit)
  await hit('note-0-2')
  assert.equal(await read("document.querySelector('#curl').value"), '100')
  await hit('flat')
  await frame()
  assert.equal(await read("document.querySelector('#curl').value"), '0')
  await key('Escape')
  await settled()
  assert.equal(await mode(), 'detail')
  close((await box('note-0-1')).x, origin.x)
  assert.equal(await read('document.activeElement.id'), 'note-0-1')
  await hit('note-0-1')
  await settled()
  await hit('note-0-2')
  await frame()
  assert.equal(await read("document.querySelector('#curl').value"), '0')
  await hit('undo')
  await frame()
  assert.equal(await read("document.querySelector('#curl').value"), '100')
  await screen(390, 844)
  await frame()
  await snapshot('phone')
  const start = await box('note-0-1')
  await drag('note-0-1', 32, 0)
  close((await box('note-0-1')).x, start.x + 32, .5)
  const newValue = (await box('note-0-1')).value
  await key('Escape')
  await settled()
  assert.equal((await box('note-0-1')).value, newValue)
  close((await box('note-0-1')).x, 390 * .32)
  console.log('Opened contributors, muted one, returned to the same onset, revisited and undid')
}
async function smallWheel() {
  const id = 'note-0-1', origin = await box(id)
  const turn = (deltaY) =>
    send('Input.dispatchMouseEvent', {
      type: 'mouseWheel',
      x: origin.x,
      y: origin.y,
      deltaY,
      deltaX: 0,
    })
  await turn(-24)
  await until("document.querySelector('main').dataset.settled==='false'")
  await frame()
  const mid = await box(id)
  assert(Math.hypot(mid.x - origin.x, mid.y - origin.y) > .15, 'small roll did not move')
  await settled()
  assert.equal(await mode(), 'mix')
  close((await box(id)).x, origin.x)
  await turn(-64)
  await until("document.querySelector('main').dataset.settled==='false'")
  await key('Escape')
  await settled()
  assert.equal(await mode(), 'mix')
  close((await box(id)).x, origin.x)
  await turn(-120)
  await until("document.querySelector('main').dataset.mode==='voice'")
  await settled()
  assert.equal(await read('document.activeElement.id'), id)
  const beat = await box(id)
  const move = (deltaY) =>
    send('Input.dispatchMouseEvent', {
      type: 'mouseWheel',
      x: beat.x,
      y: beat.y,
      deltaY,
      deltaX: 0,
    })
  await move(-120)
  await until("document.querySelector('main').dataset.mode==='detail'")
  await move(64)
  await until("document.querySelector('main').dataset.mode==='voice'")
  await settled()
  const back = await box(id)
  close(beat.x, back.x)
  close(beat.y, back.y)
  assert.equal(back.value, origin.value)
  assert.equal(await read('document.activeElement.id'), id)
  await move(-84)
  await until("document.querySelector('main').dataset.settled==='false'")
  await move(84)
  await settled()
  assert.equal(await mode(), 'voice')
  close((await box(id)).x, beat.x)
  console.log(
    'Small roll, release, cancel, enter, reverse during settling and unwind before release',
  )
}
// Start on the actual closed page. Supply the rise and the whole coast,
// including the part that arrives after the animation has settled.
async function coast() {
  const x = which === 'coast' ? 230 : 900
  assert.equal(await mode(), 'dot')
  const flick = async (direction, goal) => {
    const { states, drift } = await read(`new Promise(resolve=>{
      const stage=document.querySelector('main')
      const states=[stage.dataset.mode]
      let index=0,landed=false,drift=false
      const rise=[8,35,77,128,156]
      function tick(){
        if(states.at(-1)!==stage.dataset.mode)states.push(stage.dataset.mode)
        if(landed && stage.dataset.settled!=='true')drift=true
        if(stage.dataset.mode===${
      JSON.stringify(goal)
    } && stage.dataset.settled==='true')landed=true
        if(index===86) return resolve({states,drift})
        const dy=rise[index]??Math.round(150*Math.exp(-(index-rise.length)/17))
        const x=${x},y=360
        document.elementFromPoint(x,y).dispatchEvent(new WheelEvent('wheel',{clientX:x,clientY:y,deltaY:dy*${direction},bubbles:true,cancelable:true}))
        index++
        requestAnimationFrame(tick)
      }
      requestAnimationFrame(tick)
    })`)
    await settled()
    console.log('Flick at', x, states, 'settled', await mode())
    assert.equal(drift, false, 'the camera moved again after landing')
    assert.equal(await mode(), goal)
    return states
  }
  assert.deepEqual(await flick(-1, 'mix'), ['dot', 'mix'])
  assert.equal(await read('document.activeElement.id'), 'middle')
  await snapshot('landing')
  // A fresh push at the same coordinates still enters the chosen part.
  await send('Input.dispatchMouseEvent', { type: 'mouseWheel', x, y: 360, deltaY: -120, deltaX: 0 })
  await until("document.querySelector('main').dataset.mode==='voice'")
  await settled()
  assert.equal(await read("document.querySelector('main').dataset.part"), x < 500 ? '0' : '1')
  assert.deepEqual(await flick(1, 'mix'), ['voice', 'mix'])
  assert.equal(await read('document.activeElement.id'), x < 500 ? 'tide' : 'ember')
}
async function wheel() {
  const turn = (deltaY) =>
    send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: 800, y: 360, deltaY, deltaX: 0 })
  await turn(-800)
  // 110 px of trailing motion used to carry this straight into a note.
  await turn(-76)
  await turn(-34)
  await until("document.querySelector('main').dataset.mode==='voice'")
  await settled()
  assert.equal(await mode(), 'voice', 'a large impulse and a small tail crossed two levels')
  assert.equal(await read("document.querySelector('main').dataset.part"), '1')
  await turn(90)
  await until("document.querySelector('main').dataset.mode==='mix'")
  await settled()
  assert.equal(await read('document.activeElement.id'), 'ember')
  console.log('Wheel entered the space under the pointer and returned')
}
async function balance() {
  const enter = async () => {
    await hit('note-0-1')
    await settled()
    await key('Enter')
    await settled()
    await key('Enter')
    await settled()
    assert.equal(await mode(), 'sources')
    assert.equal(await read('sources.length'), 0, 'navigation must stay silent')
  }
  await enter()
  await hit('play')
  await until('sources.length>0')
  await read('self.before=sources.at(-1).buffer.getChannelData(0).slice()')
  await hit('flat')
  await until('sources.length>1')
  const changed = await read('sources.at(-1).buffer.getChannelData(0).some((v,i)=>v!==before[i])')
  assert(changed, 'Mute left the mixed buffer unchanged')
  await hit('round')
  await until('sources.length>2')
  assert(await read('sources.at(-1).buffer.getChannelData(0).every((v,i)=>v===before[i])'))
  await hit('play')
  await until("sources.at(-1).context.state==='suspended'")
  await hit('flat')
  await frame()
  await navigate('Page.reload', {})
  await settled()
  await enter()
  assert.equal(await read("document.querySelector('#curl').value"), '0')
  console.log(
    'Real Web Audio, silent output: Mute changed the mix, Full restored every sample, reload kept the level',
  )
}
async function audio() {
  assert.equal(await read('self.sources.length'), 0)
  await hit('play')
  await until("document.querySelector('#play').getAttribute('aria-label')==='Pause'")
  const first = await read('sources[0].buffer.length')
  assert.equal(first, 96000)
  await until('sources[0].context.currentTime>0.2')
  await drag('middle', 60, 0)
  await until('sources.length>=2')
  assert(
    await read(
      'sources[0].buffer.getChannelData(0).some((x,i)=>sources.at(-1).buffer.getChannelData(0)[i]!==x)',
    ),
  )
  const count = await read('sources.length')
  await hit('round')
  await settled()
  assert.equal(await read('sources.length'), count)
  await hit('play')
  await until("sources.at(-1).context.state==='suspended'")
  const frames = await read('self.requests')
  await read(
    'new Promise(done=>{let n=8;function next(){if(!--n)done(true);else self.realFrame(next)}self.realFrame(next)})',
  )
  assert.equal(await read('self.requests'), frames)
  await hit('play')
  await until("document.querySelector('#play').getAttribute('aria-label')==='Pause'")
  await click('#back')
  await settled()
  await until("sources.at(-1).context.state==='suspended'")
  assert.equal(await mode(), 'dot')
  console.log(
    'Web Audio through zero gain · actual samples, mix edit, bend without resynthesis, paused silence, idle, gather',
  )
}

async function detail() {
  await hit('tide')
  await settled()
  await hit('note-0-1')
  await settled()
  assert.equal(await mode(), 'detail')
  assert.equal(await read('document.activeElement.id'), 'note-0-1')
  const selected = await box('note-0-1')
  const w = await read("document.querySelector('main').clientWidth")
  close(selected.x, .32 * w)
  await key('ArrowRight')
  await frame()
  close((await box('note-0-1')).x - selected.x, w / 160)
  assert.equal(await read("document.querySelector('#curl').value"), '2001')
  await snapshot('inside')
  await hit('round')
  await frame()
  assert.equal(await read("document.querySelector('#curl').value"), '2002')
  await key('Escape')
  await settled()
  assert.equal(await mode(), 'voice')
  assert.equal(await read('document.activeElement.id'), 'note-0-1')
  assert.match(await read("document.activeElement.getAttribute('aria-valuetext')"), /2[.]002 s/)
  await key('Escape')
  await settled()
  await hit('tide')
  await settled()
  await hit('note-0-1')
  await settled()
  assert.equal(await read("document.querySelector('#curl').value"), '2002')
  await key('Escape')
  await settled()
  console.log('Enter → 1 ms by key → 1 ms by pointer → return twice → 2.002 seconds')
}

try {
  await open()
  if (which === 'recovery') {
    await send('Page.addScriptToEvaluateOnNewDocument', {
      source: `
      const request=GPUAdapter.prototype.requestDevice
      GPUAdapter.prototype.requestDevice=async function(...args){
        return window.duetDevice=await request.apply(this,args)
      }
    `,
    })
  }
  if (which === 'blocked') {
    await send('Page.addScriptToEvaluateOnNewDocument', {
      source: `
      Storage.prototype.setItem=function(){throw new DOMException('Full','QuotaExceededError')}
    `,
    })
  }
  if (which === 'audio' || which === 'balance') {
    await send('Page.addScriptToEvaluateOnNewDocument', {
      source: `
 self.realFrame=requestAnimationFrame.bind(self)
 self.requests=0
 self.requestAnimationFrame=fn=>{self.requests++;return realFrame(fn)}
 self.sources=[]
 self.AudioContext=class extends AudioContext{
   constructor(...args){super(...args);this.mute=super.createGain();this.mute.gain.value=0;this.mute.connect(super.destination)}
   get destination(){return this.mute}
   createBufferSource(){const node=super.createBufferSource();sources.push(node);return node}
 }
 `,
    })
  }

  if (which === 'crowded' || which === 'blocked') await screen(320, 568)
  else if (narrow) await screen(390, 844)
  else await screen(1140, 740)
  if (mobile) await send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 2 })
  if (
    which === 'keys' || which === 'overview' || mobile ||
    [
      'blocked',
      'zoom',
      'widths',
      'phone',
      'crowded',
      'selection',
      'reload',
      'balance',
      'sourceCancel',
      'retrace',
      'coastQuiet',
    ].includes(
      which,
    )
  ) {
    await send('Emulation.setEmulatedMedia', {
      features: [{ name: 'prefers-reduced-motion', value: 'reduce' }],
    })
  }
  const page = new URL('../target/index.html', import.meta.url)
  if (which.startsWith('coast')) page.hash = 'dot'
  await navigate('Page.navigate', { url: page.href })
  await settled()
  await snapshot('before')
  await ({
    navigate: navigation,
    keys,
    touch,
    reverse: reversal,
    precision,
    pushed,
    multiline,
    resume,
    recovery,
    interrupt,
    follow,
    retrace,
    overview,
    pitch,
    glide,
    labels,
    seam,
    margin: annotations,
    phone: annotations,
    blocked,
    selection,
    reload,
    crowded,
    widths,
    division,
    approach,
    continuousWheel,
    through,
    sources,
    sourceCancel,
    balance,
    smallWheel,
    coast,
    coastQuiet: coast,
    wheel,
    audio,
    detail,
    zoom: detail,
  })[which]()
  assert.deepEqual(errors, [])
  console.log('Renderer', await read('document.querySelector("main").dataset.renderer'))
} finally {
  try {
    await send('Browser.close')
  } finally {
    stop()
  }
}
