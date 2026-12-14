// Opt-in: exercise the real whole-trace deadline twice without a room,
// service or archive. Each case deliberately consumes the 18 second budget.
import assert from 'node:assert/strict'
import { chromium } from './browser.mjs'

const [browser] = process.argv.slice(2)
assert(browser, 'node browser-stall.mjs CHROMIUM')
const secret = 'private-scratch-marker'
const html = `<main id="float" data-mode="quick">
  <nav id="tools"><button id="pages">Designs</button></nav>
  <aside id="drawer" inert></aside><textarea id="${secret}">${secret}</textarea>
</main>`

async function stall(during) {
  const client = chromium(browser)
  try {
    await client.open()
    await client.navigate('Page.navigate', { url: 'data:text/html,' + encodeURIComponent(html) })
    await client.read('document.querySelector("#pages").focus()')
    await client.until(`document.activeElement.id==="pages" && Boolean("${secret}")`)
    if (during) {
      await client.read('document.querySelector("textarea").focus()')
      await client.until(`document.activeElement.id==="never-${secret}"`)
    } else {
      await client.read(`new Promise(()=>{void "${secret}"})`)
    }
    assert.fail('The deliberately stalled step returned')
  } catch (error) {
    assert.match(error.message, /^Review trace stalled/)
    return error.message
  } finally {
    client.stop()
  }
}

const traces = await Promise.all([stall(false), stall(true)])
for (const [i, trace] of traces.entries()) {
  assert(!trace.includes(secret), 'Diagnostic leaked private data or the predicate')
  assert.match(trace, /^Review trace stalled at \d+ms/)
  assert.match(trace, /^last completed wait: until #\d+ .*browser-stall\.mjs:\d+.* in \d+ms/m)
  assert.match(trace, /mode=quick tools=active drawer=inert/)
  if (i === 0) {
    assert.match(trace, /^pending: Runtime\.evaluate #\d+ .*browser-stall\.mjs:\d+.* for \d+ms/m)
    assert.doesNotMatch(trace, /^pending: until/m)
    assert.match(trace, /focus=pages /)
  } else {
    assert.match(trace, /^pending: until #\d+ .*browser-stall\.mjs:\d+.* for \d+ms/m)
    assert.match(trace, /focus=textarea /)
    assert.notEqual(
      trace.match(/pending: until #(\d+)/)[1],
      trace.match(/completed wait: until #(\d+)/)[1],
    )
  }
  console.log(trace)
}
