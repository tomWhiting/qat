import assert from 'node:assert/strict'
import { pathToFileURL } from 'node:url'
import { chromium } from './browser.mjs'
const [browser, file] = process.argv.slice(2)
assert(browser && file, 'node studio.mjs CHROMIUM STUDIO_HTML')
const { open, stop, click, navigate, send, read, until, errors } = chromium(browser)
async function tab(n) {
  await click('#designs button:nth-child(' + n + ')')
  await until('current().ready && index===' + (n - 1))
}
async function select(label) {
  await click('#elements')
  await until('document.querySelector(".matches button")')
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
  await click('#pick')
  // Select actual chart marks without triggering the proposal's navigation.
  for (const [x, y] of [[195, 357], [539, 430]]) {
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
  await until('document.querySelectorAll("#targets .chip").length===2')
  await tab(2)
  await read(
    'const lensControl=document.querySelector("#lens");lensControl.value="1";lensControl.dispatchEvent(new Event("change"))',
  )
  await select('region')
  await type('\nCross-design note')
  await navigate('Page.reload')
  await until('current().ready && document.querySelectorAll("#targets .chip").length===3')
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
