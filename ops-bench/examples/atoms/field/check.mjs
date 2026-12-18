import assert from 'node:assert/strict'
import { chromium } from '../../../tests/browser.mjs'
import { routes } from './motion.ts'
import { instruments, pick, project } from './instrument.ts'
import { duration, peaks, rate, render, score, wav } from './sounds.ts'
const keys = Object.keys(instruments)
assert.equal(keys.length, 10)
for (const version of [0, 1]) {
  const clips = score(version)
  const data = wav(clips)
  const view = new DataView(data)
  const count = clips.reduce((n, c) => n + duration(c) * rate * c.repeats, 0)
  assert.equal(view.getUint32(24, true), rate)
  assert.equal(data.byteLength, Math.round(count) * 4 + 44)
  assert.equal(view.getUint32(40, true), data.byteLength - 44)
  const c = clips[0]
  c.pan = -1
  c.start = 120
  c.end -= 120
  c.repeats = 3
  const { left, right } = render([c])
  assert.equal(left.length, 3 * (c.end - c.start))
  assert.ok(left.some((sample) => sample > .1))
  assert.ok(right.every((sample) => Math.abs(sample) < 1e-6))
  c.gain = 0
  assert.ok(render([c]).left.every((sample) => sample === 0))
  const records = clips.map((v, i) => ({
    ...v,
    seconds: duration(v),
    peaks: peaks(v),
    length: v.draft.length,
    hits: [.4],
    versions: i + 1,
  }))
  for (const kind of keys) {
    const draw = (rows, compact) =>
      project(kind, rows, {
        width: compact ? 30 : 660,
        height: compact ? 30 : 168,
        compact,
        x: 350,
        y: 200,
      })
    const small = draw(records, true), large = draw(records, false)
    const ids = (marks) => marks.map((m) => [m.id, m.pts.length])
    assert.deepEqual(ids(small), ids(large))
    assert.deepEqual(ids(large).sort(), ids(draw([...records].reverse(), false)).sort())
    const ink = (drawing) => new Map(drawing.map((m) => [m.id, { ...m, c: 1 }]))
    const extra = draw(
      records.map((r) => ({
        ...r,
        repeats: 4,
        versions: 28,
        hits: Array.from({ length: 56 }, (_, i) => i / 56),
      })),
      false,
    )
    for (const [a, b] of [[large, extra], [extra, large]]) {
      for (const { from, to } of routes(ink(a), ink(b), kind, kind)) {
        assert.equal(from.key, to.key)
        assert.equal(from.pts.length, to.pts.length)
        if (from.id === to.id) continue
        const split = a.length < b.length, source = split ? from : to
        const donor = (split ? a : b).find((m) => m.id === source.id)
        assert.ok(
          source.pts.some(([x, y]) => Math.hypot(x - source.pts[0][0], y - source.pts[0][1]) > .01),
          kind + ' split from a point',
        )
        for (const [x, y] of source.pts) {
          assert.equal(
            pick([{ ...donor, width: 0 }], x, y, 1e-6),
            source.key,
            kind + ' left its source',
          )
        }
      }
    }
    if (kind === 'pairs') {
      for (const wing of small.filter((m) => m.pts.length === 3)) {
        assert.notDeepEqual(wing.pts[0], wing.pts[2])
        for (const [x, y] of wing.pts) {
          assert.equal(
            pick(small.filter((m) => m.key === wing.key && m.pts.length > 3), x, y, 0),
            wing.key,
          )
        }
      }
    }
    assert.equal(pick(large, -200, -200), undefined)
    for (const r of records) {
      const samples = large.filter((s) => s.key === r.key).flatMap((s) => s.pts)
      assert.ok(samples.some(([x, y]) => pick(large, x, y) === r.key), kind + ' ' + r.key)
    }
  }
}
console.log('Ten keyed drawings, two sets, PCM, pan, repeats, gain and WAV passed')
if (!process.argv[2]) process.exit(0)
const canvas = process.argv.includes('--canvas')
const { read, open, navigate, send, errors, stop, until } = chromium(process.argv[2])
const state = 'document.querySelector("main").dataset'
const room = async (view) => {
  await until(state + '.settled==="true"')
  assert.equal(await read(state + '.view'), view)
}
const key = async (key) => {
  for (const type of ['keyDown', 'keyUp']) await send('Input.dispatchKeyEvent', { type, key })
}
async function size(width, height) {
  await send('Emulation.setDeviceMetricsOverride', {
    width,
    height,
    deviceScaleFactor: 1,
    mobile: false,
  })
  await read('new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(()=>done(1))))')
}
async function click(sel) {
  const [x, y, hit] = await read(
    '(()=>{const b=document.querySelector(' + JSON.stringify(sel) +
      '),r=b.getBoundingClientRect(),x=r.x+r.width/2,y=r.y+r.height/2;return [x,y,b.contains(document.elementFromPoint(x,y))]})()',
  )
  assert.ok(hit, 'Offscreen or covered ' + sel)
  for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) {
    await send('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 })
  }
}
const target = (k) => '[data-target="' + k + '"]'
const go = async (k, v = k) => {
  await click(target(k))
  await room(v)
}
const text = () => read('document.querySelector("main").innerText')
const home = async () => {
  await click('nav button')
  await room('home')
}
const input = async (sel, n) => {
  await read(
    '(()=>{const node=document.querySelector(' + JSON.stringify(sel) + ');node.value=' +
      JSON.stringify(n) + ';node.dispatchEvent(new Event("input"));return true})()',
  )
}
const button = async (name) => {
  const selector = await read(
    '(()=>{const b=[...document.querySelectorAll("section button")].find(b=>b.textContent===' +
      JSON.stringify(name) +
      ');if(!b)return null;b.dataset.probe="true";return "section button[data-probe]"})()',
  )
  assert.ok(selector, name)
  await click(selector)
}
try {
  await open()
  await size(1260, 780)
  const url = new URL('../../../../target/atoms/field.html', import.meta.url)
  if (canvas) url.search = 'canvas'
  await navigate('Page.navigate', { url: url.href })
  if (!canvas) await until('document.body.dataset.renderer==="webgpu"')
  await room('home')
  await click(target('wave'))
  await key('Escape')
  await room('home')
  await go('wave')
  await go('0-0', 'wave/0-0')
  await input('input', .75)
  assert.equal(await read('document.querySelector("output").value'), '75%')
  await send('Emulation.setEmulatedMedia', {
    features: [{ name: 'prefers-reduced-motion', value: 'reduce' }],
  })
  await size(390, 844)
  await go('duration', 'duration/0-0')
  await input('input', .25)
  assert.equal(await read('document.querySelector("output").value'), '0.25 s')
  await go('loop', 'loop/0-0')
  await button('Twice')
  await go('sequence', 'sequence/0-0')
  await button('Later')
  await home()
  await go('balance')
  assert.match(await text(), /Rain[\s\S]*Glass/)
  await go('0-0', 'balance/0-0')
  await input('input', -.75)
  assert.equal(await read('document.querySelector("output").value'), '75% L')
  await go('pairs', 'pairs/0-0')
  await button('Leaf')
  await go('captions', 'captions/0-0')
  await input('textarea', 'Soft echoes over Glass')
  await button('Save version')
  await go('history', 'history/0-0')
  await button('Earlier')
  assert.match(await text(), /clear chime/)
  await button('Restore as v4')
  assert.match(await text(), /v4 \/ 4/)
  await home()
  await go('groups')
  await go('0-0', 'groups/0-0')
  await button('Texture')
  await go('captions', 'captions/0-0')
  await click('textarea')
  await read('document.activeElement.setSelectionRange(2,7,"backward");true')
  await go('concordance', 'concordance/0-0')
  await key('Escape')
  await room('captions/0-0')
  assert.deepEqual(
    await read(
      '[document.activeElement.selectionStart,document.activeElement.selectionEnd,document.activeElement.selectionDirection]',
    ),
    [2, 7, 'backward'],
  )
  await home()
  await go('concordance')
  await click('input')
  await input('input', 'chime')
  await key('Enter')
  await room('concordance/0-0')
  await button('Edit first match')
  await room('captions/0-0')
  assert.equal(
    await read(
      'document.activeElement.value.slice(document.activeElement.selectionStart,document.activeElement.selectionEnd)',
    ),
    'chime',
  )
  await click('#switch')
  await room('home')
  assert.match(await text(), /Harbour/)
  await click('#switch')
  await room('captions/0-0')
  await home()
  await size(320, 568)
  for (const k of keys) {
    await go(k)
    await go('0-3', k + '/0-3')
    assert.ok(await read('document.documentElement.scrollWidth===innerWidth'), k)
    await home()
  }
  assert.deepEqual(errors, [])
  console.log('Ten journeys passed on ' + (canvas ? 'Canvas' : 'WebGPU'))
} finally {
  stop()
}
