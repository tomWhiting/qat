// Run on the same packed document as navigation.mjs. Sample the actual
// lines and editable rows, including the frames before a reversal.
import assert from 'node:assert/strict'
import { chromium } from '../../tests/browser.mjs'
const { open, stop, read, send, until, navigate, errors } = chromium(process.argv[2])
const settled = () => until("field.dataset.moving==='false'")
async function press(selector) {
  const [x, y] = await read(
    `(()=>{const b=document.querySelector('${selector}').getBoundingClientRect();return [b.x+b.width/2,b.y+b.height/2]})()`,
  )
  for (const type of ['mousePressed', 'mouseReleased']) {
    await send('Input.dispatchMouseEvent', {
      type,
      x,
      y,
      button: 'left',
      buttons: type === 'mousePressed' ? 1 : 0,
      clickCount: 1,
    })
  }
}
function inspect() {
  const paths = Array.from(document.querySelectorAll('#cue-2 .part'))
  const rows = Array.from(document.querySelectorAll('#sheet .phase'))
  const opaque = [
    '.tracks',
    '.legend',
    '#sheet',
    '.phase',
    '#cue-2 .pin',
    '#cue-2 text',
    '#trail',
    'footer',
  ].every((sel) => getComputedStyle(document.querySelector(sel)).opacity === '1')
  const b = document.getElementById('sky').getBoundingClientRect()
  const samples = paths.map((p, i) => {
    if (!p.getAttribute('d')) return null
    const r = rows[i].getBoundingClientRect()
    const a = p.getPointAtLength(0), z = p.getPointAtLength(p.getTotalLength())
    // Test the real bend, even when a short arc has a long chord.
    const length = p.getTotalLength()
    let drift = Infinity
    for (let n = 0; n <= Math.ceil(length * 4); n++) {
      const q = p.getPointAtLength(n / 4)
      drift = Math.min(drift, Math.hypot(r.x + r.width / 2 - b.x - q.x, r.bottom - b.y - q.y))
    }
    return { a: [a.x, a.y], z: [z.x, z.y], drift, w: r.width }
  })
  return { opaque, samples }
}
const sample = () => read('(' + inspect + ')()')
function attached(frame) {
  assert(frame.opaque, 'a layer faded')
  for (const s of frame.samples) {
    assert(s && s.drift < .5, 'row left its stroke ' + JSON.stringify(s))
  }
}
try {
  await open()
  await navigate('Page.navigate', {
    url: new URL('../../../target/atoms/index.html#dot', import.meta.url).href,
  })
  await settled()
  const seed = await sample()
  attached(seed)
  for (const s of seed.samples) {
    assert.equal(s.w, 0)
    assert.deepEqual(s.a, seed.samples[0].z)
    assert.deepEqual(s.z, s.a)
  }
  await press('#seed')
  await settled()
  const joined = await sample()
  attached(joined)
  assert.deepEqual(joined.samples[0].z, joined.samples[1].a)
  assert.deepEqual(joined.samples[1].z, joined.samples[2].a)
  const mid =
    "field.dataset.moving==='true'&&document.querySelector('.phase').getBoundingClientRect().width>60"
  await press('.hub .grip')
  await until(mid)
  const part = await sample()
  attached(part)
  assert(part.samples[0].w > 0)
  assert.notDeepEqual(part.samples[0].z, part.samples[1].a)
  for (const type of ['keyDown', 'keyUp']) {
    await send('Input.dispatchKeyEvent', { type, key: 'Escape', code: 'Escape' })
  }
  await settled()
  assert.deepEqual(await sample(), joined)
  await press('.hub .grip')
  await settled()
  const openRing = await sample()
  attached(openRing)
  assert(openRing.samples[0].w > part.samples[0].w)
  await press('#cue-2 .pin')
  await settled()
  const editor = await sample()
  attached(editor)
  assert(editor.samples[0].w >= openRing.samples[0].w)
  for (const s of editor.samples) assert(Math.abs(s.z[0] - s.a[0] - s.w) < .5)
  await press('#next')
  await settled()
  assert.equal(await read('document.querySelectorAll(".page").length'), 1)
  await press('#fold')
  await settled()
  assert.deepEqual(await sample(), seed)
  await press('#v3')
  await settled()
  await press('#crew')
  await settled()
  await press('.hub .grip')
  await until(mid)
  const original = await sample()
  assert(
    !original.opaque && original.samples.every((s) => s === null),
    'V3 must expose the disconnected sheet',
  )
  assert.deepEqual(errors, [])
  console.log(
    'V5 follows three joined strokes through split, reversal, editor and fold. V3 fails the same continuity check.',
  )
} finally {
  stop()
}
