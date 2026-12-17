// Run with the repository's isolated browser driver and a checkout-local profile.
import assert from 'node:assert/strict'
import { writeFileSync, mkdirSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { chromium } from '../../ops-bench/tests/browser.mjs'

const mode = process.argv.includes('--ink') ? 2 : process.argv.includes('--thread') ? 1 : 0
const output = new URL('../../target/', import.meta.url)
mkdirSync(output, {recursive:true})
process.env.TMPDIR = fileURLToPath(output)
const {open, stop, send, read, navigate, until, errors} = chromium(process.argv[2])
const size = (width, height) => send('Emulation.setDeviceMetricsOverride',
  {width, height, deviceScaleFactor:1, mobile:false})
async function shot(name) {
  if (!process.argv.includes('--pictures')) return
  const {data} = await send('Page.captureScreenshot', {format:'png'})
  writeFileSync(new URL('within-' + name + '.png', output), Buffer.from(data,'base64'))
}
async function click(selector) {
  const [x,y] = await read(`(() => {
    const b = document.querySelector('${selector}').getBoundingClientRect()
    return [b.x+b.width/2,b.y+b.height/2]
  })()`)
  for (const type of ['mousePressed','mouseReleased'])
    await send('Input.dispatchMouseEvent', {type,x,y,button:'left',clickCount:1})
}
async function key(key) {
  for (const type of ['keyDown','keyUp']) await send('Input.dispatchKeyEvent',{type,key})
}
const settle = position => until(`zoom === ${position} && !pending && !turning && !tween`)
const line = i => '#words [aria-label="Line ' + i + '"]'
// Drive the same distance control in both directions. Compare drawn pixels,
// including partial words. No request for another frame after a pause.
async function scrub(z) {
  await read(`slider.value=${z}; slider.dispatchEvent(new Event('input')); slider.dispatchEvent(new Event('change'))`)
  await settle(z)
  return read(`(() => {
    const pixels = ctx.getImageData(0,0,ink.width,ink.height).data
    let hash = 0, count = 0
    for (const p of new Uint32Array(pixels.buffer)) {
      hash = Math.imul(31,hash) + p | 0
      if (p) count++
    }
    return {hash,count,ink: getComputedStyle(ink).opacity,words:!words.hidden}
  })()`)
}
async function reverse(stops) {
  const samples = []
  for (const z of stops) {
    const frame = await scrub(z)
    assert(frame.count > 0 && frame.ink === '1' && !frame.words)
    samples.push(frame)
    if (z === 1.74) await shot('letters')
    if (mode !== 2 && [.48,.595,.698].includes(z)) {
      // Count isolated pieces in the actual centre scanline, clear of the ring.
      const parts = await read(`(() => {
        const w = Math.ceil(ink.width*.52)
        const {data} = ctx.getImageData((ink.width-w)/2,ink.height/2,w,1)
        let count = 0, inside = false
        for (let i=3;i<data.length;i+=4) {
          if (!inside && data[i] >= 128) count++
          inside = data[i] >= 128
        }
        return count
      })()`)
      assert.equal(parts, z === .48 ? 1 : z === .595 ? 4 : 16)
      await shot('cuts-' + parts)
    }
  }
  assert.equal(new Set(samples.map(s => s.hash)).size, stops.length)
  for (const z of stops.slice().reverse()) assert.deepEqual(await scrub(z),samples.pop())
}
const load = () => navigate('Page.navigate',{url:new URL('index.html',import.meta.url).href})
try {
  await open()
  await size(900,680)
  await load()
  await until('el("hint").textContent.length > 0')
  for (let i=0;i<mode;i++) await click('#title')
  await settle(0)
  assert.equal(await read('version'),mode)
  await shot('point')
  if (mode === 0) {
    // One trackpad delta must settle immediately at its own distance.
    for (const deltaY of [-210,210]) {
      await read(`field.dispatchEvent(new WheelEvent('wheel',{deltaY:${deltaY}}))`)
      assert.deepEqual(await read('[zoom, tween]'),[deltaY < 0 ? .5 : 0,null])
    }
  }
  await reverse([0,.24,.48,.595,.698,.83,1,1.2,1.45,1.62,1.74,1.92,1.999])
  await click('#near')
  await settle(1)
  await shot('marks')
  if (mode === 1) await send('Emulation.setEmulatedMedia',{features:[{name:'prefers-reduced-motion',value:'reduce'}]})
  await key('ArrowDown')
  await settle(1)
  assert.equal(await read('sample.value'), 'The boats come home.')
  await key('ArrowUp')
  await settle(1)
  await click('#marks button:nth-child(3)')
  await settle(2)
  await shot('words')
  await click(line(3))
  await read('document.activeElement.select()')
  await send('Input.insertText', {text:'A gull cries.'})
  await settle(2)
  assert.deepEqual(await read('[2,5,8].map(i => inputs.get(i).value)'),
    ['A gull cries.', 'The light stays on.', 'A gull cries.'])
  await click('#title')
  await settle(2)
  assert.equal(await read('version'),(mode+1)%3)
  await click('#title')
  await click('#title')
  await settle(2)
  assert.equal(await read('inputs.get(2).value'),'A gull cries.')
  await click(line(3))
  await read('document.activeElement.setSelectionRange(2,6)')
  await click('#order')
  await settle(2)
  assert(await read('inputs.get(2).offsetTop > inputs.get(4).offsetTop'))
  await shot('across')
  await key('Escape')
  await settle(1)
  await key('Escape')
  await settle(0)
  assert.equal(await read('words.childElementCount'),0)
  await key('+')
  await key('+')
  await settle(2)
  assert.equal(await read('words.querySelector(".current").getAttribute("aria-label")'),'Line 3')
  assert.deepEqual(await read('[document.activeElement.selectionStart,document.activeElement.selectionEnd]'),[2,6])
  await size(375,667)
  await until('width === 375 && !pending')
  await shot('phone')
  await click('#separate')
  await settle(2)
  assert.equal(await read('words.querySelectorAll(".linked").length'),1)
  await click('#link')
  await settle(2)
  await click(line(6))
  await settle(2)
  assert(await read('el("link").disabled'))
  await click(line(9))
  await settle(2)
  await click('#link')
  await settle(2)
  assert.equal(await read('words.querySelectorAll(".linked").length'),2)

  await send('Emulation.setEmulatedMedia',{features:[{name:'prefers-reduced-motion',value:'reduce'}]})
  await load()
  await until('el("hint").textContent && reduced.matches')
  for (let i=0;i<mode;i++) await click('#title')
  const paste = source => read(`(() => {
    const clipboardData = new DataTransfer()
    clipboardData.setData('text/plain',${source})
    document.dispatchEvent(new ClipboardEvent('paste',{clipboardData}))
  })()`)
  if (mode === 0) {
    // Compare the first and last identical letters, and the other rows,
    // while opening. A travelling reveal leaves a flat end here.
    await paste("'HHHH HHHH\\nHHHH HHHH\\nHHHH HHHH'")
    await settle(1)
    await scrub(1.82)
    const heights = await read(`(() => {
      const scale = ink.width / Math.min(width,720)
      const x = (ink.width-(width-58)*scale)/2
      return [1,2].flatMap(i => {
        const letters = marks[i].print.letters
        return [letters[0],letters.at(-1)].map(g => {
          const w = Math.floor((g.right-g.left)*scale)
          const y = ink.height/2+(i-1)*48*scale-18*scale
          const {data} = ctx.getImageData(x+g.left*scale,y,w,36*scale)
          let n = 0
          for (let r=0;r<36*scale;r++) {
            for (let c=0;c<w;c++) {
              if (data[4*(r*w+c)+3] > 96) { n++; break }
            }
          }
          return n
        })
      })
    })()`)
    assert(Math.min(...heights)>5 && Math.max(...heights)-Math.min(...heights)<=2,heights.join(','))
    await scrub(0)
  }
  await paste("'x'.repeat(8193)")
  assert.match(await read('el("hint").textContent'),/8,192/)
  await paste("Array.from({length:100000},(_,i)=>String(i)).join('\\n')")
  await settle(1)
  assert.equal(await read('words.childElementCount'),0)
  await reverse([1,1.1,1.5,1.9,2])
  // Follow the last mark through every group. Check the actual rendered controls.
  for (let level = 1; level <= 6; level++) {
    const n = await read('document.querySelectorAll("#marks button:not([hidden])").length')
    await click('#marks button:nth-child(' + n + ')')
    await settle(level+1)
  }
  assert.equal(await read('document.activeElement.value'),'99999')
  assert(await read('words.childElementCount <= 9'))
  await key('Escape')
  await settle(6)
  await click('#near')
  await settle(7)
  assert.equal(await read('document.activeElement.value'),'99999')
  assert.deepEqual(errors,[])
  console.log('Within browser checks passed')
} finally { stop() }
