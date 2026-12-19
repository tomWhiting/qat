import { division, landings, travel } from './travel.mjs'
/* study imports */
const { instance: { exports: core } } = await WebAssembly.instantiate(
  Uint8Array.from(atob('/* wasm */'), (c) => c.charCodeAt(0)),
)
const wheelLanding = landings(core)
const $ = (s) => document.querySelector(s)
const stage = $('main'), quiet = matchMedia('(prefers-reduced-motion: reduce)')
let W, H, dpr, surface = $('canvas')
/* painter */
const name = document.documentElement.dataset.study
const motion = travel([0, 0, 0])
const steps = motion.values, trail = [], origins = [], parts = new Map(), centres = new Map()
let depth = 0, request = 0, paint = name === 'Relay' ? null : paper(surface), landing, drag, restore
const visible = () => !document.hidden && !globalThis.frameElement?.parentElement.inert
const mix = (a, b, t) => a + (b - a) * t
const clamp = (v, a = 0, b = 1) => Math.max(a, Math.min(b, v))
const ink = [0x80ebd1, 0xffbd77, 0xb9abff, 0x8bc6ff], rule = 0x344d68
function rows(n, top = 0, h = H) {
  const key = [n, top, h].join()
  if (!centres.has(key)) {
    const p = core.lorien_rows(top, h, n)
    if (!p) throw Error('Invalid row bounds')
    centres.set(key, new Float64Array(core.memory.buffer, p, n).slice())
  }
  return centres.get(key)
}
function line(x, y, u, v, w = 1, c = rule) {
  stroke(x, y, u, v, w, c)
}
function dot(x, y, d = 8, c = ink[0]) {
  line(x, y, x, y, d, c)
}
function path(n, at, w, c) {
  let [x, y] = at(0)
  for (let i = 1; i <= n; i++) {
    const [u, v] = at(i / n)
    line(x, y, u, v, w, c)
    x = u
    y = v
  }
}
// Keep changing words in their existing slot. The old line rolls out
// over the same edge that the next line rolls in through.
function write(el, value) {
  const previous = el.textContent
  if (previous === value) return
  if (
    previous && value && !quiet.matches &&
    (!stage.contains(el) || el.id === 'report' || el.id === 'reply') &&
    previous.replace(/[0-9.]+/g, '') !== value.replace(/[0-9.]+/g, '')
  ) {
    const fresh = document.createElement('span')
    const line = document.createElement('span')
    line.textContent = value
    fresh.append(line)
    fresh.className = 'incoming'
    el.replaceChildren(fresh)
    // The outgoing text is visual only. Keep textContent and accessible names current.
    fresh.dataset.was = previous
  } else el.textContent = value
}
function place(id, tag, label, x, y, width, cls = '', scale = 1) {
  let el = parts.get(id)
  if (!el) {
    el = document.createElement(tag)
    el.id = id
    parts.set(id, el)
    stage.append(el)
  }
  el.seen = true
  if (el.className !== cls) el.className = cls
  const transform = 'translate(' + x + 'px,' + y + 'px) translate(-50%,-50%) scale(' + scale + ')'
  el.style.pointerEvents = scale < .99 ? 'none' : ''
  if (tag === 'button') el.inert = scale < .99
  if (el.style.transform !== transform) el.style.transform = transform
  if (width) el.style.width = width + 'px'
  if (tag === 'input' || tag === 'textarea') el.ariaLabel = label
  else if (label !== null) write(el, label)
  return el
}
function button(id, text, x, y, w, click, cls = '', scale) {
  const el = place(id, 'button', text, x, y, w, cls, scale)
  el.onclick = (event) => {
    if (motion.moving || score.travelling) return
    if (score.layers) click(event)
    else click()
  }
  return el
}
function caption(...args) {
  return place(args[0], 'span', ...args.slice(1))
}
function invalidate() {
  if (!request && visible()) request = requestAnimationFrame(draw)
}
function move(next, ms = 680) {
  depth = next
  motion.to(steps.map((_, i) => Number(i < depth)), performance.now(), quiet.matches ? 0 : ms)
  invalidate()
}
function enter(key, focus = 'next') {
  if (depth >= steps.length || motion.moving) return
  trail[depth] = key
  origins[depth] = document.activeElement.id
  restore = focus
  move(depth + 1)
}
function back() {
  if (score.retreat?.()) return
  if (!depth || (motion.moving && steps[depth] > 0)) return
  restore = origins[depth - 1] || 'next'
  move(depth - 1)
}
function heading(context, title, status, next, go, action, act, reverse = go === back) {
  write($('#context'), context)
  write($('h1'), title)
  write($('output'), status)
  for (const [id, text, click] of [['#next', next, go], ['#action', action, act]]) {
    const b = $(id)
    b.inert = !text
    b.classList.toggle('stowed', !text)
    b.onclick = id === '#next' && !reverse
      ? () => {
        if (!motion.moving) click?.()
      }
      : click ?? null
    if (text) write(b, text)
  }
  const backSize = score.backSize ?? steps[0]
  $('#back').inert = !backSize
  $('#back').style.transform = 'scaleX(' + backSize + ')'
  $('#back').style.width = 38 * backSize + 'px'
}
$('#back').onclick = back
const api = {
  steps,
  wheelLanding,
  get pen() {
    return used
  },
  division,
  travel,
  distance: core.lorien_distance,
  retarget(key, origin) {
    if (!depth) return
    trail[depth - 1] = key
    if (origin) origins[depth - 1] = origin
  },
  rows,
  ...(name === 'Relay' ? {} : { line, dot, path }),
  ink,
  rule,
  mix,
  clamp,
  caption,
  place,
  button,
  heading,
  enter,
  back,
  invalidate,
  get moving() {
    return motion.moving
  },
  get depth() {
    return depth
  },
  get width() {
    return W
  },
  get height() {
    return H
  },
  get quiet() {
    return quiet.matches
  },
  preview(f) {
    motion.to([clamp(f), 0, 0], performance.now(), 0)
    invalidate()
  },
  settle(n, key) {
    if (n) trail[0] = key
    move(n, 360)
  },
}
const mount = /* make study */ null
const score = mount(name, api, core)
// Native buttons can keep their DOM identity while their action changes.
// Guard the browser's deferred activation as well as the score's own press.
if ('presentation' in score) {
  let pointer, space
  addEventListener('pointerdown', (e) => {
    if (e.isPrimary && !e.button) pointer = score.presentation
  }, true)
  addEventListener('click', (e) => {
    if (!e.detail || !e.target.closest('button')) return
    if (pointer !== score.presentation) {
      e.preventDefault()
      e.stopImmediatePropagation()
    }
  }, true)
  addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && e.repeat && e.target.closest('button')) e.preventDefault()
    if (e.key === ' ' && !e.repeat) space = score.presentation
  }, true)
  addEventListener('keyup', (e) => {
    if (e.key === ' ' && e.target.closest('button') && space !== score.presentation) {
      e.preventDefault()
    }
  }, true)
}
function compose(now) {
  try {
    if (score.layers) {
      const owner = score.layers.begin(W, innerHeight, stage.offsetTop)
      score.draw(now, owner)
      score.layers.shift = score.shift
    } else score.draw(now)
    for (const [id, el] of parts) {
      if (!el.seen) {
        el.remove()
        parts.delete(id)
      }
    }
    score.lettering?.(score.layers, stage, parts)
    if (score.layers) used = score.layers.finish(strokes)
    if (stage.dataset.refused) delete stage.dataset.refused
    return true
  } catch (error) {
    if (!score.layers) throw error
    stage.dataset.settled = 'false'
    stage.dataset.refused = 'true'
    console.error(error)
    return false
  }
}
function draw(now) {
  request = 0
  if (!visible() || !paint) return
  const start = performance.now()
  motion.advance(now, quiet.matches)
  for (const el of parts.values()) el.seen = false
  used = 0
  if (!compose(now)) return
  const submitted = performance.now()
  paint()
  score.sample?.(start, submitted - start, performance.now() - submitted)
  const route = score.route ?? trail.slice(0, depth).join('/')
  if (stage.dataset.route !== route) stage.dataset.route = route
  stage.dataset.depth = score.depth ?? depth
  stage.dataset.settled = !motion.moving && !score.travelling
  if (!motion.moving && !score.travelling && restore) {
    const target = document.getElementById(restore)
    // With reduced motion an input can still be focused in the very
    // frame in which it becomes inert. Honour a newer usable focus.
    const active = document.activeElement
    if (
      active.closest('[inert]') ||
      (!stage.contains(active) && (!active.id || ['next', 'back'].includes(active.id)))
    ) {
      const dest = target && !target.hidden && !target.inert ? target : $('#next')
      dest.focus({ preventScroll: true })
    }
    restore = null
  }
  if (motion.moving || score.running?.()) invalidate()
}
function size() {
  cancel()
  W = stage.clientWidth
  H = stage.clientHeight
  dpr = Math.min(2, devicePixelRatio)
  surface.width = Math.round(W * dpr)
  surface.height = Math.round((score.layers ? innerHeight : H) * dpr)
  centres.clear()
  invalidate()
}
function install(canvas, paintFrame, kind) {
  if (canvas !== surface) {
    canvas.ariaHidden = 'true'
    surface.replaceWith(canvas)
    surface = canvas
  }
  paint = paintFrame
  stage.dataset.renderer = kind
  size()
}
function xy(e) {
  const r = stage.getBoundingClientRect()
  return [e.clientX - r.left, e.clientY - r.top]
}
function cancel() {
  if (!drag) return
  const old = drag
  drag = null
  old.cancel?.()
  invalidate()
}
stage.onpointerdown = (e) => {
  if (e.button || !e.isPrimary || motion.moving || drag) return
  const gesture = e.target === surface && score.press
    ? score.press(...xy(e))
    : score.start?.(e.target.id, ...xy(e))
  if (!gesture) return
  e.preventDefault()
  if (gesture.move) {
    stage.tabIndex = -1
    stage.focus({ preventScroll: true })
  }
  drag = { ...gesture, id: e.pointerId }
  stage.setPointerCapture(e.pointerId)
}
stage.onpointermove = (e) => {
  if (!drag && score.hover && !motion.moving) score.hover(...xy(e))
  if (drag?.id !== e.pointerId || !drag.move) return
  drag.move(...xy(e))
  invalidate()
}
stage.onpointerleave = () => score.hover?.(-100, -100)
stage.onpointerup = (e) => {
  if (drag?.id !== e.pointerId) return
  const old = drag
  drag = null
  old.end?.(...xy(e))
  invalidate()
}
stage.onlostpointercapture = stage.onpointercancel = (e) => {
  if (e.pointerId === drag?.id) cancel()
}
stage.onclick = (e) => {
  // A captured press already resolved or cancelled its own release.
  if (score.press && e.detail) return
  if (e.target === surface && !motion.moving) score.hit?.(...xy(e))
}
stage.addEventListener('wheel', (e) => {
  if (drag || !e.deltaY) return
  if (score.ownsWheel) {
    if (!score.ownsWheel(e)) return
  } else if (e.ctrlKey || e.target.closest('input,textarea,[data-scroll]')) return
  const delta = -e.deltaY * (e.deltaMode ? 24 : 1)
  e.preventDefault()
  if (score.roll) {
    score.roll(delta, ...xy(e), e.timeStamp)
    return
  }
  if (landing && !landing(delta, e.timeStamp, motion.moving || !!score.travelling)) return
  if (Math.abs(delta) < 3) return
  landing = wheelLanding(Math.sign(delta), e.timeStamp, Math.abs(delta))
  if (delta < 0) back()
  else if (!motion.moving && !score.hit?.(...xy(e))) score.forward?.()
}, { passive: false })
addEventListener('keydown', (e) => {
  if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey) return
  if (e.key === 'Escape') {
    e.preventDefault()
    if (drag) cancel()
    else back()
    return
  }
  if (e.target.matches('textarea,input') || drag || e.repeat) return
  if (e.target.closest('[data-scroll]')) return
  if (e.key === 'ArrowLeft') back()
  else if (e.key === 'ArrowRight' && !motion.moving) score.forward?.()
})
function suspend() {
  cancel()
  cancelAnimationFrame(request)
  request = 0
  landing = null
  score.pause?.()
}
addEventListener('blur', cancel)
addEventListener('lorien:leave', suspend)
addEventListener('lorien:enter', invalidate)
addEventListener('pagehide', suspend)
addEventListener('pageshow', invalidate)
document.addEventListener('visibilitychange', () => document.hidden ? suspend() : invalidate())
quiet.addEventListener('change', invalidate)
if (score.layers) {
  // A rejected candidate can have moved the invisible native controls.
  // Never give an action to a target the user has not seen. Retry on input.
  for (const event of ['pointerdown', 'click', 'wheel', 'keydown', 'beforeinput']) {
    addEventListener(event, (e) => {
      if (!stage.dataset.refused || e.key === 'Escape') return
      e.preventDefault()
      e.stopImmediatePropagation()
      invalidate()
    }, { capture: true, passive: false })
  }
  $('#back').removeAttribute('title')
  // A lost device gets one replacement attempt. Keep the native editing
  // surface, route and selection in place while the new GPU is prepared.
  score.layers.unavailable = () => {
    if (paint) {
      paint = null
      stage.dataset.renderer = 'recovering'
      accelerate(install, score.layers).catch(score.layers.unavailable)
      return
    }
    stage.dataset.renderer = 'unavailable'
    const info = document.createElement('p')
    info.setAttribute('role', 'alert')
    info.textContent = 'Relay requires WebGPU. No GPU surface is available in this browser.'
    document.querySelector('article').replaceChildren(info)
  }
  for (
    const event of [
      'input',
      'focusin',
      'focusout',
      'selectionchange',
      'scroll',
      'pointerover',
      'pointerout',
    ]
  ) document.addEventListener(event, invalidate, true)
} else install(surface, paint, 'canvas')
new ResizeObserver(size).observe(stage)
accelerate(install, score.layers).catch((error) => {
  if (score.layers) {
    console.error(error)
    score.layers.unavailable()
  }
})
