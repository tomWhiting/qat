const examples = /* examples */ []
const nav = document.querySelector('nav')
const main = document.querySelector('main')
const packs = new Map()
function load(key) {
  if (!packs.has(key)) {
    packs.set(
      key,
      new Promise((resolve, reject) => {
        const script = document.createElement('script')
        script.src = './studies/' + key + '.js'
        script.onload = () => {
          const html = script.study
          script.remove()
          if (typeof html === 'string') resolve(html)
          else reject(key)
        }
        script.onerror = () => {
          script.remove()
          reject(key)
        }
        document.head.append(script)
      }),
    )
  }
  return packs.get(key)
}
// Only studies that request the common core pull it in. Each instance owns
// its mutable memory, while the tab reads the shared binary once.
async function documentFor(key) {
  const html = await load(key)
  if (!html.includes('/* wasm */')) return html
  const wasm = await load('geometry')
  return html.replace('/* wasm */', () => wasm)
}
const pages = examples.map(([name, mark, pack = 'scores']) => {
  const link = document.createElement('a')
  link.href = '#' + name.toLowerCase()
  link.innerHTML = `<svg aria-hidden="true" viewBox="0 0 24 24"><path d="${mark}"/></svg>`
  link.append(name)
  nav.append(link)
  const page = document.createElement('section')
  main.append(page)
  return { page, link, name, pack }
})

let current
function show() {
  const next = pages.find((p) => p.link.hash === location.hash) ?? pages[0]
  if (next === current) return
  const index = pages.indexOf(next)
  if (current?.page.contains(document.activeElement)) next.link.focus({ preventScroll: true })
  const previous = current
  current = next
  document.title = next.name + ' · Lorien'
  next.link.scrollIntoView({ inline: 'nearest', block: 'nearest' })
  for (const [i, { page, link }] of pages.entries()) {
    if (i === index) {
      link.setAttribute('aria-current', 'page')
      page.inert = false
    } else {
      link.removeAttribute('aria-current')
      page.style.setProperty('--side', i < index ? '-100%' : '100%')
      page.inert = true
    }
  }
  // An offscreen frame is still in a visible tab. Explicitly suspend sound.
  const win = previous?.page.firstElementChild?.contentWindow
  win?.dispatchEvent(new Event('lorien:leave'))
  if (next.page.firstElementChild?.contentWindow) {
    next.page.firstElementChild.contentWindow.dispatchEvent(new Event('lorien:enter'))
    return
  }
  documentFor(next.pack).then((html) => {
    if (next !== current || next.page.firstElementChild) return
    const frame = document.createElement('iframe')
    frame.title = next.name
    frame.srcdoc = html.replace('STUDY_NAME', next.name)
    next.page.replaceChildren(frame)
  }, (key) => {
    packs.delete(key)
    next.page.textContent = 'Missing studies/' + key +
      '.js. Keep the studies folder next to lorien.html and reload.'
  })
}
nav.onkeydown = (event) => {
  if (event.altKey || event.metaKey || event.ctrlKey || event.shiftKey) return
  const index = pages.findIndex((p) => p.link === event.target)
  const last = pages.length - 1
  const to = {
    ArrowLeft: index ? index - 1 : last,
    ArrowRight: index === last ? 0 : index + 1,
    Home: 0,
    End: last,
  }[event.key]
  if (to === undefined) return
  event.preventDefault()
  pages[to].link.focus()
  pages[to].link.click()
}
addEventListener('hashchange', show)
show()
