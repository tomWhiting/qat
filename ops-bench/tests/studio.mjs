import assert from 'node:assert/strict'
import { pathToFileURL } from 'node:url'
import { chromium } from './browser.mjs'
const [browser, file] = process.argv.slice(2)
assert(browser && file, 'node studio.mjs CHROMIUM STUDIO_HTML')
const { open, stop, click, navigate, send, read, until, errors } = chromium(browser)
async function press(x, y) {
  for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) {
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
async function tab(n) {
  await click('#designs button:nth-child(' + n + ')')
  await until('current().ready && index===' + (n - 1))
  // ready survives being hidden. Wait for this layout to expose the
  // frame before requesting visible elements or sending pointer input.
  await read(`new Promise(resolve => {
    const observer = new IntersectionObserver(([entry]) => {
      if (!entry.isIntersecting) return
      observer.disconnect()
      resolve(true)
    })
    observer.observe(current().frame)
  })`)
}
async function select(label) {
  await click('#elements')
  // The last list stays in the closed dialog until this frame replies.
  await until('document.querySelector("dialog[open] .matches")')
  assert(await read('!!document.querySelector(".matches button")'), 'empty element picker')
  const before = await read('document.querySelectorAll("#targets .chip").length')
  await read(
    'Array.from(document.querySelectorAll(".matches button")).find(x=>x.textContent.toLowerCase().includes(' +
      JSON.stringify(label) + ')).click()',
  )
  await until('document.querySelectorAll("#targets .chip").length===' + (before + 1))
}
const type = async (text) => {
  await read('document.querySelector("#text").focus()')
  await send('Input.insertText', { text })
}
try {
  await open()
  await send('Page.addScriptToEvaluateOnNewDocument', {
    source: `
    window.SpeechRecognition=class {
      start(){window.rec=this;this.onstart()}
      stop(){this.onend()}
    }
    const create=URL.createObjectURL.bind(URL)
    URL.createObjectURL=blob=>{window.output=blob.text();return create(blob)}
    HTMLAnchorElement.prototype.click=function(){if(!this.download)throw Error('Unexpected link')}
  `,
  })
  await navigate('Page.navigate', { url: pathToFileURL(file).href })
  await until('document.querySelectorAll("#designs button").length===5 && current().ready')
  for (let i = 1; i <= 5; i++) {
    await tab(i)
    await select('')
  }
  assert.equal(await read('document.querySelector("#context").textContent'), '5 selected')
  for (let i = 0; i < 5; i++) await click('#targets .chip button:last-child')
  await tab(1)
  // Click Select as a user would. A scripted click can pass through a
  // closing dialog and overtake the frame switch.
  await press(...await read(`(() => {
    const r = document.querySelector('#pick').getBoundingClientRect()
    return [r.x + r.width / 2, r.y + r.height / 2]
  })()`))
  await until('picking')
  // The frame processes mode before answering the next bridge message.
  await read(`new Promise(resolve => {
    const frame = current().frame.contentWindow
    function received(e) {
      if (e.source !== frame || e.data?.kind !== 'snapshot') return
      removeEventListener('message', received)
      resolve(true)
    }
    addEventListener('message', received)
    send('snapshot')
  })`)
  // Select actual chart marks without triggering the proposal's navigation.
  const expected = []
  for (const [x, y, id] of [[195, 357, 'mark-flat'], [539, 430, 'mark-nested']]) {
    // A ready but recently hidden frame can still be behind the picker's backdrop.
    await until(`document.elementFromPoint(${x}, ${y}) === current().frame`)
    await press(x, y)
    expected.push(id)
    await until('document.querySelectorAll("#targets .chip").length===' + expected.length)
    assert.deepEqual(await read('state.targets.map(t => t.id)'), expected)
  }
  await tab(2)
  await read(
    'const lensControl=document.querySelector("#lens");lensControl.value="1";lensControl.dispatchEvent(new Event("change"))',
  )
  await select('region')
  await type('\nCross-design note')
  await navigate('Page.reload')
  await until('current().ready && document.querySelectorAll("#targets .chip").length===3')
  assert.deepEqual(await read('state.targets.slice(0, 2).map(t => t.id)'), expected)
  assert.equal(await read('document.querySelector("#text").value'), '\nCross-design note')
  await click('#mic')
  assert.equal(await read('!!window.rec'), false)
  await click('#body .solid')
  await read('rec.onresult({resultIndex:0,results:[{isFinal:true,0:{transcript:"dictated"}}]})')
  await click('#mic')
  await type(' corrected')
  await click('#add')
  await click('article .chip button')
  await until('current().ready && index===0')
  await click('[aria-label="Edit note"]')
  await click('#targets .chip:nth-child(2) button:last-child')
  await click('#add')
  await type('unpublished draft')
  await click('#export')
  await read(
    'Array.from(document.querySelectorAll("#body button")).find(b=>b.textContent==="Download JSON").click()',
  )
  const saved = JSON.parse(await read('window.output'))
  assert.equal(saved.notes.length, 1)
  assert.equal(saved.notes[0].text, '\nCross-design note dictated corrected')
  assert.deepEqual(saved.notes[0].targets.map((t) => t.key), ['A', 'B'])
  for (const t of saved.notes[0].targets) {
    assert(t.id && t.label && t.version.length === 64)
    assert(!('notes' in t.state || 'draft' in t.state))
  }
  assert(!JSON.stringify(saved).includes('unpublished draft'))
  await click('#close')
  await click('#hide')
  await until('current().frame.offsetWidth===innerWidth')
  assert.deepEqual(errors, [])
  console.log(
    'Five proposals, grouped selection, reload, simulated speech, edit and private export passed.',
  )
} finally {
  stop()
}
