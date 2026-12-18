// A conversation is a pair of endpoints. Its messages are the only cars.
// The playback clock steps through records in order. It does not measure latency.
frame.metro = (() => {
  const surface = document.createElement('section')
  surface.id = 'metro'
  surface.ariaLabel = 'Message replay · simulated'
  surface.hidden = true
  surface.innerHTML = `<svg class="rail" aria-hidden="true"></svg>
 <div class="stops"></div>
 <button class="centre" aria-label="All conversations"><span></span><small></small></button>
 <button class="car"><svg viewBox="0 0 36 16" aria-hidden="true"><path d="M6 1H23Q28 1 34 8Q28 15 23 15H6Q2 15 2 11V5Q2 1 6 1Z"/><path class="windows" d="M8 5V11M14 5V11M20 5V11M26 6L28 8L26 10"/></svg></button>
 <div class="work"></div>
 <div class="trip">
 <div class="caption"><button class="play"><svg aria-hidden="true" viewBox="0 0 20 20"><path/></svg></button>
 <time></time><span></span><small></small></div>
 <div class="strip"><svg aria-hidden="true"></svg><input aria-label="Message in time order" type="range" min="0" step="1"></div>
 <button class="dispatch"><span></span><svg viewBox="0 0 20 20" aria-hidden="true"><path d="M2 10h15m-6-6 6 6-6 6"/></svg></button>
 </div>`
  document.body.append(surface)
  const get = (s) => surface.querySelector(s),
    rail = get('.rail'),
    centre = get('.centre'),
    car = get('.car'),
    work = get('.work'),
    trip = get('.trip'),
    play = get('.play'),
    strip = get('input'),
    words = get('.dispatch')
  const colors = ['#6ddbc9', '#ffb479', '#9eacf9', '#f68faa', '#8ac6ff', '#d9d781']
  const svg = (parent, name, props) => {
    const el = document.createElementNS('http://www.w3.org/2000/svg', name)
    for (const [key, v] of Object.entries(props)) el.setAttribute(key, v)
    parent.append(el)
    return el
  }
  const putAt = (el, x, y) => {
    el.style.left = x + 'px'
    el.style.top = y + 'px'
  }
  let place,
    owner,
    lines,
    all,
    events,
    chosen,
    current,
    selected,
    playing,
    progress,
    prev,
    layoutKey,
    visible = false
  let away = null, restore = null
  const memory = new Map()
  const period = 3600
  function bind(p) {
    place = p
    owner = p.up.e.id
    layoutKey = ''
    get('.stops').replaceChildren()
    lines = p.kids.map((talk, i) => {
      const peer = talk.e.pair.find((x) => x !== owner)
      const button = document.createElement('button')
      button.className = 'stop'
      const col = colors[i % colors.length]
      button.style.setProperty('--route', col)
      button.append(document.createElement('span'), document.createElement('small'))
      button.firstChild.textContent = peer
      button.lastChild.textContent = talk.kids.length
      button.ariaLabel = peer + ' · ' + talk.kids.length + ' messages'
      get('.stops').append(button)
      const line = { peer, talk, button, col }
      button.onclick = () => filter(chosen === line ? null : line)
      return line
    })
    all = lines.flatMap((line) =>
      line.talk.kids.map((item) => ({ line, item, out: item.e.by === owner }))
    ).sort((a, b) => a.item.e.name.localeCompare(b.item.e.name))
    centre.firstChild.textContent = owner
    centre.lastChild.textContent = all.length
    const saved = memory.get(p.e.id)
    current = all.find((e) => e.item.e.id === saved?.id) ?? all[0]
    playing = !calm && !saved
    filter(lines.find((l) => l.peer === saved?.peer) ?? null, true)
  }
  function filter(line, initial = false) {
    chosen = line
    events = line ? all.filter((e) => e.line === line) : all
    for (const l of lines) l.button.ariaPressed = String(l === line)
    centre.ariaPressed = String(!line)
    strip.max = String(events.length - 1)
    work.replaceChildren()
    if (line) {
      const tasks = place.up.kids.filter((q) =>
        q.e.kind === 'task' && q.e.people.includes(line.peer) && q.e.people.includes(owner)
      )
      for (const task of tasks) {
        const btn = document.createElement('button')
        btn.textContent = task.e.name
        btn.ariaLabel = 'Shared task · ' + task.e.name
        btn.onclick = () => openPlace(task, btn)
        work.append(btn)
      }
    }
    if (!initial && !calm && work.children.length) {
      work.animate([{ clipPath: 'inset(0 0 100%)' }, { clipPath: 'inset(0)' }], {
        duration: 320,
        easing: 'ease-out',
      })
    }
    const next = events.includes(current)
      ? current
      : events.find((e) => e.item.e.name >= current.item.e.name) ?? events[0]
    ticks()
    if (!initial) playing = false
    select(events.indexOf(next), initial && playing ? 0 : .5)
  }
  function ticks() {
    const track = get('.strip svg')
    track.replaceChildren()
    const w = 1000
    track.setAttribute('viewBox', '0 0 ' + w + ' 36')
    track.setAttribute('preserveAspectRatio', 'none')
    for (const [i, event] of events.entries()) {
      const x = w * i / Math.max(1, events.length - 1)
      const length = 4 + pill(event.item.e) * 13
      event.tick = svg(track, 'path', {
        d: 'M' + x + ' 18v' + (event.out ? -length : length),
        stroke: event.line.col,
        'stroke-width': 2,
        'vector-effect': 'non-scaling-stroke',
        'stroke-linecap': 'round',
      })
    }
  }
  function select(i, phase = .5) {
    selected = i
    current = events[i]
    const { line, item, out } = current
    const from = out ? owner : line.peer, to = out ? line.peer : owner
    memory.set(place.e.id, { id: item.e.id, peer: chosen?.peer })
    progress = phase
    prev = null
    surface.style.setProperty('--active', line.col)
    for (const l of lines) l.button.classList.toggle('active', l === line)
    strip.value = String(i)
    strip.ariaValueText = item.e.name + ' · ' + from + ' to ' + to + ' · ' + (i + 1) + ' of ' +
      events.length
    get('time').textContent = item.e.name
    get('.caption span').textContent = from + '  →  ' + to
    get('.caption small').textContent = (i + 1) + ' / ' + events.length
    words.firstChild.textContent = item.e.text
    words.ariaLabel = 'Open message · ' + strip.ariaValueText + ' · ' + item.e.text
    car.ariaLabel = words.ariaLabel
    for (const e of events) e.tick.setAttribute('opacity', e === current ? 1 : .48)
    get('.strip').style.setProperty('--at', (100 * i / Math.max(1, events.length - 1)) + '%')
    controls()
  }
  function controls() {
    play.ariaLabel = playing ? 'Pause replay' : 'Play messages in order'
    play.querySelector('path').setAttribute('d', playing ? 'M7 4V16M13 4V16' : 'M6 4L15 10L6 16Z')
  }
  function pause() {
    playing = false
    controls()
  }
  function openPlace(p, button) {
    pause()
    surface.inert = true
    away = {
      place: place.e.id,
      id: p.e.id,
      button: button === words ? 'words' : button === car ? 'car' : p.e.id,
    }
    go(p)
  }
  function back(h) {
    if (!away || h.e.id !== away.id) return false
    const home = ups(h).find((k) => k.e.id === away.place) ?? truly(away.place)
    if (!home) return false
    surface.inert = true
    restore = away.button
    away = null
    go(home, null, .75)
    return true
  }
  centre.onclick = () => filter(null)
  play.onclick = () => {
    if (playing) {
      pause()
      return
    }
    if (selected === events.length - 1 && progress >= 1) select(0, 0)
    prev = null
    playing = true
    controls()
  }
  strip.oninput = () => {
    pause()
    select(+strip.value)
  }
  strip.onfocus = pause
  strip.onkeydown = (e) => {
    if (e.key === 'Enter') {
      e.preventDefault()
      openPlace(current.item, words)
    }
  }
  car.onclick = () => openPlace(current.item, car)
  words.onclick = () => openPlace(current.item, words)
  // The train and the words must still refer to the same event on release.
  for (const b of [car, words]) {
    b.onfocus = pause
    b.onpointerdown = pause
    b.onpointerenter = (e) => {
      if (e.pointerType === 'mouse') pause()
    }
  }
  document.addEventListener('visibilitychange', () => {
    if (document.hidden && place) pause()
  })

  function layout() {
    const compact = W < 640
    const span = Math.min(720, W - (compact ? 94 : 182))
    const dh = Math.max(57, Math.min(132, (H - 306) / 2, span * .42))
    const x = W / 2, y = Math.max(94 + dh, (H - 150) / 2)
    rail.replaceChildren()
    putAt(centre, x, y)
    const rr = compact ? 26 : 34
    const paths = []
    const split = Math.ceil(lines.length / 2)
    for (const [i, l] of lines.entries()) {
      const side = i < split ? 1 : -1
      const rows = side === 1 ? split : lines.length - split
      const row = (i % split) - (rows - 1) / 2
      const sy = y + row * dh
      const sx = x + span / 2 * side
      const d = Math.abs(sy - y), sign = Math.sign(row)
      const elbow = Math.min(15, d / 3, Math.max(0, span / 2 - d) / 3)
      const bx = x + side * d
      const route = d
        ? 'M' + x + ' ' + y + ' L' + (bx - side * elbow) + ' ' + (sy - sign * elbow) + ' Q' + bx +
          ' ' + sy + ' ' + (bx + side * elbow) + ' ' + sy + ' H' + sx
        : 'M' + x + ' ' + y + ' H' + sx
      l.path = svg(rail, 'path', {
        d: route,
        stroke: l.col,
        'stroke-width': compact ? 3 : 4,
        'stroke-linecap': 'round',
        fill: 'none',
      })
      l.len = l.path.getTotalLength()
      l.path.style.pointerEvents = 'none'
      const hit = svg(rail, 'path', {
        d: route,
        'stroke-width': 24,
        fill: 'none',
        stroke: 'transparent',
      })
      hit.style.pointerEvents = 'stroke'
      hit.style.cursor = 'pointer'
      hit.onclick = () => l.button.click()
      paths.push({ sx, sy, l })
      putAt(l.button, sx, sy)
    }
    for (const { sx, sy, l } of paths) {
      svg(rail, 'circle', {
        cx: sx,
        cy: sy,
        r: compact ? 8 : 10,
        stroke: l.col,
        'stroke-width': 3,
        fill: '#121820',
      })
      svg(rail, 'circle', { cx: sx, cy: sy, r: 3, fill: l.col })
    }
    svg(rail, 'circle', {
      cx: x,
      cy: y,
      r: rr,
      fill: '#131b22',
      stroke: '#0d1319',
      'stroke-width': 6,
    })
    let a = -Math.PI / 2
    for (const l of [...lines.slice(0, split), ...lines.slice(split).reverse()]) {
      const delta = 2 * Math.PI * l.talk.kids.length / all.length
      const arc = svg(rail, 'circle', {
        cx: x,
        cy: y,
        r: rr,
        fill: 'none',
        stroke: l.col,
        'stroke-width': 4,
        'stroke-linecap': 'round',
        'stroke-dasharray': Math.max(1, rr * delta - 6) + ' ' + (rr * 7),
      })
      arc.setAttribute('transform', 'rotate(' + a * 180 / Math.PI + ' ' + x + ' ' + y + ')')
      a += delta
    }
    const board = Math.max(y + dh + 52, Math.min(H - 152, y + dh + 96))
    putAt(work, x, y + Math.min(108, dh + 5))
    putAt(trip, x, board)
    for (const l of lines) l.start = rr + 5
  }
  function frame(now) {
    if (playing && !surface.inert) {
      if (prev !== null) progress += Math.min(100, now - prev) / period
      if (progress >= 1) {
        if (selected + 1 < events.length) select(selected + 1, 0)
        else {
          progress = 1
          pause()
        }
      }
    }
    prev = now
    const { line, out } = current
    const t = calm ? .5 : progress
    const length = line.len - line.start - 11
    const at = line.start + (out ? t : 1 - t) * length
    const a = line.path.getPointAtLength(at - .5), b = line.path.getPointAtLength(at + .5)
    const theta = Math.atan2(b.y - a.y, b.x - a.x) + (out ? 0 : Math.PI)
    const scale = calm || !playing ? 1 : Math.min(1, t * 20, (1 - t) * 20)
    car.style.transform = 'translate(' + ((a.x + b.x) / 2 - 22) + 'px,' + ((a.y + b.y) / 2 - 22) +
      'px) rotate(' + theta + 'rad) scale(' + scale + ')'
  }
  function show(p, x, y, u, open, now) {
    const grow = soft(near01(.43, .74, u)) * (1 - soft(near01(0, .2, open)))
    if (!grow || Math.abs(x - W / 2) > W * .75 || Math.abs(y - H / 2) > H * .75) return
    visible = true
    if (place !== p) bind(p)
    if (layoutKey !== W + ':' + H) {
      layoutKey = W + ':' + H
      layout()
      surface.dataset.layout = layoutKey
    }
    surface.hidden = false
    surface.inert = !!fly || grow < .999
    // The station at the junction stays on the original mark as the routes separate.
    const cy = parseFloat(centre.style.top)
    surface.style.transformOrigin = '50% ' + cy + 'px'
    surface.style.transform = 'translate(' + (x - W / 2) + 'px,' +
      (y - H / 2 + (H / 2 - cy) * (1 - grow)) + 'px) scale(' + grow + ')'
    surface.style.clipPath = grow === 1
      ? 'none'
      : 'circle(' + (40 + grow * Math.hypot(W, H)) + 'px at 50% ' + cy + 'px)'
    if (!surface.inert && restore) {
      const target = restore === 'words'
        ? words
        : restore === 'car'
        ? car
        : [...work.children].find((b) => b.ariaLabel === 'Shared task · ' + E.get(restore)?.name) ??
          strip
      target.focus({ preventScroll: true })
      restore = null
    }
    frame(now)
  }
  function end() {
    if (!visible && !surface.hidden) {
      surface.hidden = true
      pause()
    }
    visible = false
  }
  return { show, end, back }
})()
