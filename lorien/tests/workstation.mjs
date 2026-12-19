import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { pathToFileURL } from 'node:url'
import { chromium } from '../../ops-bench/tests/browser.mjs'
const { open, send, read, navigate, until, errors, stop } = chromium(process.argv[2])
const width = Number(process.argv[4] || 1200)
const frame = 'document.querySelector("iframe[title=Agents]")'
const doc = frame + '.contentDocument'
const get = (id) => doc + '.getElementById("' + id + '")'
const main = doc + '.querySelector("main")'
async function shot(name) {
  if (!process.env.LORIEN_FRAMES) return
  const s = await send('Page.captureScreenshot', { format: 'png' })
  writeFileSync('target/lab-' + name + width + '.png', Buffer.from(s.data, 'base64'))
}
const focus = (id) => until(doc + '.activeElement.id==="' + id + '"')
const arrived = async (id) => {
  await until(main + '.dataset.route==="' + id + '"&&' + main + '.dataset.settled==="true"')
  if (id) await focus('shell-' + id)
}
async function click(id) {
  const [x, y] = await read(
    '(()=>{let fr=' + frame + '.getBoundingClientRect(),r=' + get(id) +
      '.getBoundingClientRect();return [fr.x+r.x+r.width/2,fr.y+r.y+r.height/2]})()',
  )
  for (const type of ['mousePressed', 'mouseReleased']) {
    await send('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 })
  }
}
async function key(key, code) {
  for (const type of ['keyDown', 'keyUp']) {
    await send('Input.dispatchKeyEvent', { type, key, code: key, windowsVirtualKeyCode: code })
  }
}
const type = (text) => send('Input.insertText', { text })
const command = async (text) => {
  await type(text)
  await key('Enter', 13)
}
try {
  await open()
  await send('Emulation.setDeviceMetricsOverride', {
    width,
    height: width < 700 ? 700 : 840,
    deviceScaleFactor: 1,
    mobile: false,
  })
  if (width === 320) {
    await send('Emulation.setEmulatedMedia', {
      features: [{ name: 'prefers-reduced-motion', value: 'reduce' }],
    })
  }
  await navigate('Page.navigate', { url: pathToFileURL('target/lorien.html').href + '#agents' })
  await arrived('')
  if (process.argv[3] === 'webgpu') await until(main + '.dataset.renderer==="webgpu"')
  assert.equal(await read(doc + '.querySelectorAll(".visit").length'), 6)
  await shot('all')
  await click('keep-iris')
  await until(get('keep-iris') + '.ariaPressed==="true"')
  // Settled rectangles missed the terminal printing across the travellers.
  await read(`(() => {
    const doc = ${doc}
    window.overlaps = []
    window.watching = true
    function watch() {
      const panel = doc.querySelector('#region-nova')
      const log = panel.querySelector('.scrollback').getBoundingClientRect()
      const end = panel.getBoundingClientRect().bottom
      for (const name of doc.querySelectorAll('.visit strong')) {
        const rect = name.getBoundingClientRect()
        if (log.height > 1 && rect.top < end - 1 && rect.bottom > log.top &&
          rect.left < log.right && rect.right > log.left) window.overlaps.push(name.textContent)
      }
      if (window.watching) requestAnimationFrame(watch)
    }
    watch()
  })()`)
  await click('visit-nova')
  if (width > 700) {
    await until(
      main + '.dataset.settled==="false" && ' + get('back') + '.getBoundingClientRect().width>11',
    )
    await shot('turn')
  }
  await arrived('nova')
  assert.deepEqual(await read('(window.watching=false,window.overlaps)'), [])
  await command('help')
  await command('pause')
  const stamp = (id) => get('region-' + id) + '.querySelector(".reading").textContent'
  await until(get('region-nova') + '.textContent.includes("Paused")')
  await until(get('region-nova') + '.querySelector(".station").dataset.state==="Paused"')
  const before = Number((await read(stamp('nova'))).split(' ')[0].slice(1))
  await command('run 32')
  await until(stamp('nova') + '.startsWith("#' + (before + 32) + ' ")')
  await type('tail 6')
  await read(get('shell-nova') + '.setSelectionRange(2,5,"backward")')
  await shot('pair')
  const frozen = await read(stamp('nova')), rolling = await read(stamp('iris'))
  const transcript = get('region-iris') + '.querySelector(".scrollback>div")'
  await read(
    '(()=>{let n=' + transcript + ';while(n.firstChild)n=n.firstChild;' + doc +
      '.getSelection().setBaseAndExtent(n,0,n,2)})()',
  )
  await until(stamp('iris') + '!==' + JSON.stringify(rolling))
  assert.equal(await read(doc + '.getSelection().toString()'), '#1')
  assert.equal(await read(stamp('nova')), frozen)
  await click('visit-sol')
  await arrived('sol')
  await command('status')
  await shot('sol')
  await click('visit-nova')
  await arrived('nova')
  assert.deepEqual(
    await read(
      '((e)=>[e.value,e.selectionStart,e.selectionEnd,e.selectionDirection])(' + get('shell-nova') +
        ')',
    ),
    ['tail 6', 2, 5, 'backward'],
  )
  await click('keep-iris')
  await until(get('keep-iris') + '.ariaPressed==="false" && ' + main + '.dataset.settled==="true"')
  await focus('shell-nova')
  assert.equal(await read(stamp('nova')), frozen)
  assert.equal(await read(get('shell-nova') + '.selectionDirection'), 'backward')
  await shot('single')
  await key('Enter', 13)
  await key('ArrowUp', 38)
  assert.equal(await read(get('shell-nova') + '.value'), 'tail 6')
  await key('Escape', 27)
  await arrived('')
  await shot('back')
  await focus('visit-nova')
  await read(get('visit-echo') + '.focus()')
  await key('ArrowRight', 39)
  await arrived('echo')
  await type('status')
  await click('keep-echo')
  await until(get('keep-echo') + '.ariaPressed==="true"')
  await click('visit-kite')
  await arrived('kite')
  assert.equal(await read(get('shell-echo') + '.value'), 'status')
  assert.ok(await read(get('shell-echo') + '.inert'))
  await click('visit-echo')
  await arrived('echo')
  assert.equal(await read(get('shell-echo') + '.value'), 'status')
  await key('Escape', 27)
  await arrived('')
  await focus('visit-echo')
  if (width === 1200) {
    await click('visit-kite')
    await until(main + '.dataset.settled==="false"')
    await key('Escape', 27)
    await arrived('')
    await focus('visit-kite')
  }
  assert.deepEqual(errors, [])
  console.log('Agent workstation passed', width, process.argv[3])
} finally {
  stop()
}
