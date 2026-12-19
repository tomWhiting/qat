// Audit the packed gallery in an isolated browser. Context requests are
// distinct from queue submissions. Hidden studies are never used as proof.
import assert from 'node:assert/strict'
import { pathToFileURL } from 'node:url'
import { chromium } from '../../ops-bench/tests/browser.mjs'
import { observe } from './observe.mjs'
const { open, send, navigate, read, until, errors, stop } = chromium(process.argv[2])
const gpu = process.argv[3] === 'webgpu'
const frame = 'document.querySelector("section:not([inert]) iframe")'
const probe = frame + '?.contentWindow?.evidence'
const doc = frame + '?.contentDocument'
try {
  await open()
  await observe(send)
  await navigate('Page.navigate', { url: pathToFileURL('target/lorien.html').href + '#relay' })
  await until('document.links.length===11')
  const names = await read('Array.from(document.links,a=>a.textContent)')
  console.log('Gallery SVG', await read('document.querySelectorAll("nav svg").length'))
  for (const name of ['Relay', ...names.filter((n) => n !== 'Relay')]) {
    const key = name.toLowerCase()
    await read(`document.querySelector('a[href="#${key}"]').click()`)
    await until(
      frame + '?.title==="' + name + '"&&' + frame + '.getBoundingClientRect().x===0&&' + doc +
        '?.readyState==="complete"',
    )
    if (gpu && name !== 'Weave') await until(probe + '?.frames>0')
    else if (name === 'Relay' || name === 'Lines') {
      await until(doc + '?.querySelector("[role=alert]")?.textContent')
    } else {await read(
        'new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))',
      )}
    const counts = await read(probe)
    const dom = await read(
      `((d)=>[d.querySelectorAll("svg").length,d.querySelectorAll("button,input,textarea").length])(${doc})`,
    )
    console.log(
      name,
      counts.contexts.join('+') || 'none',
      counts.frames,
      'submissions',
      counts.paper,
      '2D paints',
      dom[0],
      'SVG',
      dom[1],
      'controls',
    )
    assert.deepEqual(counts.errors, [])
    if (name === 'Relay' || name === 'Lines') {
      assert.deepEqual(counts.contexts, gpu ? ['webgpu'] : [])
      assert.equal(counts.paper, 0)
      assert.equal(dom[0], 0)
      assert.equal(counts.frames, counts.strings)
    }
  }
  assert.deepEqual(errors, [])
} finally {
  stop()
}
