// Advance the real Canvas painter one frame at a time. No diagnostics
// or clock hooks are shipped in the study.
import assert from 'node:assert/strict'
import { chromium } from '../../../tests/browser.mjs'
import { instruments } from './instrument.ts'

function inspectMotion(kinds) {
  const main = document.querySelector('main')
  let now = 0, queue = [], ink = [], frames = 0, peak = 0
  const proto = CanvasRenderingContext2D.prototype
  const originals = new Map()
  const clock = globalThis.requestAnimationFrame
  const save = (key, action) => {
    const fn = proto[key]
    originals.set(key, fn)
    proto[key] = function (...args) {
      action(this, args)
      return fn.apply(this, args)
    }
  }
  let x, y
  save('clearRect', () => ink = [])
  save('moveTo', (_, p) => [x, y] = p)
  save('lineTo', (ctx, [u, v]) => ink.push([x, y, u, v, ctx.lineWidth]))
  save('arc', (_, [u, v, r]) => ink.push([u, v, u, v, 2 * r]))
  Object.defineProperty(performance, 'now', { value: () => now, configurable: true })
  globalThis.requestAnimationFrame = (fn) => queue.push(fn)
  const faults = []
  function ensure(ok, msg) {
    if (!ok) faults.push(msg)
  }
  function step() {
    now += 26
    const pending = queue
    queue = []
    pending.forEach((fn) => fn(now))
    frames++
    peak = Math.max(peak, ink.length)
    return ink
  }
  function finish() {
    for (let i = 0; i < 26 && queue.length; i++) step()
    if (queue.length || main.dataset.settled !== 'true') throw Error('Did not settle')
  }
  const hit = (k) => main.querySelector('[data-target="' + k + '"]').click()
  const back = () => globalThis.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
  const trace = () => Array.from({ length: 15 }, step)
  function reverse(name, forward) {
    back()
    for (let i = 13; i >= 0; i--) {
      const current = step(), reference = forward[i]
      // Same ordered geometry in both directions, including dots.
      if (
        current.length !== reference.length ||
        current.some((line, n) => line.some((v, j) => Math.abs(v - reference[n][j]) > .01))
      ) {
        faults.push(name + ' did not retrace frame ' + i)
        break
      }
    }
    finish()
  }
  try {
    for (const name of kinds) {
      hit(name)
      const opening = trace()
      ensure(
        opening.every((f) => f.length && f.every((p) => p[4] >= 1)),
        name + ' thinned to nothing',
      )
      reverse(name, opening)
      hit(name)
      finish()
      hit('0-1')
      const split = trace()
      reverse(name, split)
      hit('0-1')
      finish()
      const count = ink.length
      ensure(
        split.every((f) => f.length >= count),
        name + ' dropped strokes before opening the editor',
      )
      ensure(
        split.every((f) => f.every((p) => p.every(Number.isFinite) && p[4] >= 1)),
        name + ' lost ink during split',
      )
      for (const target of Array.from(main.querySelectorAll('.mini'), (el) => el.dataset.target)) {
        hit(target)
        const crossing = trace()
        ensure(
          crossing.every((f) => f.length >= count),
          name + ' lost strokes on the way to ' + target,
        )
        reverse(name + ' to ' + target, crossing)
      }
      document.querySelector('nav button').click()
      finish()
    }
    return { frames, peak, faults }
  } finally {
    delete performance.now
    globalThis.requestAnimationFrame = clock
    for (const [key, fn] of originals) proto[key] = fn
  }
}

const { open, stop, read, send, until, navigate, errors } = chromium(process.argv[2])
try {
  await open()
  const url = new URL('../../../../target/atoms/field.html', import.meta.url)
  url.search = 'canvas'
  await navigate('Page.navigate', { url: url.href })
  await send('Emulation.setEmulatedMedia', {
    features: [{ name: 'prefers-reduced-motion', value: 'no-preference' }],
  })
  for (const [width, height] of [[390, 844], [1260, 780]]) {
    await send('Emulation.setDeviceMetricsOverride', {
      width,
      height,
      deviceScaleFactor: 1,
      mobile: false,
    })
    await until('document.querySelector("main").dataset.settled==="true" && innerWidth===' + width)
    await read('document.fonts.ready.then(()=>new Promise(r=>requestAnimationFrame(()=>r(true))))')
    const result = await read(
      '(' + inspectMotion + ')(' + JSON.stringify(Object.keys(instruments)) + ')',
    )
    console.log(width, result.frames, 'frames, peak', result.peak, 'strokes')
    assert.deepEqual(result.faults, [])
  }
  assert.deepEqual(errors, [])
} finally {
  stop()
}
