import assert from 'node:assert/strict'
import { chromium } from '../../../tests/browser.mjs'

const { open, navigate, send, read, until, stop, errors } = chromium(process.argv[2])
const size = async (width, height) => {
  await send('Emulation.setDeviceMetricsOverride', {
    width,
    height,
    deviceScaleFactor: 1,
    mobile: false,
  })
  await read('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))')
}
const range = 'document.querySelector("input").valueAsNumber'
const press = async (key) => {
  for (const type of ['keyDown', 'keyUp']) await send('Input.dispatchKeyEvent', { type, key })
}
const mouse = (type, x, y) =>
  send('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 })
async function tap(selector) {
  const [x, y, hit] = await read(
    '(()=>{const e=document.querySelector(' + JSON.stringify(selector) +
      '),r=e.getBoundingClientRect(),x=r.x+r.width/2,y=r.y+r.height/2;return [x,y,e.contains(document.elementFromPoint(x,y))]})()',
  )
  assert.ok(hit, selector)
  await mouse('mousePressed', x, y)
  await mouse('mouseReleased', x, y)
}
function sweep(end) {
  const slider = document.querySelector('input')
  function read() {
    return [...document.querySelectorAll('#paper path')].map((p) => {
      const l = p.getTotalLength()
      return {
        width: p.getAttribute('stroke-width'),
        ink: p.getAttribute('stroke'),
        points: Array.from({ length: 17 }, (_, i) => {
          const q = p.getPointAtLength(l * i / 16).matrixTransform(p.getScreenCTM())
          return [q.x, q.y]
        }),
      }
    })
  }
  let maximum = 0
  for (let i = 0; i <= end * 20; i++) {
    slider.value = String(i / 20)
    slider.dispatchEvent(new Event('input'))
    const a = read()
    document.querySelector('#rust').click()
    if (document.querySelector('#rust').ariaPressed !== 'true' || !a.length) {
      throw Error('Engine or drawing missing')
    }
    const b = read()
    if (a.length !== b.length) throw Error('wrong paths at ' + i)
    a.forEach((p, j) => {
      const q = b[j]
      if (p.width !== q.width || p.ink !== q.ink) {
        throw Error('pen mismatch at ' + i + ' ' + j + ' ' + [p.ink, p.width, q.ink, q.width])
      }
      p.points.forEach(([x, y], k) => {
        const [u, v] = q.points[k]
        maximum = Math.max(maximum, Math.hypot(x - u, y - v))
      })
    })
    document.querySelector('#ts').click()
  }
  return maximum
}
try {
  await open()
  await navigate('Page.navigate', {
    url: new URL('../../../../target/atoms/compare.html', import.meta.url).href,
  })
  await until(
    'document.querySelectorAll("#paper path").length===8 || document.querySelector("main").dataset.error',
  )
  await send('Emulation.setEmulatedMedia', {
    features: [{ name: 'prefers-reduced-motion', value: 'no-preference' }],
  })
  await until('document.querySelector("#play").ariaLabel==="Play"')
  await size(980, 650)
  for (const [tab, end] of [['orbit', 7], ['handoff', 5]]) {
    await tap('#' + tab)
    await tap('#play')
    await until(range + '>.05')
    await tap('#rust')
    const t = await read(range)
    await until(range + '>' + t)
    await tap('#ts')
    await tap('#play')
    await press('Escape')
    const delta = await read('(' + sweep + ')(' + end + ')')
    console.log(tab, delta)
    assert.ok(delta <= .08)
  }
  await size(320, 568)
  await tap('#rust')
  await tap('#orbit')
  assert.ok(await read('document.documentElement.scrollWidth===innerWidth'))
  assert.deepEqual(errors, [])
} finally {
  if (errors.length) console.log(JSON.stringify(errors).slice(0, 500))
  stop()
}
