import { observe } from './observe.mjs'
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { writeFileSync } from 'node:fs'
import { pathToFileURL } from 'node:url'
import { chromium } from '../../ops-bench/tests/browser.mjs'
const { open, send, read, until, navigate, errors, stop } = chromium(process.argv[2])
const w = Number(process.argv[3] || 1280)
const frame = 'document.querySelector("iframe[title=Relay]")', doc = frame + '?.contentDocument'
const el = (id) => doc + '.getElementById("' + id + '")'
const main = doc + '.querySelector("main")'
async function settled(route) {
  await until(main + '?.dataset.settled==="true"&&' + main + '.dataset.route==="' + route + '"')
}
async function shot(name) {
  if (!process.env.LORIEN_FRAMES) return
  const { data } = await send('Page.captureScreenshot', { format: 'png' })
  writeFileSync('target/relay-' + name + w + '.png', Buffer.from(data, 'base64'))
}
// Blank out the native overlay without changing its layout. The exact
// image must survive. Removing only the WebGPU surface must change it.
async function checkSurface() {
  const clip = await read(
    '(()=>{const r=' + frame +
      '.getBoundingClientRect();return {x:r.x,y:r.y,width:r.width,height:r.height,scale:1}})()',
  )
  const digest = async () =>
    createHash('sha256').update(
      (await send('Page.captureScreenshot', { format: 'png', clip })).data,
    ).digest('hex')
  const visible = await digest()
  await read(
    '(()=>{const d=' + doc +
      ';const s=d.createElement("style");s.id="hide-ink";s.textContent="header,footer,main>:not(canvas){opacity:0!important}";d.head.append(s);return true})()',
  )
  assert.equal(await digest(), visible, 'native controls contributed pixels')
  await read('(' + el('hide-ink') + ').textContent="canvas{opacity:0!important}"')
  assert.notEqual(await digest(), visible, 'missing WebGPU image')
  await read(el('hide-ink') + '.remove()')
}
async function key(key, code) {
  for (const type of ['keyDown', 'keyUp']) {
    await send('Input.dispatchKeyEvent', { type, key, code: key, windowsVirtualKeyCode: code })
  }
}
async function centre(id) {
  return await read(
    '(()=>{let a=' + frame + '.getBoundingClientRect(), r=' + el(id) +
      '.getBoundingClientRect();return [a.x+r.x+r.width/2,a.y+r.y+r.height/2]})()',
  )
}
async function click(id, wheel = false) {
  const [x, y] = await centre(id)
  if (wheel) {
    return send('Input.dispatchMouseEvent', {
      type: 'mouseWheel',
      x,
      y,
      deltaX: 0,
      deltaY: wheel === true ? -130 : wheel,
    })
  }
  for (const type of ['mousePressed', 'mouseReleased']) {
    await send('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 })
  }
}
const type = (text) => send('Input.insertText', { text })
try {
  await open()
  await send('Emulation.setDeviceMetricsOverride', {
    width: w,
    height: w < 700 ? 744 : 830,
    deviceScaleFactor: 1,
    mobile: false,
  })
  if (w === 320) {
    await send('Emulation.setEmulatedMedia', {
      features: [{ name: 'prefers-reduced-motion', value: 'reduce' }],
    })
  }
  await observe(send)
  await navigate('Page.navigate', { url: pathToFileURL('target/lorien.html').href + '#relay' })
  const probe = frame + '.contentWindow'
  if (process.argv[4] === 'unavailable') {
    await until(doc + '?.querySelector("[role=alert]")')
    assert.deepEqual(await read(probe + '.evidence.contexts'), [])
    console.log('No GPU, no canvas fallback')
    process.exitCode = 0
  } else {
    await settled('')
    const renderer = await read(main + '.dataset.renderer')
    assert.equal(renderer, 'webgpu')
    await shot('home')
    if (w === 320) {
      // Let pending layout settle. An idle study must stop submitting.
      const frames = 'new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))'
      await read(frames)
      const count = await read(probe + '.evidence.frames')
      for (let n = 0; n < 4; n++) await read(frames)
      assert.equal(await read(probe + '.evidence.frames'), count)
      // Force an older placement into a fresh caption at identical coordinates.
      // No layer may draw. A fresh measurement must recover without a reload.
      const role = el('role-5')
      const previous = await read(probe + '.evidence')
      await read(`(() => {
        const label = ${role}, old = label.mark
        Object.defineProperty(label,'mark',{configurable:true,get:()=>old,set:()=>{}})
        ${doc}.dispatchEvent(new Event('selectionchange'))
        return true
      })()`)
      await until(main + '.dataset.refused==="true"')
      await read(frames)
      assert.deepEqual(await read(probe + '.evidence'), previous)
      await read(el('go-kite') + '.click()')
      await read(frames)
      assert.deepEqual(await read(probe + '.evidence'), previous)
      await read(`(() => {
        delete ${role}.mark
        ${doc}.dispatchEvent(new Event('selectionchange'))
        return true
      })()`)
      await until('!' + main + '.dataset.refused && ' + probe + '.evidence.frames>' + count)
      assert.equal(await read(main + '.dataset.route'), '')
    }
    if (w === 320) {
      await read(el('go-disk') + '.focus()')
      await key(' ', 32)
      await settled('disk')
      await key('Escape', 27)
      await settled('')
      assert.equal(await read(doc + '.activeElement.id'), 'go-disk')
      await click('go-kite')
      await settled('kite')
      await key('Escape', 27)
      await settled('')
      assert.equal(await read(doc + '.activeElement.id'), 'go-kite')
      await shot('kite-return')
      // Keyboard focus belongs to the station rim. Compare the caption's
      // actual pixels before and after blur to catch a stray underline.
      const [x, y] = await centre('role-5')
      const caption = async () =>
        (await send('Page.captureScreenshot', {
          format: 'png',
          clip: { x: x - 43, y: y - 7, width: 86, height: 14, scale: 1 },
        })).data
      const focused = await caption()
      await read(doc + '.activeElement.blur()')
      await read('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))')
      assert.ok(focused === await caption(), 'Returning focus painted over the role')
    }
    const path = 'nova/signal/block-4'
    const go = async (id, route, shotName, wheel = false) => {
      await click('go-' + id, wheel)
      if (w === 1280 && shotName) {
        await until(main + '.dataset.settled==="false"')
        await read('new Promise(r=>requestAnimationFrame(()=>setTimeout(()=>r(true),244)))')
        await shot('into-' + shotName)
      }
      await settled(route)
      if (shotName) await shot(shotName)
    }
    if (w === 1280) {
      await click('go-nova', -16)
      await until(main + '.dataset.settled==="false"')
      await settled('')
    }
    if (w === 1280) {
      // The same point lies in the terminal as Nova opens. A decaying
      // tail stays here. A fresh push in the last part can go through.
      const [x, y] = await centre('go-nova')
      const wheel = (deltaY) =>
        send('Input.dispatchMouseEvent', { type: 'mouseWheel', x, y, deltaX: 0, deltaY })
      for (const d of [-120, -72, -39, -17, -6, -2]) await wheel(d)
      await settled('nova')
      await shot('nova')
      await key('Escape', 27)
      await settled('')
      await wheel(-112)
      await until(el('words-0') + '?.getBoundingClientRect().height>64')
      await shot('into-nova')
      await wheel(-90)
      await settled('nova/console')
      await wheel(104)
      await settled('nova')
    } else await go('nova', 'nova', 'nova')
    if (w === 320) {
      await click('words-0', true)
      await settled('nova/console')
      await key('Escape', 27)
      await settled('nova')
    }
    assert.equal(await read(el('next') + '.inert'), true)
    assert.equal(await read('!!' + el('go-console')), false)
    await type('keep my place')
    const edit = el('type-0')
    await read(edit + '.setSelectionRange(2,7,"backward")')
    // Follow the connecting line itself, clear of either station.
    // Aim through the last few pixels of the viewport, away from the
    // keyboard target. A decorative line with no continuation must fail.
    const boundary = async (id) => {
      const [cx, cy] = await centre('go-' + id)
      return { x: cx < w / 2 ? 4 : w - 4, y: cy }
    }
    const { x, y } = await boundary('vale')
    assert.equal(await read('!!' + el('go-echo') + '||!!' + el('go-kite')), false)
    await send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y })
    await until(doc + '.querySelector("output").textContent.includes("Vale · Buffer decision")')
    await shot('vale-link')
    const follow = async (point) => {
      for (const type of ['mousePressed', 'mouseReleased']) {
        await send('Input.dispatchMouseEvent', { type, ...point, button: 'left', clickCount: 1 })
      }
    }
    const roll = (deltaY) =>
      send('Input.dispatchMouseEvent', { type: 'mouseWheel', x, y, deltaX: 0, deltaY })
    const flush = () =>
      read(
        'new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true)))))',
      )
    await roll(-112)
    await flush()
    assert.equal(
      await read(main + '.dataset.route'),
      'nova',
      'rolling along a relationship must not follow it',
    )
    await click('go-vale', true)
    await flush()
    assert.equal(await read(main + '.dataset.route'), 'nova')
    // The whole canvas is one DOM target. A release over Iris must
    // never turn a press on the Vale line into a trip to Iris.
    const other = await boundary('iris')
    const editing = () =>
      read(
        '[' + doc + '.activeElement.id,' + edit + '.selectionStart,' + edit + '.selectionEnd,' +
          edit + '.selectionDirection]',
      )
    assert.deepEqual(await editing(), ['type-0', 2, 7, 'backward'])
    for (
      const [type, at] of [['mousePressed', { x, y }], ['mouseMoved', other], [
        'mouseReleased',
        other,
      ]]
    ) {
      await send('Input.dispatchMouseEvent', { type, ...at, button: 'left', clickCount: 1 })
    }
    await flush()
    assert.equal(await read(main + '.dataset.route'), 'nova', 'a held press changed destination')
    assert.deepEqual(await editing(), ['type-0', 2, 7, 'backward'])
    await follow({ x, y })
    await settled('nova/vale')
    if (w === 1280) {
      await roll(16)
      await until(main + '.dataset.settled==="false"')
      await settled('nova/vale')
    }
    await roll(130)
    await settled('')
    assert.equal(await read(doc + '.activeElement.id'), 'go-vale')
    await go('nova', 'nova')
    assert.equal(await read(edit + '.value'), 'keep my place')
    await follow({ x, y })
    await settled('nova/vale')
    await shot('via-vale')
    await key('Escape', 27)
    await settled('nova')
    assert.equal(await read(edit + '.value'), 'keep my place')
    if (w === 1280) {
      await click('go-signal')
      await until(
        main + '.dataset.settled==="false" && ' + el('value-3') +
          '?.getBoundingClientRect().width>3',
      )
      await shot('reversing')
      await key('Escape', 27)
      await settled('nova')
    }
    await go('signal', 'nova/signal', 'signal')
    // The first and last sample belong to the full viewport, even after
    // a reversed approach. A correct Wasm perimeter alone can't prove this.
    for (const [n, u] of [[1, .104], [7, .896]]) {
      const x = await read(
        '((p)=>p.x+p.width/2)(' + el('go-block-' + n) + '.getBoundingClientRect())',
      )
      assert.ok(Math.abs(x - u * w) < 1, 'trace inside an inset panel at ' + x)
    }
    // Inspect a different sample in place. Following a line must use
    // that sample at the destination and leave the trace recoverable.
    const [bx, by] = await centre('go-block-2')
    await send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: bx, y: by })
    await until(el('sample-1') + '.textContent==="Read 2.6 ms"')
    assert.equal(await read(el('sample-2') + '.textContent'), 'Encode 2 ms')
    assert.equal(await read(main + '.dataset.route'), 'nova/signal')
    const cross = async (who, route) => {
      const point = await boundary(who)
      await send('Input.dispatchMouseEvent', { type: 'mouseMoved', ...point })
      await until(
        doc + '.querySelector("output").textContent.includes(' +
          JSON.stringify(who === 'disk' ? 'Disk reads' : who[0].toUpperCase() + who.slice(1)) + ')',
      )
      await follow(point)
      await settled(route)
      await shot('out-' + who)
    }
    const trace = 'nova/signal'
    await cross('iris', trace + '/iris')
    assert.match(await read(el('trace-read-4') + '.textContent'), /^Block 2 /)
    await cross('disk', trace + '/iris/disk')
    assert.equal(await read(el('disk-value-1') + '.textContent'), '2.6')
    assert.equal(await read(el('warm') + '.textContent'), 'Prefetched · 1.4 ms')
    await cross('kite', trace + '/iris/disk/kite')
    assert.match(await read(el('trace-read-6') + '.textContent'), /^Block 2 /)
    for (const suffix of ['/iris/disk', '/iris', '']) {
      await key('Escape', 27)
      await settled(trace + suffix)
    }
    await cross('sol', trace + '/sol')
    await cross('echo', trace + '/sol/echo')
    await cross('output', trace + '/sol/echo/output')
    assert.equal(await read(el('headroom') + '.textContent'), '10 ms buffer · 3.2 ms spare')
    await cross('vale', trace + '/sol/echo/output/vale')
    for (const suffix of ['/sol/echo/output', '/sol/echo', '/sol', '']) {
      await key('Escape', 27)
      await settled(trace + suffix)
    }
    await read(el('go-block-4') + '.focus()')
    await key('Tab', 9)
    await until(el('sample-1') + '.textContent==="Read 1.5 ms"')
    await go('block-4', path, 'block')
    await go('iris', path + '/iris', 'iris')
    await type('block 4')
    await key('Enter', 13)
    await until(el('words-1') + '.textContent.includes("9.2 ms · total 13.6 ms")')
    await click('action')
    await click('words-1', true)
    await settled(path + '/iris/console')
    await shot('console')
    const margins = await read(
      '((s,l,f)=>[l.left-s.left,s.right-l.right,l.top-s.top,s.bottom-f.bottom])(' +
        [main, el('words-1'), el('type-1')].map((q) => q + '.getBoundingClientRect()').join(',') +
        ')',
    )
    for (const gap of margins) assert.ok(gap >= 0 && gap <= 21, 'terminal margin ' + gap)

    for (const dest of [path + '/iris', path, 'nova/signal', 'nova']) {
      await key('Escape', 27)
      await settled(dest)
    }
    assert.deepEqual(
      await read(
        '((f)=>[f.value,f.selectionStart,f.selectionEnd,f.selectionDirection])(' + edit + ')',
      ),
      ['keep my place', 2, 7, 'backward'],
    )
    assert.equal(await read(doc + '.activeElement.id'), 'type-0')
    await shot('kept')
    if (w === 320) {
      await checkSurface()
      await read(probe + '.loseDevice()')
      await until(probe + '.evidence.contexts.length===2&&' + main + '.dataset.renderer==="webgpu"')
      await settled('nova')
      assert.deepEqual(
        await read(
          '((f)=>[f.value,f.selectionDirection,' + doc + '.activeElement===f])(' + edit + ')',
        ),
        ['keep my place', 'backward', true],
      )
      await checkSurface()
    }
    if (w === 320) {
      await go('signal', 'nova/signal')
      await go('block-2', 'nova/signal/block-2')
      assert.equal(await read(el('action') + '.dataset.reading'), '#2 · 2.6 ms')
      await shot('kept-split')
      for (const dest of ['nova/signal', 'nova']) {
        await key('Escape', 27)
        await settled(dest)
      }
    }
    await key('Escape', 27)
    await settled('')
    if (w === 320) {
      for (
        const [who, expected, readTime] of [['iris', 'Read time · 9.2 ms', '9.2'], [
          'kite',
          'Prefetch · 6.2 ms',
          '1.8',
        ], ['vale', 'Buffer · 10.0 ms', '9.2']]
      ) {
        await go(who, who)
        await go('signal', who + '/signal')
        await go('block-4', who + '/signal/block-4')
        assert.equal(await read(el('sum') + '.textContent'), expected)
        assert.equal(await read(el('ms-1') + '.textContent'), readTime + ' ms')
        await shot('reading-' + who)
        for (const dest of [who + '/signal', who, '']) {
          await key('Escape', 27)
          await settled(dest)
        }
      }
      for (const [who, index] of [['vale', 4], ['kite', 5]]) {
        await go(who, who)
        await go('signal', who + '/signal')
        await click('pick-' + index + '-1')
        await until(el('pick-' + index + '-1') + '.ariaPressed==="true"')
        await key('Escape', 27)
        await settled(who)
        await key('Escape', 27)
        await settled('')
      }
      await go('output', 'output')
      assert.equal(await read(el('headroom') + '.textContent'), '16 ms buffer · 9.8 ms spare')
      await key('Escape', 27)
      await settled('')
      await go('nova', 'nova')
      assert.match(await read(el('words-0') + '.textContent'), /Kite · Prefetch on/)
      await go('signal', 'nova/signal')
      assert.equal(await read(el('value-3') + '.textContent'), '6.2')
    }
    assert.deepEqual(errors, [])
    await read(probe + '.submissions.onSubmittedWorkDone().then(()=>true)')
    const observed = await read(probe + '.evidence')
    assert.deepEqual(observed.contexts, Array(w === 320 ? 2 : 1).fill('webgpu'))
    assert.deepEqual(observed.errors, [])
    assert.ok(
      observed.frames >= 10 && observed.strings === observed.frames &&
        observed.ink >= observed.frames && observed.fills > 5,
    )
    assert.equal(await read(doc + '.querySelectorAll("svg").length'), 0)
    console.log('Relay passed', w, renderer, JSON.stringify(observed))
  }
} finally {
  stop()
}
